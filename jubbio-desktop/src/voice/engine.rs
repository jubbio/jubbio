//! Native media actor. Only this worker owns the room and capture resources.
//! UI subscribers receive the latest snapshot, never an unbounded queue of video frames.
use super::capture::{self, Capture, Source, VideoLimits};
use futures_util::StreamExt;
use livekit::{
    options::{TrackPublishOptions, VideoEncoding},
    prelude::*,
    webrtc::{
        audio_track::RtcAudioTrack,
        video_stream::native::NativeVideoStream,
    },
};
use std::{
    collections::BTreeMap,
    sync::{Arc, Mutex, OnceLock},
    time::Duration,
};
use tokio::sync::{mpsc, watch};

mod connect_policy;
mod device_selection;
mod audio_policy;

pub(super) fn connection_timeout() -> Duration {
    let options = RoomOptions::default();
    connect_policy::budget(options.connect_timeout, options.join_retries)
}

pub(super) fn retry_initial_auth(rejected: bool, already_retried: &mut bool) -> bool {
    connect_policy::retry_initial_auth(rejected, already_retried)
}

#[cfg(test)]
mod capture_start;
#[cfg(test)]
mod room_audio_test;

// The native ADM reports failures as a bare "start_recording failed"; the real
// WASAPI error only exists in internal RTC_LOG output. Webrtc logging is silent
// by default, so install a sink once and surface capture-relevant failures.
fn install_rtc_log_sink() {
    static INSTALLED: OnceLock<()> = OnceLock::new();
    static MESSAGES: OnceLock<std::sync::mpsc::SyncSender<String>> = OnceLock::new();
    if INSTALLED.set(()).is_err() {
        return;
    }
    // ICE probes on unreachable adapters can produce hundreds of warnings on
    // the network thread. Never wait for a terminal or a file on an RTC thread.
    let (tx, rx) = std::sync::mpsc::sync_channel::<String>(64);
    if std::thread::Builder::new().name("jubbio-rtc-log".into()).spawn(move || {
        for line in rx {
            let line = format!("[rtc] {}", line.trim_end());
            eprintln!("{line}");
            crate::diagnostics::record(&line);
        }
    }).is_err() { return; }
    let _ = MESSAGES.set(tx);
    let sink = webrtc_sys::webrtc::ffi::new_log_sink(|message, severity| {
        use webrtc_sys::webrtc::ffi::LoggingSeverity;
        if matches!(severity, LoggingSeverity::Error) || message.contains("Jubbio:")
            || message.contains("did not start up properly")
            || (matches!(severity, LoggingSeverity::Warning) && message.contains("failed"))
        {
            if let Some(tx) = MESSAGES.get() { let _ = tx.try_send(message); }
        }
    });
    // Keep the sink alive for the process lifetime; a dropped sink unregisters itself.
    std::mem::forget(sink);
}

/// Why the server ended the session (`resolveVoiceDisconnect`): removed (a kick, or a move whose new token follows), taken
/// over by the same account on another device, or anything else (a connection failure the user can retry).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Disconnect {
    #[default]
    None,
    Removed,
    Takeover,
    Other,
}

#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub enum Phase {
    #[default]
    Connecting,
    Connected,
    Reconnecting,
    Closed,
}
#[derive(Clone)]
pub struct Video {
    /// LiveKit identity (the user id) the frames belong to.
    pub identity: String,
    /// A screen share (else a camera).
    pub screen: bool,
    pub image: Arc<gpui::RenderImage>,
    _playback: Arc<super::video_image::VideoPlayback>,
}
/// LiveKit's participant connection quality, mirrored so the UI never touches the SDK.
#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub enum Quality {
    #[default]
    Unknown,
    Lost,
    Poor,
    Good,
    Excellent,
}
impl Quality {
    fn from_livekit(quality: ConnectionQuality) -> Self {
        match quality {
            ConnectionQuality::Excellent => Self::Excellent,
            ConnectionQuality::Good => Self::Good,
            ConnectionQuality::Poor => Self::Poor,
            ConnectionQuality::Lost => Self::Lost,
        }
    }
}
/// One video stream row of the web's `RoomStatsPanel` ("Video akışları").
#[derive(Clone, Default, Debug)]
pub struct VideoStat {
    pub inbound: bool,
    pub resolution: String,
    pub fps: u32,
    pub kbps: f32,
    pub codec: String,
    pub implementation: String,
    /// Average codec processing time per frame since the previous stats sample.
    pub processing_ms: Option<f32>,
    pub loss_pct: f32,
    pub jitter_ms: f32,
    pub frames_dropped: u32,
    pub freezes: u32,
    pub limitation: Option<String>,
    /// The media track the stream belongs to (an inbound stream's `trackIdentifier`, which is the LiveKit track sid).
    pub track: String,
    /// Packets lost since the stream began.
    pub packets_lost: u64,
}
/// WebRTC counters the web's `RoomStatsPanel` shows (RTT, packet loss, jitter, bitrate, transport, video streams).
#[derive(Clone, Default, Debug)]
pub struct Stats {
    /// Bumped on every sample, so the UI can tell a new reading from a repeated snapshot.
    pub seq: u64,
    pub rtt_ms: Option<u32>,
    pub inbound_kbps: f32,
    pub outbound_kbps: f32,
    pub mic_kbps: Option<f32>,
    pub loss_pct: f32,
    pub jitter_ms: f32,
    pub avail_out_kbps: Option<f32>,
    pub avail_in_kbps: Option<f32>,
    /// `UDP · host → srflx`, or empty while unknown.
    pub transport: String,
    pub videos: Vec<VideoStat>,
}
/// A soundboard packet that the UI should play; `nonce` tells the UI it is new.
#[derive(Clone, Default)]
pub struct SoundEvent {
    pub nonce: u64,
    pub id: String,
}
#[derive(Clone, Default)]
pub struct Snapshot {
    pub watch_revision: u64,
    pub(super) watch_tick: Option<super::watch_together::Tick>,
    pub phase: Phase,
    pub reconnect_generation: u64,
    pub camera: bool,
    pub screen: bool,
    pub muted: bool,
    /// The engine itself keeps the microphone closed (no speak permission, publication or capture failed); the UI must follow.
    pub forced_mute: bool,
    pub encrypted: bool,
    pub can_speak: bool,
    pub can_video: bool,
    pub can_stream: bool,
    /// Server-side voice restrictions from the local participant's LiveKit metadata.
    pub server_muted: bool,
    pub server_video_blocked: bool,
    pub server_stream_blocked: bool,
    pub sources: Vec<Source>,
    pub videos: BTreeMap<String, Video>,
    pub picker_camera_error: Option<(String, &'static str)>,
    /// LiveKit identities (user ids) currently speaking.
    pub speaking: std::collections::BTreeSet<String>,
    /// Remote participants in the room: identity -> a published, unmuted microphone track is there
    /// (the web's `resolveParticipantVoiceStatus` reads the room; the gateway row is only its fallback).
    pub mics: BTreeMap<String, bool>,
    pub quality: BTreeMap<String, Quality>,
    /// Enabled cameras and screen shares, including tracks not currently viewed.
    pub media: std::collections::BTreeSet<(String, bool)>,
    /// Who watches whose screen share: publisher identity -> viewer identities (the web's `StreamViewersProvider`).
    pub viewers: BTreeMap<String, Vec<String>>,
    /// `(height, fps)` of the screen share this client sends, as captured (the web's live stream quality badge).
    pub screen_live: Option<(u32, u32)>,
    pub stats: Option<Stats>,
    pub sound: Option<SoundEvent>,
    pub error: Option<&'static str>,
    pub remote_disconnect: bool,
    pub disconnect: Disconnect,
    pub authentication_failed: bool,
}
pub enum Command {
    Preview(bool),
    View(bool),
    Audio { muted: bool, deaf: bool },
    /// Push-to-talk gate; only meaningful when the session's input mode is `push_to_talk`.
    PushToTalk(bool),
    InputMode { push_to_talk: bool },
    Devices { input: String, output: String },
    /// `input_volume` is the 0–200 % slider: a gain applied to the microphone before any processing.
    Processing { noise_suppression: bool, input_volume: f32, auto_gain: bool, input_sensitivity: f32 },
    AudioBitrate(u64),
    Sources,
    /// A local camera capture that is shown but never published (`Some`), or stopped (`None`).
    PreviewCamera { source: Option<Source>, picker: bool },
    /// `audio`: whether the screen share carries the desktop sound; `None` follows the stored preference.
    Video { source: Source, audio: Option<bool> },
    StopVideo { screen: bool },
    Permissions { speak: bool, video: bool, stream: bool },
    /// Requested capture quality; the server policy still caps it.
    Quality { screen: bool, limits: VideoLimits },
    /// The participants whose screen shares are received (the web's watched streams); cameras follow the open page.
    Watch(Vec<String>),
    /// The volume (0.0–2.0) of one participant's microphone (`stream` false) or stream sound (`stream` true).
    Volume { identity: String, stream: bool, volume: f32 },
    /// Broadcast a guild soundboard id on the LiveKit data channel.
    Sound(String),
}
// Intentionally no Debug: credentials and encryption key must never enter logs.
pub struct Config {
    pub url: String,
    pub token: String,
    pub session: crate::C,
    pub guild: String,
    pub channel: String,
    pub muted: bool,
    pub deaf: bool,
    pub speak: bool,
    pub video: bool,
    pub stream: bool,
    pub encrypted: bool,
    pub preview: bool,
    pub camera: Option<VideoLimits>,
    pub screen: Option<VideoLimits>,
    /// ADM device ids (`"default"` = system default) and microphone processing from the voice prefs.
    pub input_device: String,
    pub output_device: String,
    pub noise_suppression: bool,
    pub auto_gain: bool,
    pub input_sensitivity: f32,
    pub input_volume: f32,
    pub push_to_talk: bool,
    pub ptt_active: bool,
    pub audio_bitrate: Option<u64>,
}
pub struct Engine {
    tx: Option<mpsc::UnboundedSender<Command>>,
    pub updates: watch::Receiver<Snapshot>,
    cancel: Option<tokio::sync::oneshot::Sender<()>>,
    immediate_audio: Arc<Mutex<ImmediateAudio>>,
}
#[derive(Default)]
struct ImmediateAudio {
    // The UI may only gate native RTC tracks. LocalAudioTrack::mute/unmute invokes
    // publication callbacks that spawn Tokio tasks, so those handles stay on the actor.
    mic: Option<RtcAudioTrack>,
    remote: BTreeMap<String, RtcAudioTrack>,
}
impl Engine {
    pub fn start(config: Config) -> Self {
        let (tx, rx) = mpsc::unbounded_channel();
        let (state, updates) = watch::channel(Snapshot::default());
        let (cancel, cancelled) = tokio::sync::oneshot::channel();
        let immediate_audio = Arc::new(Mutex::new(ImmediateAudio::default()));
        let worker_audio = immediate_audio.clone();
        let failure = state.clone();
        if std::thread::Builder::new()
            .name("jubbio-livekit".into())
            .spawn(move || {
                let runtime = tokio::runtime::Builder::new_current_thread().enable_all().build();
                match runtime {
                    Ok(runtime) => {
                        runtime.block_on(run(config, rx, state, cancelled, worker_audio));
                        runtime.shutdown_timeout(Duration::from_secs(1));
                    }
                    Err(_) => {
                        failure.send_modify(|s| {
                            s.phase = Phase::Closed;
                            s.error = Some("voice.screenShare.watchFailed");
                        });
                    }
                }
            })
            .is_err()
        {
            // The receiver also closes if worker creation fails.
        }
        Self {
            tx: Some(tx),
            updates,
            cancel: Some(cancel),
            immediate_audio,
        }
    }
    pub fn send(&self, command: Command) {
        // Muting and releasing push-to-talk must take effect even while a camera opens or a policy
        // HTTP request is pending. WebRTC track gating is immediate; WASAPI/device work stays on the worker.
        if let Command::PushToTalk(false) = &command {
            let audio = self.immediate_audio.lock().unwrap_or_else(|p| p.into_inner());
            if let Some(mic) = &audio.mic {
                mic.set_enabled(false);
            }
        }
        if let Command::Audio { muted, deaf } = &command {
            let audio = self.immediate_audio.lock().unwrap_or_else(|p| p.into_inner());
            if *muted || *deaf {
                if let Some(mic) = &audio.mic {
                    mic.set_enabled(false);
                }
            }
            if *deaf {
                for remote in audio.remote.values() {
                    remote.set_enabled(false);
                }
            }
        }
        if let Some(tx) = &self.tx {
            let _ = tx.send(command);
        }
    }
}
impl Drop for Engine {
    fn drop(&mut self) {
        let mut audio = self.immediate_audio.lock().unwrap_or_else(|p| p.into_inner());
        if let Some(mic) = audio.mic.take() {
            mic.set_enabled(false);
        }
        for remote in audio.remote.values() {
            remote.set_enabled(false);
        }
        audio.remote.clear();
        if let Some(cancel) = self.cancel.take() {
            let _ = cancel.send(());
        }
        self.tx.take();
    }
}

struct Published {
    selection: Source,
    limits: VideoLimits,
    capture: Capture,
    sid: livekit::id::TrackSid,
    track: LocalVideoTrack,
    preview: Option<super::preview::Preview>,
    /// The desktop sound that goes with a screen share (`ScreenshareAudio`).
    audio: Option<ScreenAudio>,
}

/// A published desktop-sound track and what feeds it; dropping it stops both.
struct ScreenAudio {
    sid: livekit::id::TrackSid,
    _capture: Box<dyn Send>,
    pump: tokio::task::JoinHandle<()>,
}

impl Drop for ScreenAudio {
    fn drop(&mut self) {
        self.pump.abort();
    }
}

/// Captures everything the PC plays except this app and publishes it as the screen share's sound.
async fn publish_desktop_audio(room: &Room) -> Option<ScreenAudio> {
    use livekit::webrtc::audio_frame::AudioFrame;
    use livekit::webrtc::audio_source::{native::NativeAudioSource, AudioSourceOptions, RtcAudioSource};
    let (chunks, received) = super::desktop_audio::channel();
    let capture = tokio::task::spawn_blocking(move || super::desktop_audio::DesktopAudio::start(chunks)).await.ok()??;
    let source = NativeAudioSource::new(
        AudioSourceOptions { echo_cancellation: true, noise_suppression: false, auto_gain_control: false },
        super::desktop_audio::SAMPLE_RATE,
        super::desktop_audio::CHANNELS,
        10, // One pacing block for devices that deliver several 10 ms chunks at once.
    );
    let track = LocalAudioTrack::create_audio_track("screen-audio", RtcAudioSource::Native(source.clone()));
    let publication = room
        .local_participant()
        .publish_track(
            LocalTrack::Audio(track),
            TrackPublishOptions {
                source: TrackSource::ScreenshareAudio,
                audio_encoding: Some(livekit::options::audio::MUSIC.encoding),
                dtx: false,
                red: false,
                ..Default::default()
            },
        )
        .await
        .ok()?;
    let pump = tokio::spawn(async move {
        while let Ok((captured, chunk)) = received.recv().await {
            if captured.elapsed() >= super::desktop_audio::MAX_AGE { continue; }
            let frame = AudioFrame {
                data: std::borrow::Cow::Owned(chunk),
                sample_rate: super::desktop_audio::SAMPLE_RATE,
                num_channels: super::desktop_audio::CHANNELS,
                samples_per_channel: super::desktop_audio::CHUNK as u32,
            };
            let _ = source.capture_frame(&frame).await;
        }
    });
    Some(ScreenAudio { sid: publication.sid(), _capture: Box::new(capture), pump })
}



async fn run(
    mut config: Config,
    mut commands: mpsc::UnboundedReceiver<Command>,
    state: watch::Sender<Snapshot>,
    cancelled: tokio::sync::oneshot::Receiver<()>,
    immediate_audio: Arc<Mutex<ImmediateAudio>>,
) {
    let mut cleanup = None;
    let result = tokio::select! {
        biased;
        _ = cancelled => Ok(()),
        result = session(&mut config, &mut commands, &state, &mut cleanup, &immediate_audio) => result,
    };
    if let Some(room) = cleanup {
        let _ = tokio::time::timeout(Duration::from_secs(3), room.close()).await;
    }
    state.send_modify(|s| {
        s.phase = Phase::Closed;
        s.camera = false;
        s.screen = false;
        s.videos.clear();
        if result.is_err() && s.error.is_none() {
            s.error = Some("voice.screenShare.watchFailed");
        }
    });
}
struct AudioGuard(PlatformAudio, LocalAudioTrack);
impl Drop for AudioGuard {
    fn drop(&mut self) {
        self.1.disable();
        self.1.mute();
        let _ = self.0.stop_recording();
    }
}
struct Readers(BTreeMap<String, tokio::task::JoinHandle<()>>);
impl Drop for Readers {
    fn drop(&mut self) {
        for reader in self.0.values() {
            reader.abort();
        }
    }
}
/// Web `SoundboardLayer` topic and payload contract.
const SOUND_TOPIC: &str = "jubbio.soundboard.v1";

fn speakers(room: &Room) -> std::collections::BTreeSet<String> {
    let mut out = std::collections::BTreeSet::new();
    let local = room.local_participant();
    if local.is_speaking() {
        out.insert(local.identity().to_string());
    }
    for participant in room.remote_participants().values() {
        if participant.is_speaking() {
            out.insert(participant.identity().to_string());
        }
    }
    out
}

fn participant_quality(room: &Room) -> BTreeMap<String, Quality> {
    let mut out = BTreeMap::new();
    let local = room.local_participant();
    out.insert(local.identity().to_string(), Quality::from_livekit(local.connection_quality()));
    for participant in room.remote_participants().values() {
        out.insert(
            participant.identity().to_string(),
            Quality::from_livekit(participant.connection_quality()),
        );
    }
    out
}

fn sync_participants(room: &Room, state: &watch::Sender<Snapshot>) {
    let speaking = speakers(room);
    let quality = participant_quality(room);
    state.send_modify(|s| {
        s.speaking = speaking;
        s.quality = quality;
        s.media = participant_media(room);
        s.mics = participant_mics(room);
    });
}

fn participant_mics(room: &Room) -> BTreeMap<String, bool> {
    room.remote_participants()
        .values()
        .map(|participant| {
            let open = participant.track_publications().values().any(|publication| publication.source() == TrackSource::Microphone && !publication.is_muted());
            (participant.identity().to_string(), open)
        })
        .collect()
}

fn participant_media(room: &Room) -> std::collections::BTreeSet<(String, bool)> {
    let mut media = std::collections::BTreeSet::new();
    for participant in room.remote_participants().values() {
        for publication in participant.track_publications().values() {
            if !publication.is_muted() && matches!(publication.source(), TrackSource::Camera | TrackSource::Screenshare) {
                media.insert((participant.identity().to_string(), publication.source() == TrackSource::Screenshare));
            }
        }
    }
    for publication in room.local_participant().track_publications().values() {
        if !publication.is_muted() && matches!(publication.source(), TrackSource::Camera | TrackSource::Screenshare) {
            media.insert((room.local_participant().identity().to_string(), publication.source() == TrackSource::Screenshare));
        }
    }
    media
}

/// Server-mute / media restrictions travel in the local participant's LiveKit metadata
/// (web `LiveKitState.updateRestrictionsFromMetadata`).
fn sync_restrictions(room: &Room, state: &watch::Sender<Snapshot>) {
    let (server_muted, video_blocked, stream_blocked) = parse_restrictions(&room.local_participant().metadata());
    state.send_modify(|s| {
        s.server_muted = server_muted;
        s.server_video_blocked = video_blocked;
        s.server_stream_blocked = stream_blocked;
    });
}

/// (server_muted, video_blocked, stream_blocked) from the local participant metadata.
fn parse_restrictions(metadata: &str) -> (bool, bool, bool) {
    let value: serde_json::Value = serde_json::from_str(metadata).unwrap_or_default();
    (value["server_muted"] == true, value["can_video"] == false, value["can_stream"] == false)
}

/// Whether a publication of `identity` is received: microphones always, cameras while the room page is open, and a
/// participant's screen share (picture and sound) only while that participant is watched.
fn wanted(publication: &RemoteTrackPublication, identity: &str, viewing: bool, watched: &std::collections::BTreeSet<String>) -> bool {
    match publication.source() {
        TrackSource::Screenshare => viewing && watched.contains(identity),
        TrackSource::ScreenshareAudio => watched.contains(identity),
        _ if publication.kind() == TrackKind::Audio => true,
        _ => viewing,
    }
}

/// Video subscriptions are opened only while the room panel is open; screen shares only for watched participants.
fn apply_subscriptions(room: &Room, viewing: bool, watched: &std::collections::BTreeSet<String>) {
    for participant in room.remote_participants().values() {
        for publication in participant.track_publications().values() {
            configure_subscription(publication, wanted(publication, participant.identity().as_str(), viewing, watched));
        }
    }
}

fn configure_subscription(publication: &RemoteTrackPublication, enabled: bool) {
    if enabled && publication.kind() == TrackKind::Video && publication.simulcasted() {
        publication.set_video_quality(livekit::track::VideoQuality::High);
    }
    publication.set_subscribed(enabled);
}

/// Previous byte/packet counters, so a stats sample becomes a rate.
#[derive(Default)]
struct StatsCursor {
    at: Option<std::time::Instant>,
    seq: u64,
    inbound: u64,
    outbound: u64,
    mic: u64,
    received: u64,
    lost: u64,
    /// Per stream id: bytes, packets received, packets lost of the previous sample.
    streams: std::collections::HashMap<String, (u64, u64, u64)>,
    processing: std::collections::HashMap<String, (u32, f64)>,
}

impl StatsCursor {
    fn read(&mut self, raw: &livekit::rtc_engine::SessionStats) -> Stats {
        use livekit::webrtc::stats::{IceCandidatePairState, RtcStats};
        let mut stats = Stats::default();
        self.seq += 1;
        stats.seq = self.seq;
        let now = std::time::Instant::now();
        let seconds = self.at.map(|previous| now.duration_since(previous).as_secs_f64().max(0.001));
        let mut inbound = 0u64;
        let mut outbound = 0u64;
        let mut mic = 0u64;
        let mut received = 0u64;
        let mut lost = 0u64;
        let mut jitter: f64 = 0.0;
        let mut audio_loss: f32 = 0.0;
        let mut next_streams = std::collections::HashMap::new();
        let candidate = |list: &[RtcStats], id: &str| -> Option<String> {
            list.iter().find_map(|stat| match stat {
                RtcStats::LocalCandidate(c) if c.rtc.id == id => Some(describe_candidate(&c.local_candidate)),
                RtcStats::RemoteCandidate(c) if c.rtc.id == id => Some(describe_candidate(&c.remote_candidate)),
                _ => None,
            })
        };
        let codec_of = |list: &[RtcStats], id: &str| -> String {
            list.iter()
                .find_map(|stat| match stat {
                    RtcStats::Codec(c) if c.rtc.id == id => Some(c.codec.mime_type.split('/').last().unwrap_or("").to_owned()),
                    _ => None,
                })
                .filter(|codec| !codec.is_empty())
                .unwrap_or_else(|| "—".to_owned())
        };
        for (list, publisher) in [(&raw.subscriber_stats, false), (&raw.publisher_stats, true)] {
            for stat in list {
                match stat {
                    RtcStats::CandidatePair(pair) => {
                        let pair = &pair.candidate_pair;
                        if pair.state != Some(IceCandidatePairState::Succeeded) {
                            continue;
                        }
                        if stats.rtt_ms.is_none() || !publisher {
                            stats.rtt_ms = Some((pair.current_round_trip_time * 1000.0).round() as u32);
                        }
                        if publisher && pair.available_outgoing_bitrate > 0.0 {
                            stats.avail_out_kbps = Some(pair.available_outgoing_bitrate as f32 / 1000.0);
                        }
                        if !publisher && pair.available_incoming_bitrate > 0.0 {
                            stats.avail_in_kbps = Some(pair.available_incoming_bitrate as f32 / 1000.0);
                        }
                        if stats.transport.is_empty() {
                            if let (Some(local), Some(remote)) =
                                (candidate(list, &pair.local_candidate_id), candidate(list, &pair.remote_candidate_id))
                            {
                                let (protocol, local_kind) = local.split_once('|').unwrap_or(("?", "?"));
                                let remote_kind = remote.split_once('|').map(|(_, kind)| kind).unwrap_or("?");
                                stats.transport = format!("{} · {} → {}", protocol, local_kind, remote_kind);
                            }
                        }
                    }
                    RtcStats::InboundRtp(rtp) if !publisher => {
                        inbound += rtp.inbound.bytes_received;
                        received += rtp.received.packets_received;
                        lost += rtp.received.packets_lost.max(0) as u64;
                        let id = rtp.rtc.id.clone();
                        let before = self.streams.get(&id).copied();
                        let kbps = match (before, seconds) {
                            (Some((bytes, _, _)), Some(seconds)) => {
                                rtp.inbound.bytes_received.saturating_sub(bytes) as f32 * 8.0 / 1000.0 / seconds as f32
                            }
                            _ => 0.0,
                        };
                        let loss = match before {
                            Some((_, packets, dropped)) => {
                                let new_packets = rtp.received.packets_received.saturating_sub(packets);
                                let new_lost = (rtp.received.packets_lost.max(0) as u64).saturating_sub(dropped);
                                if new_packets + new_lost > 0 { new_lost as f32 * 100.0 / (new_packets + new_lost) as f32 } else { 0.0 }
                            }
                            None => 0.0,
                        };
                        next_streams.insert(id, (rtp.inbound.bytes_received, rtp.received.packets_received, rtp.received.packets_lost.max(0) as u64));
                        let jitter_ms = (rtp.received.jitter * 1000.0) as f32;
                        if rtp.stream.kind == "audio" {
                            jitter = jitter.max(rtp.received.jitter * 1000.0);
                            audio_loss = audio_loss.max(loss);
                        } else {
                            stats.videos.push(VideoStat {
                                inbound: true,
                                resolution: if rtp.inbound.frame_width > 0 { format!("{}×{}", rtp.inbound.frame_width, rtp.inbound.frame_height) } else { "—".into() },
                                fps: rtp.inbound.frames_per_second.round() as u32,
                                kbps,
                                codec: codec_of(list, &rtp.stream.codec_id),
                                implementation: rtp.inbound.decoder_implementation.clone(),
                                processing_ms: frame_processing_ms(self.processing.insert(rtp.rtc.id.clone(), (rtp.inbound.frames_decoded, rtp.inbound.total_decode_time)), rtp.inbound.frames_decoded, rtp.inbound.total_decode_time),
                                loss_pct: loss,
                                jitter_ms,
                                frames_dropped: rtp.inbound.frames_dropped,
                                freezes: rtp.inbound.freeze_count,
                                limitation: None,
                                track: rtp.inbound.track_identifier.clone(),
                                packets_lost: rtp.received.packets_lost.max(0) as u64,
                            });
                        }
                    }
                    RtcStats::OutboundRtp(rtp) if publisher => {
                        outbound += rtp.sent.bytes_sent;
                        let id = rtp.rtc.id.clone();
                        let before = self.streams.get(&id).copied();
                        let kbps = match (before, seconds) {
                            (Some((bytes, _, _)), Some(seconds)) => rtp.sent.bytes_sent.saturating_sub(bytes) as f32 * 8.0 / 1000.0 / seconds as f32,
                            _ => 0.0,
                        };
                        next_streams.insert(id, (rtp.sent.bytes_sent, 0, 0));
                        if rtp.stream.kind == "audio" {
                            mic += rtp.sent.bytes_sent;
                        } else {
                            let reason = format!("{:?}", rtp.outbound.quality_limitation_reason).to_lowercase();
                            // the matching remote report carries the loss and jitter the receiver saw
                            let remote = list.iter().find_map(|stat| match stat {
                                RtcStats::RemoteInboundRtp(r) if r.stream.ssrc == rtp.stream.ssrc => Some(r),
                                _ => None,
                            });
                            stats.videos.push(VideoStat {
                                inbound: false,
                                resolution: if rtp.outbound.frame_width > 0 { format!("{}×{}", rtp.outbound.frame_width, rtp.outbound.frame_height) } else { "—".into() },
                                fps: rtp.outbound.frames_per_second.round() as u32,
                                kbps,
                                codec: codec_of(list, &rtp.stream.codec_id),
                                implementation: rtp.outbound.encoder_implementation.clone(),
                                processing_ms: frame_processing_ms(self.processing.insert(rtp.rtc.id.clone(), (rtp.outbound.frames_encoded, rtp.outbound.total_encode_time)), rtp.outbound.frames_encoded, rtp.outbound.total_encode_time),
                                loss_pct: remote.map(|r| r.remote_inbound.fraction_lost as f32 * 100.0).unwrap_or(0.0),
                                jitter_ms: remote.map(|r| r.received.jitter as f32 * 1000.0).unwrap_or(0.0),
                                frames_dropped: 0,
                                freezes: 0,
                                limitation: (reason != "none" && !reason.is_empty()).then_some(reason),
                                track: String::new(),
                                packets_lost: 0,
                            });
                        }
                    }
                    RtcStats::RemoteInboundRtp(rtp) if publisher && rtp.stream.kind == "audio" => {
                        audio_loss = audio_loss.max(rtp.remote_inbound.fraction_lost as f32 * 100.0);
                        jitter = jitter.max(rtp.received.jitter * 1000.0);
                    }
                    _ => {}
                }
            }
        }
        if let Some(seconds) = seconds {
            stats.inbound_kbps = (inbound.saturating_sub(self.inbound)) as f32 * 8.0 / 1000.0 / seconds as f32;
            stats.outbound_kbps = (outbound.saturating_sub(self.outbound)) as f32 * 8.0 / 1000.0 / seconds as f32;
            stats.mic_kbps = Some((mic.saturating_sub(self.mic)) as f32 * 8.0 / 1000.0 / seconds as f32);
            let new_packets = received.saturating_sub(self.received);
            let new_lost = lost.saturating_sub(self.lost);
            if new_packets + new_lost > 0 {
                stats.loss_pct = new_lost as f32 * 100.0 / (new_packets + new_lost) as f32;
            }
        }
        // the web reports the worst of the audio and every video stream
        stats.loss_pct = stats.loss_pct.max(audio_loss).max(stats.videos.iter().map(|v| v.loss_pct).fold(0.0, f32::max));
        stats.jitter_ms = jitter as f32;
        stats.videos.retain(|video| video.kbps > 0.0 || video.inbound);
        stats.videos.sort_by(|a, b| b.kbps.partial_cmp(&a.kbps).unwrap_or(std::cmp::Ordering::Equal));
        stats.videos.truncate(6);
        self.at = Some(now);
        self.inbound = inbound;
        self.outbound = outbound;
        self.mic = mic;
        self.received = received;
        self.lost = lost;
        self.processing.retain(|id, _| next_streams.contains_key(id));
        self.streams = next_streams;
        stats
    }
}

fn frame_processing_ms(previous: Option<(u32, f64)>, frames: u32, seconds: f64) -> Option<f32> {
    let (before_frames, before_seconds) = previous?;
    (frames > before_frames && seconds >= before_seconds && seconds.is_finite()).then(|| ((seconds - before_seconds) * 1000.0 / f64::from(frames - before_frames)) as f32)
}

/// `protocol|candidate type` of an ICE candidate, e.g. `UDP|srflx`.
fn describe_candidate(candidate: &livekit::webrtc::stats::dictionaries::IceCandidateStats) -> String {
    let protocol = candidate
        .relay_protocol
        .as_ref()
        .map(|protocol| format!("{protocol:?}"))
        .unwrap_or_else(|| candidate.protocol.clone())
        .to_uppercase();
    let kind = candidate.candidate_type.as_ref().map(|kind| format!("{kind:?}").to_lowercase()).unwrap_or_else(|| "?".into());
    format!("{}|{}", if protocol.is_empty() { "?".to_owned() } else { protocol }, kind)
}


fn prepare_microphone(config: &mut Config, state: &watch::Sender<Snapshot>) -> Option<(PlatformAudio, LocalAudioTrack)> {
    let audio = match PlatformAudio::new() {
        Ok(audio) => audio,
        Err(error) => {
            crate::diagnostics::record(&format!("voice: audio unavailable; staying in room: {error}"));
            config.muted = true;
            state.send_modify(|s| { s.error = Some("voice.deviceApplyFailed"); s.forced_mute = true; });
            return None;
        }
    };
    let _ = audio.stop_recording();
    if let Err(error) = apply_devices(&audio, &config.input_device, &config.output_device) {
        crate::diagnostics::record(&format!("voice: device selection failed; staying in room muted: {error}"));
        config.muted = true;
        state.send_modify(|s| s.error = Some("voice.deviceApplyFailed"));
    }
    let mic = LocalAudioTrack::create_audio_track("microphone", audio.rtc_source());
    mic.mute();
    Some((audio, mic))
}

fn metadata_microphone_bitrate(room: &Room) -> Option<u64> {
    let metadata: serde_json::Value = serde_json::from_str(&room.local_participant().metadata()).unwrap_or_default();
    crate::wire::uint(&metadata["max_bitrate"]).filter(|value| *value > 0)
}

fn microphone_bitrate(room: &Room, config: &Config) -> u64 {
    audio_policy::bitrate(config.audio_bitrate, metadata_microphone_bitrate(room))
}

fn apply_microphone_bitrate(mic: Option<&LocalAudioTrack>, bitrate: u64, published: bool) {
    if !published { return; }
    if let Some(Err(error)) = mic.map(|mic| mic.set_max_bitrate(bitrate)) {
        crate::diagnostics::record(&format!("voice: microphone bitrate update failed: {error}"));
    }
}

async fn session(
    config: &mut Config,
    commands: &mut mpsc::UnboundedReceiver<Command>,
    state: &watch::Sender<Snapshot>,
    cleanup: &mut Option<Arc<Room>>,
    immediate_audio: &Arc<Mutex<ImmediateAudio>>,
) -> Result<(), ()> {
    install_rtc_log_sink();
    let mut options = RoomOptions::default();
    options.auto_subscribe = false;
    options.dynacast = true;
    let mut exchange = config.encrypted.then(super::exchange::Exchange::new);
    if let Some(exchange) = &exchange {
        use livekit::e2ee::{E2eeOptions, EncryptionType};
        #[allow(deprecated)]
        {
            options.e2ee = Some(E2eeOptions {
                encryption_type: EncryptionType::Gcm,
                key_provider: exchange.provider.clone(),
            });
        }
    }
    state.send_modify(|s| s.encrypted = config.encrypted);
    // Dropping the command sender cancels connection as well as an established room.
    let mut viewing = false;
    let connect_url = config.url.clone();
    let connect_token = config.token.clone();
    let connect = tokio::time::timeout(
        connection_timeout(),
        Room::connect(&connect_url, &connect_token, options),
    );
    tokio::pin!(connect);
    let (room, mut events) = loop {
        tokio::select! {
            result = &mut connect => match result {
                Ok(Ok(connected)) => break connected,
                failed => {
                    let authentication_failed = matches!(&failed, Ok(Err(error)) if error.is_authentication_error());
                    let reason = match failed {
                        Ok(Err(error)) => format!("LiveKit connect failed: {error}"),
                        Err(_) => format!("LiveKit connect exceeded {} seconds", connection_timeout().as_secs()),
                        Ok(Ok(_)) => unreachable!(),
                    };
                    // A signalling error can contain its URL. Never persist the access token.
                    let reason = if config.token.is_empty() { reason } else { reason.replace(&config.token, "[redacted]") };
                    let report = format!("voice: {reason}; guild={} channel={}", config.guild, config.channel);
                    eprintln!("{report}");
                    crate::diagnostics::record(&report);
                    state.send_modify(|s| { s.error = Some("chat.connectionFailed"); s.authentication_failed = authentication_failed; });
                    return Err(());
                }
            },
            command = commands.recv() => match command {
                None => return Ok(()),
                Some(Command::Audio { muted, deaf }) => { config.muted = muted; config.deaf = deaf; }
                Some(Command::Devices { input, output }) => { config.input_device = input; config.output_device = output; }
                Some(Command::Processing { noise_suppression, input_volume, auto_gain, input_sensitivity }) => { config.auto_gain = auto_gain; config.input_sensitivity = input_sensitivity; config.noise_suppression = noise_suppression; config.input_volume = input_volume; }
                Some(Command::InputMode { push_to_talk }) => { config.push_to_talk = push_to_talk; config.ptt_active = false; }
                Some(Command::PushToTalk(active)) => { config.ptt_active = active; }
                Some(Command::View(visible)) => viewing = visible,
                Some(Command::AudioBitrate(bitrate)) => config.audio_bitrate = Some(bitrate),
                Some(Command::Quality { screen, limits }) => {
                    if screen { config.screen = Some(limits); } else { config.camera = Some(limits); }
                }
                _ => {}
            },
        }
    };
    let room = Arc::new(room);
    *cleanup = Some(room.clone());
    if let Some(exchange) = &mut exchange {
        exchange.begin(&room);
    }
    if let Some(permission) = room.local_participant().permission() {
        config.speak = permission.can_publish
            && (permission.can_publish_sources.is_empty() || permission.can_publish_sources.contains(&2));
        config.video = permission.can_publish
            && (permission.can_publish_sources.is_empty() || permission.can_publish_sources.contains(&1));
        config.stream = permission.can_publish
            && (permission.can_publish_sources.is_empty() || permission.can_publish_sources.contains(&3));
    }
    state.send_modify(|s| {
        s.can_speak = config.speak;
        s.can_video = config.video;
        s.can_stream = config.stream;
    });
    // A room connection does not depend on microphone availability.
    state.send_modify(|s| s.phase = Phase::Connected);
    let prepared = prepare_microphone(config, state);
    let (mut audio, mut mic) = match prepared {
        Some((audio, mic)) => (Some(audio), Some(mic)),
        None => (None, None),
    };
    immediate_audio.lock().unwrap_or_else(|p| p.into_inner()).mic = mic.as_ref().map(|mic| mic.rtc_track());
    let mut _audio_guard = audio.as_ref().zip(mic.as_ref()).map(|(audio, mic)| AudioGuard(audio.clone(), mic.clone()));
    let mut mic_bitrate = microphone_bitrate(&room, config);
    let mut last_metadata_bitrate = metadata_microphone_bitrate(&room);
    let mut mic_published = config.speak && publish_microphone(&room, mic.as_ref(), mic_bitrate).await;
    if config.speak && !mic_published {
        config.muted = true;
        state.send_modify(|s| { s.error = Some("voice.micTestFailed"); s.forced_mute = true; });
    }
    let mut server_muted = parse_restrictions(&room.local_participant().metadata()).0;
    apply_audio(audio.as_ref(), mic.as_ref(), config, server_muted, state).await;
    apply_capture_processing(config);
    let mut watched: std::collections::BTreeSet<String> = std::collections::BTreeSet::new();
    // per-participant volumes: what the user saved, and the received audio tracks they apply to (identity, stream) -> (track id, sid)
    let mut volumes = super::volume_prefs::all();
    let mut audio_tracks: BTreeMap<(String, bool), (String, String)> = BTreeMap::new();
    let mut sound_nonce = 0u64;
    let mut stats_cursor = StatsCursor::default();
    state.send_modify(|s| {
        s.phase = Phase::Connected;
        s.quality = participant_quality(&room);
        s.media = participant_media(&room);
        s.speaking = speakers(&room);
    });
    sync_restrictions(&room, state);
    let mut camera: Option<Published> = None;
    let mut screen: Option<Published> = None;
    let mut cam_preview: Option<CameraPreview> = None;
    // who watches which stream: what the other participants announced, and what this client watches itself
    let mut viewers_remote: BTreeMap<String, Vec<String>> = BTreeMap::new();
    let mut viewers_local: Vec<String> = Vec::new();
    let mut readers = Readers(BTreeMap::new());
    let mut key_retry = tokio::time::interval(Duration::from_millis(500));
    let mut capture_health = tokio::time::interval(Duration::from_secs(1));
    capture_health.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
    let mut stats_tick = tokio::time::interval(Duration::from_secs(2));
    stats_tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
    loop {
        tokio::select! {
            _ = stats_tick.tick() => {
                if let Ok(raw) = room.get_stats().await {
                    let stats = stats_cursor.read(&raw);
                    let screen_live = screen.as_ref().map(|published| published.capture.live());
                    state.send_modify(|s| { s.stats = Some(stats); s.screen_live = screen_live; });
                }
            }
            _ = key_retry.tick(), if exchange.as_ref().is_some_and(|exchange| exchange.retries_pending()) => {
                if let Some(exchange) = &mut exchange { if exchange.retry_due() { exchange.hello(&room, None).await; } }
            }
            _ = capture_health.tick(), if camera.is_some() || screen.is_some() => {
                if camera.as_ref().is_some_and(|p| p.capture.finished()) {
                    stop_video(&room, &mut camera, false, config, state).await;
                    state.send_modify(|s| s.error = Some(capture::StartError::Capture.message(false)));
                }
                if screen.as_ref().is_some_and(|p| p.capture.finished()) {
                    stop_video(&room, &mut screen, true, config, state).await;
                    state.send_modify(|s| s.error = Some(capture::StartError::Capture.message(true)));
                }
            }
            command = commands.recv() => {
                let Some(command) = command else { break };
                if audio.is_none() && matches!(&command, Command::Audio { muted: false, .. } | Command::PushToTalk(true)) {
                    if let Some((new_audio, new_mic)) = prepare_microphone(config, state) {
                        immediate_audio.lock().unwrap_or_else(|p| p.into_inner()).mic = Some(new_mic.rtc_track());
                        _audio_guard = Some(AudioGuard(new_audio.clone(), new_mic.clone()));
                        audio = Some(new_audio);
                        mic = Some(new_mic);
                    }
                }
                match command {
                    Command::Preview(enabled) => {
                        config.preview = enabled;
                        if let Some(published) = screen.as_mut() {
                            published.preview = if enabled { Some(super::preview::Preview::start(published.track.rtc_track(), config.session.clone(), config.guild.clone(), config.channel.clone(), published.sid.to_string())) } else { None };
                        }
                    }
                    Command::View(visible) => {
                        viewing = visible;
                        apply_subscriptions(&room, viewing, &watched);
                        if visible {
                            for publication in room.local_participant().track_publications().values() {
                                if let Some(LocalTrack::Video(track)) = publication.track() {
                                    let key = track.sid().to_string();
                                    if let Some(old) = readers.0.remove(&key) { old.abort(); }
                                    let (identity, screen) = (room.local_participant().identity().to_string(), publication.source() == TrackSource::Screenshare);
                                    readers.0.insert(key.clone(), video_reader(track.rtc_track(), key, identity, screen, state.clone()));
                                }
                            }
                        } else {
                            for reader in readers.0.values() { reader.abort(); }
                            readers.0.clear();
                            state.send_modify(|s| s.videos.clear());
                        }
                    }
                    Command::Audio { muted, deaf } => {
                        config.muted = muted; config.deaf = deaf;
                        // An unmute drops the lock of an earlier failure at once: the UI follows `forced_mute` back to muted
                        // on every snapshot, and publishing the microphone below takes long enough for it to undo the click.
                        state.send_modify(|s| { s.error = None; if !muted { s.forced_mute = false; } });
                        if !muted && !deaf && config.speak && !server_muted && !mic_published {
                            mic_published = publish_microphone(&room, mic.as_ref(), mic_bitrate).await;
                            if !mic_published {
                                config.muted = true;
                                state.send_modify(|s| s.error = Some("voice.micTestFailed"));
                            }
                        }
                        apply_audio(audio.as_ref(), mic.as_ref(), config, server_muted, state).await;
                        for participant in room.remote_participants().values() {
                            for publication in participant.track_publications().values() {
                                if let Some(RemoteTrack::Audio(track)) = publication.track() {
                                    if deaf { track.disable(); } else { track.enable(); }
                                }
                            }
                        }
                    }
                    Command::PushToTalk(active) => {
                        config.ptt_active = active;
                        if active && config.speak && !config.deaf && !server_muted && !mic_published {
                            mic_published = publish_microphone(&room, mic.as_ref(), mic_bitrate).await;
                        }
                        apply_audio(audio.as_ref(), mic.as_ref(), config, server_muted, state).await;
                    }
                    Command::InputMode { push_to_talk } => {
                        config.push_to_talk = push_to_talk;
                        apply_capture_processing(config);
                        config.ptt_active = false;
                        apply_audio(audio.as_ref(), mic.as_ref(), config, server_muted, state).await;
                    }
                    Command::Devices { input, output } => {
                        config.input_device = input.clone();
                        config.output_device = output.clone();
                        if audio.is_none() {
                            if let Some((new_audio, new_mic)) = prepare_microphone(config, state) {
                                immediate_audio.lock().unwrap_or_else(|p| p.into_inner()).mic = Some(new_mic.rtc_track());
                                _audio_guard = Some(AudioGuard(new_audio.clone(), new_mic.clone()));
                                audio = Some(new_audio);
                                mic = Some(new_mic);
                            }
                        }
                        if let Some(Err(error)) = audio.as_ref().map(|audio| apply_devices(audio, &input, &output)) {
                            eprintln!("voice: device selection failed: {error}");
                            crate::diagnostics::record(&format!("voice: device selection failed: {error}"));
                            state.send_modify(|s| s.error = Some("voice.deviceApplyFailed"));
                            config.muted = true;
                        }
                        if config.speak && !mic_published { mic_published = publish_microphone(&room, mic.as_ref(), mic_bitrate).await; }
                        // SDK hot-swap can restart an initialized microphone.
                        apply_audio(audio.as_ref(), mic.as_ref(), config, server_muted, state).await;
                    }
                    Command::Processing { noise_suppression, input_volume, auto_gain, input_sensitivity } => {
                        config.auto_gain = auto_gain; config.input_sensitivity = input_sensitivity; config.noise_suppression = noise_suppression;
                        config.input_volume = input_volume;
                        apply_capture_processing(config);
                        if let Some(audio) = audio.as_ref() { configure_audio_processing(audio, config); }
                    }
                    Command::AudioBitrate(bitrate) => {
                        if bitrate > 0 {
                            config.audio_bitrate = Some(bitrate);
                            mic_bitrate = microphone_bitrate(&room, config);
                            apply_microphone_bitrate(mic.as_ref(), mic_bitrate, mic_published);
                        }
                    }
                    Command::Sources => {
                        match tokio::task::spawn_blocking(capture::sources).await {
                            Ok(sources) => state.send_modify(|s| s.sources = sources),
                            Err(_) => state.send_modify(|s| s.error = Some("voice.noDevices")),
                        }
                    }
                    Command::Quality { screen: is_screen, limits } => {
                        if is_screen { config.screen = Some(limits); } else { config.camera = Some(limits); }
                        let slot = if is_screen { &mut screen } else { &mut camera };
                        if let Some(active) = slot.as_mut() {
                            let (limits, _) = policy(config, is_screen).await;
                            if active.limits != limits {
                                match active.capture.set_limits(&active.track, limits) {
                                    Ok(()) => active.limits = limits,
                                    Err(error) => {
                                        eprintln!("voice: live quality change failed: {error}");
                                        state.send_modify(|s| s.error = Some(capture::StartError::Publish.message(is_screen)));
                                    }
                                }
                            }
                        }
                    }
                    Command::Volume { identity, stream, volume } => {
                        if let Some((id, _)) = audio_tracks.get(&(identity.clone(), stream)) {
                            set_track_volume(id, volume);
                        }
                        volumes.insert((identity, stream), volume);
                    }
                    Command::Watch(identities) => {
                        watched = identities.into_iter().collect();
                        apply_subscriptions(&room, viewing, &watched);
                    }
                    Command::Sound(id) => {
                        let payload = serde_json::json!({"v": 1, "id": id, "guild": config.guild}).to_string().into_bytes();
                        let _ = room.local_participant().publish_data(livekit::DataPacket {
                            payload,
                            topic: Some(SOUND_TOPIC.to_owned()),
                            reliable: true,
                            ..Default::default()
                        }).await;
                    }
                    Command::Permissions { speak, video, stream } => {
                        config.speak = speak; config.video = video; config.stream = stream;
                        state.send_modify(|s| { s.can_speak = speak; s.can_video = video; s.can_stream = stream; });
                        if speak && !mic_published { mic_published = publish_microphone(&room, mic.as_ref(), mic_bitrate).await; }
                        apply_audio(audio.as_ref(), mic.as_ref(), config, server_muted, state).await;
                        if !video { stop_video(&room, &mut camera, false, config, state).await; }
                        if !stream { stop_video(&room, &mut screen, true, config, state).await; }
                    }
                    Command::PreviewCamera { source, picker } => {
                        if source.is_none() && cam_preview.as_ref().is_some_and(|preview| preview.picker != picker) {
                            continue;
                        }
                        stop_camera_preview(&mut cam_preview, state).await;
                        if let Some(source) = source {
                            let track = camera.as_ref().filter(|p| p.selection == source).map(|p| p.track.rtc_track());
                            cam_preview = Some(CameraPreview::start(source, picker, track, state.clone()));
                        }
                    }
                    Command::StopVideo { screen: is_screen } => {
                        stop_video(&room, if is_screen { &mut screen } else { &mut camera }, is_screen, config, state).await;
                    }
                    Command::Video { source, audio: share_audio } => {
                        let is_screen = source.screen();
                        if if is_screen { !config.stream } else { !config.video } {
                            state.send_modify(|s| s.error = Some(if is_screen {
                                "voicePermission.streamTitle"
                            } else {
                                "voicePermission.videoTitle"
                            }));
                            continue;
                        }
                        if !is_screen {
                            stop_camera_preview(&mut cam_preview, state).await;
                        }
                        let slot = if is_screen { &mut screen } else { &mut camera };
                        start_video(&room, slot, source, share_audio, config, state).await;
                    }
                }
            }
            event = events.recv() => {
                let Some(event) = event else { break };
                // the watched streams change with these; a reconnect or the first connect announces them again
                let viewers_changed = matches!(event, RoomEvent::TrackSubscribed { .. } | RoomEvent::TrackUnsubscribed { .. } | RoomEvent::TrackUnpublished { .. } | RoomEvent::ParticipantDisconnected(..));
                let viewers_announce = matches!(event, RoomEvent::Reconnected | RoomEvent::Connected { .. });
                if let RoomEvent::ParticipantDisconnected(participant) = &event {
                    viewers_remote.remove(participant.identity().as_str());
                }
                match event {
                    RoomEvent::DataReceived { payload, topic, participant: Some(participant), .. }
                        if super::watch_together::ENABLED && topic.as_deref() == Some(super::watch_together::TOPIC) && payload.len() <= 1024 =>
                    {
                        if let Ok(message) = serde_json::from_slice::<serde_json::Value>(&payload) {
                            if let (Some(playing), Some(pos)) = (message["playing"].as_bool(), message["pos"].as_f64()) {
                                if message["v"] == 1 && message["t"] == "tick" && (0.0..172_800.0).contains(&pos) {
                                    state.send_modify(|snapshot| {
                                        let seq = snapshot.watch_tick.as_ref().map_or(1, |tick| tick.seq.wrapping_add(1));
                                        snapshot.watch_tick = Some(super::watch_together::Tick {
                                            seq, sender: participant.identity().to_string(), playing, pos: pos as i64,
                                        });
                                    });
                                }
                            }
                        }
                    }
                    RoomEvent::DataReceived { payload, topic, participant: None, .. }
                        if super::watch_together::ENABLED && topic.as_deref() == Some(super::watch_together::TOPIC) && payload.len() <= 1024 =>
                    {
                        if serde_json::from_slice::<serde_json::Value>(&payload).is_ok_and(|message| {
                            message["v"] == 1 && matches!(message["t"].as_str(), Some("load" | "state" | "stop"))
                        }) {
                            state.send_modify(|snapshot| snapshot.watch_revision = snapshot.watch_revision.wrapping_add(1));
                        }
                    }
                    RoomEvent::DataReceived { payload, topic, participant: Some(participant), .. } if topic.as_deref() == Some(VIEWERS_TOPIC) => {
                        if payload.len() <= 2048 {
                            if let Ok(message) = serde_json::from_slice::<serde_json::Value>(&payload) {
                                if message["v"] == 1 && message["t"] == "hello" {
                                    send_viewers(&room, serde_json::json!({"v": 1, "t": "watch", "p": viewers_local}), Some(participant.identity().to_string())).await;
                                } else if message["v"] == 1 && message["t"] == "watch" {
                                    if let Some(list) = message["p"].as_array() {
                                        let list = list.iter().filter_map(|id| id.as_str().map(str::to_owned)).take(16).collect();
                                        viewers_remote.insert(participant.identity().to_string(), list);
                                        rebuild_viewers(&room, &viewers_remote, &viewers_local, state);
                                    }
                                }
                            }
                        }
                    }
                    RoomEvent::DataReceived { payload, topic, participant: Some(participant), .. } if topic.as_deref() == Some(super::exchange::TOPIC) => {
                        if let Some(exchange) = &mut exchange { exchange.receive(&room, &participant, &payload).await; }
                    }
                    RoomEvent::DataReceived { payload, topic, participant, .. } if topic.as_deref() == Some(SOUND_TOPIC) => {
                        if let Some(_participant) = participant {
                            if payload.len() <= 200 {
                                if let Ok(message) = serde_json::from_slice::<serde_json::Value>(&payload) {
                                    if let Some(id) = message["id"].as_str().filter(|_| message["v"] == 1 && message["guild"].as_str() == Some(config.guild.as_str())) {
                                        sound_nonce += 1;
                                        let event = SoundEvent { nonce: sound_nonce, id: id.to_owned() };
                                        state.send_modify(|s| s.sound = Some(event));
                                    }
                                }
                            }
                        }
                    }
                    RoomEvent::ParticipantConnected(participant) => {
                        if let Some(exchange) = &exchange { exchange.hello(&room, Some(participant.identity().to_string())).await; }
                        sync_participants(&room, state);
                    }
                    RoomEvent::ParticipantDisconnected(participant) => {
                        if let Some(exchange) = &mut exchange { exchange.left(&room, &participant).await; }
                        sync_participants(&room, state);
                    }
                    RoomEvent::ActiveSpeakersChanged { .. } | RoomEvent::ConnectionQualityChanged { .. }
                    | RoomEvent::TrackMuted { .. } | RoomEvent::TrackUnmuted { .. } => {
                        sync_participants(&room, state);
                    }
                    RoomEvent::ParticipantMetadataChanged { participant: Participant::Local(_), .. } => {
                        sync_restrictions(&room, state);
                        let next_server_muted = parse_restrictions(&room.local_participant().metadata()).0;
                        if next_server_muted != server_muted {
                            server_muted = next_server_muted;
                            apply_audio(audio.as_ref(), mic.as_ref(), config, server_muted, state).await;
                        }
                        let next = metadata_microphone_bitrate(&room);
                        if next.is_some() && next != last_metadata_bitrate {
                            config.audio_bitrate = next;
                            last_metadata_bitrate = next;
                        }
                        mic_bitrate = microphone_bitrate(&room, config);
                        apply_microphone_bitrate(mic.as_ref(), mic_bitrate, mic_published);
                    }
                    RoomEvent::Connected { participants_with_tracks } => {
                        for (participant, publications) in participants_with_tracks {
                            for publication in publications { configure_subscription(&publication, wanted(&publication, participant.identity().as_str(), viewing, &watched)); }
                        }
                        sync_participants(&room, state);
                    }
                    RoomEvent::TrackPublished { publication, participant } => {
                        configure_subscription(&publication, wanted(&publication, participant.identity().as_str(), viewing, &watched));
                        sync_participants(&room, state);
                    }
                    RoomEvent::LocalTrackPublished { track: LocalTrack::Video(track), publication, .. } if viewing => {
                        let key = track.sid().to_string();
                        if let Some(old) = readers.0.remove(&key) { old.abort(); }
                        let (identity, screen) = (room.local_participant().identity().to_string(), publication.source() == TrackSource::Screenshare);
                        readers.0.insert(key.clone(), video_reader(track.rtc_track(), key, identity, screen, state.clone()));
                        sync_participants(&room, state);
                    }
                    RoomEvent::LocalTrackUnpublished { publication, .. } => {
                        let key = publication.sid().to_string();
                        if let Some(reader) = readers.0.remove(&key) { reader.abort(); }
                        state.send_modify(|s| { s.videos.remove(&key); });
                        sync_participants(&room, state);
                    }
                    RoomEvent::LocalTrackPublished { .. } | RoomEvent::TrackUnpublished { .. } => sync_participants(&room, state),
                    RoomEvent::ParticipantPermissionChanged { participant: Participant::Local(_), .. } => {
                        if let Some(permission) = room.local_participant().permission() {
                            config.speak = permission.can_publish && (permission.can_publish_sources.is_empty() || permission.can_publish_sources.contains(&2));
                            config.video = permission.can_publish && (permission.can_publish_sources.is_empty() || permission.can_publish_sources.contains(&1));
                            config.stream = permission.can_publish && (permission.can_publish_sources.is_empty() || permission.can_publish_sources.contains(&3));
                            state.send_modify(|s| { s.can_speak = config.speak; s.can_video = config.video; s.can_stream = config.stream; });
                            if config.speak && !mic_published { mic_published = publish_microphone(&room, mic.as_ref(), mic_bitrate).await; }
                            apply_audio(audio.as_ref(), mic.as_ref(), config, server_muted, state).await;
                            if !config.video { stop_video(&room, &mut camera, false, config, state).await; }
                            if !config.stream { stop_video(&room, &mut screen, true, config, state).await; }
                        }
                    }
                    RoomEvent::Reconnecting => state.send_modify(|s| s.phase = Phase::Reconnecting),
                    RoomEvent::Reconnected => {
                        apply_microphone_bitrate(mic.as_ref(), mic_bitrate, mic_published);
                        apply_audio(audio.as_ref(), mic.as_ref(), config, server_muted, state).await;
                        apply_subscriptions(&room, viewing, &watched);
                        if let Some(exchange) = &exchange { exchange.hello(&room, None).await; }
                        sync_participants(&room, state);
                        state.send_modify(|s| { s.reconnect_generation += 1; s.phase = Phase::Connected; });
                    },
                    RoomEvent::Disconnected { reason } => {
                        use livekit::DisconnectReason;
                        crate::diagnostics::record(&format!("voice: room disconnected: {reason:?}"));
                        let kind = match reason {
                            DisconnectReason::ParticipantRemoved | DisconnectReason::RoomDeleted | DisconnectReason::ServerShutdown => Disconnect::Removed,
                            DisconnectReason::DuplicateIdentity => Disconnect::Takeover,
                            _ => Disconnect::Other,
                        };
                        state.send_modify(|s| { s.remote_disconnect = true; s.disconnect = kind; });
                        break;
                    }
                    RoomEvent::TrackSubscribed { track, participant, publication } => match track {
                        RemoteTrack::Audio(track) => {
                            // the saved volume of this person's microphone or stream sound applies as soon as it arrives
                            let key = (participant.identity().to_string(), publication.source() == TrackSource::ScreenshareAudio);
                            let id = track.rtc_track().id();
                            if let Some(volume) = volumes.get(&key) {
                                set_track_volume(&id, *volume);
                            }
                            audio_tracks.insert(key, (id, track.sid().to_string()));
                            if config.deaf { track.disable(); }
                            immediate_audio.lock().unwrap_or_else(|p| p.into_inner()).remote.insert(track.sid().to_string(), track.rtc_track());
                        }
                        RemoteTrack::Video(track) if viewing => {
                            let sid = track.sid().to_string();
                            if let Some(old) = readers.0.remove(&sid) { old.abort(); }
                            let (identity, screen) = (participant.identity().to_string(), publication.source() == TrackSource::Screenshare);
                            readers.0.insert(sid.clone(), video_reader(track.rtc_track(), sid, identity, screen, state.clone()));
                        }
                        _ => {}
                    },
                    RoomEvent::TrackUnsubscribed { track, .. } => {
                        let sid = track.sid().to_string();
                        audio_tracks.retain(|_, (_, track_sid)| *track_sid != sid);
                        immediate_audio.lock().unwrap_or_else(|p| p.into_inner()).remote.remove(&sid);
                        if let Some(reader) = readers.0.remove(&sid) { reader.abort(); }
                        state.send_modify(|s| { s.videos.remove(&sid); });
                    }
                    RoomEvent::E2eeStateChanged { state: encryption, .. } => {
                        use livekit::webrtc::native::frame_cryptor::EncryptionState;
                        if matches!(encryption, EncryptionState::EncryptionFailed | EncryptionState::InternalError) {
                            // Never downgrade a requested encrypted session to plaintext.
                            state.send_modify(|s| s.error = Some("voice.nativeEncryptionFailed"));
                        }
                    }
                    _ => {}
                }
                if viewers_announce {
                    send_viewers(&room, serde_json::json!({"v": 1, "t": "hello"}), None).await;
                    send_viewers(&room, serde_json::json!({"v": 1, "t": "watch", "p": viewers_local}), None).await;
                }
                if viewers_changed || viewers_announce {
                    refresh_viewers(&room, &viewers_remote, &mut viewers_local, state).await;
                }
            }
        }
    }
    drop(camera);
    drop(screen);
    if let Some(mic) = &mic {
        mic.disable();
        mic.mute();
    }
    if let Some(audio) = &audio { let _ = audio.stop_recording(); }
    drop(readers);
    let _ = tokio::time::timeout(Duration::from_secs(5), room.close()).await;
    Ok(())
}

fn configure_audio_processing(audio: &PlatformAudio, config: &Config) {
    let _ = audio.configure_audio_processing(AudioProcessingOptions {
        echo_cancellation: true,
        noise_suppression: false,
        auto_gain_control: config.auto_gain,
        prefer_hardware_processing: false,
    });
}

/// Apply optional RNNoise and manual gain at the microphone device, before WebRTC.
fn apply_capture_processing(config: &Config) {
    webrtc_sys::audio_track::configure_microphone_activity(!config.push_to_talk, config.input_sensitivity);
    let gain_percent = config.input_volume.clamp(0.0, 200.0).round() as u32;
    webrtc_sys::audio_track::ffi::configure_native_microphone(gain_percent, config.noise_suppression);
    crate::diagnostics::record(&format!(
        "voice: native microphone gain={gain_percent}% rnnoise={}",
        config.noise_suppression
    ));
}

/// The output volume of a received audio track (0.0–2.0 from the sliders; WebRTC takes 0–10 with 1 = unchanged).
fn set_track_volume(track_id: &str, volume: f32) {
    let _ = webrtc_sys::audio_track::ffi::set_audio_track_volume(track_id.to_owned(), f64::from(volume));
}

const VIEWERS_TOPIC: &str = "jubbio.stream-viewers";

/// Identities of the remote participants whose screen share this client receives (`getWatchedStreamIdentities`).
fn watched_streams(room: &Room) -> Vec<String> {
    let mut list: Vec<String> = room
        .remote_participants()
        .values()
        .filter(|participant| {
            participant.track_publications().values().any(|publication| publication.source() == TrackSource::Screenshare && publication.is_subscribed())
        })
        .map(|participant| participant.identity().to_string())
        .collect();
    list.sort();
    list
}

async fn send_viewers(room: &Room, message: serde_json::Value, destination: Option<String>) {
    let Ok(payload) = serde_json::to_vec(&message) else { return };
    let _ = room
        .local_participant()
        .publish_data(livekit::DataPacket {
            payload,
            topic: Some(VIEWERS_TOPIC.to_owned()),
            reliable: true,
            destination_identities: destination.into_iter().map(Into::into).collect(),
        })
        .await;
}

/// Publisher -> viewers, from the lists everybody announced and our own; publishers that left the room are dropped.
fn rebuild_viewers(room: &Room, remote: &BTreeMap<String, Vec<String>>, local: &[String], state: &watch::Sender<Snapshot>) {
    let me = room.local_participant().identity().to_string();
    let known = |id: &str| id == me || room.remote_participants().values().any(|participant| participant.identity().as_str() == id);
    let mut map: BTreeMap<String, Vec<String>> = BTreeMap::new();
    let mut add = |viewer: &str, publisher: &str| {
        if !known(publisher) {
            return;
        }
        let list = map.entry(publisher.to_owned()).or_default();
        if !list.iter().any(|existing| existing == viewer) {
            list.push(viewer.to_owned());
        }
    };
    for (viewer, publishers) in remote {
        for publisher in publishers {
            add(viewer, publisher);
        }
    }
    for publisher in local {
        add(&me, publisher);
    }
    state.send_modify(|s| s.viewers = map);
}

async fn refresh_viewers(room: &Room, remote: &BTreeMap<String, Vec<String>>, local: &mut Vec<String>, state: &watch::Sender<Snapshot>) {
    let next = watched_streams(room);
    if next != *local {
        *local = next;
        send_viewers(room, serde_json::json!({"v": 1, "t": "watch", "p": local}), None).await;
    }
    rebuild_viewers(room, remote, local, state);
}

fn video_reader(
    track: livekit::webrtc::video_track::RtcVideoTrack,
    key: String,
    identity: String,
    screen: bool,
    state: watch::Sender<Snapshot>,
) -> tokio::task::JoinHandle<()> {
    tokio::spawn(read_video(track, key, identity, screen, state))
}

struct CameraPreview {
    key: String,
    picker: bool,
    task: tokio::task::JoinHandle<()>,
}

impl CameraPreview {
    fn start(
        source: Source, picker: bool, track: Option<livekit::webrtc::video_track::RtcVideoTrack>,
        state: watch::Sender<Snapshot>,
    ) -> Self {
        let key = if picker { super::ui::picker_camera_key(&source) } else { "preview".to_owned() };
        let frame_key = key.clone();
        let task = tokio::spawn(async move {
            if let Some(track) = track {
                read_video(track, frame_key, "preview".into(), false, state).await;
                return;
            }
            let limits = if picker {
                capture::VideoLimits::new(640, 360, 20, 1000)
            } else {
                capture::VideoLimits::new(1280, 720, 24, 1000)
            };
            let mut capture = match capture::start(source, limits).await {
                Ok(capture) => capture,
                Err(error) => {
                    camera_preview_error(&state, &frame_key, picker, error);
                    return;
                }
            };
            let track = LocalVideoTrack::create_video_track("preview", capture.source());
            let mut health = tokio::time::interval(Duration::from_secs(1));
            let ended = async {
                loop {
                    health.tick().await;
                    if capture.finished() { break; }
                }
            };
            tokio::select! {
                _ = ended => {},
                _ = read_video(track.rtc_track(), frame_key.clone(), "preview".into(), false, state.clone()) => {},
            }
            capture.shutdown().await;
            camera_preview_error(&state, &frame_key, picker, capture::StartError::Capture);
        });
        Self { key, picker, task }
    }
}

impl Drop for CameraPreview {
    fn drop(&mut self) {
        self.task.abort();
    }
}

async fn stop_camera_preview(slot: &mut Option<CameraPreview>, state: &watch::Sender<Snapshot>) {
    if let Some(mut preview) = slot.take() {
        preview.task.abort();
        // Wait for the previous capture to release the device before opening it again.
        let _ = (&mut preview.task).await;
        state.send_modify(|s| {
            s.videos.remove(&preview.key);
            if preview.picker { s.picker_camera_error = None; }
        });
    }
}

fn camera_preview_error(state: &watch::Sender<Snapshot>, key: &str, picker: bool, error: capture::StartError) {
    state.send_modify(|s| {
        s.videos.remove(key);
        if picker {
            s.picker_camera_error = Some((key.into(), error.message(false)));
        } else {
            s.error = Some(error.message(false));
        }
    });
}

async fn read_video(
    track: livekit::webrtc::video_track::RtcVideoTrack,
    key: String,
    identity: String,
    screen: bool,
    state: watch::Sender<Snapshot>,
) {
    let mut stream = NativeVideoStream::new(track);
    static NEXT_STREAM: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
    let stream_id = NEXT_STREAM.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let mut playback: Option<Arc<super::video_image::VideoPlayback>> = None;
    let mut dimensions = (0, 0);
    while let Some(frame) = stream.next().await {
        let buffer = frame.buffer;
        let (w, h) = (buffer.width(), buffer.height());
        if w == 0 || h == 0 || w > 7680 || h > 4320 {
            continue;
        }
        {
            let pixels = Arc::new(super::video_image::VideoImage::new(buffer));
            let image = Arc::new(gpui::RenderImage::from_planar(stream_id, pixels.clone()));
            let player = playback.get_or_insert_with(|| Arc::new(super::video_image::VideoPlayback::new(image.clone())));
            player.publish(image);
            // A frame update changes only video paint. Publish a UI snapshot for a new track/size.
            if dimensions == (w, h) { continue; }
            dimensions = (w, h);
            let source: Arc<dyn gpui::ImageStream> = player.clone();
            let image = Arc::new(gpui::RenderImage::from_planar(stream_id, pixels).with_stream(Arc::downgrade(&source)));
            state.send_modify(|s| {
                s.videos.insert(
                    key.clone(),
                    Video {
                        identity: identity.clone(),
                        screen,
                        image,
                        _playback: player.clone(),
                    },
                );
            });
        }
    }
    state.send_modify(|s| {
        s.videos.remove(&key);
    });
}

/// Publishing can initialize the endpoint before samples start flowing.
/// Starting an already running ADM is idempotent on its worker thread.
async fn start_capture(audio: &PlatformAudio) -> Result<(), String> {
    let mut last = String::new();
    for attempt in 0..5u64 {
        match audio.start_recording() {
            Ok(()) => return Ok(()),
            Err(error) => last = error.to_string(),
        }
        if attempt < 4 {
            tokio::time::sleep(Duration::from_millis(150 * (attempt + 1))).await;
        }
    }
    Err(format!("capture start: {last}"))
}

fn should_mute_microphone(
    muted: bool,
    deaf: bool,
    speak: bool,
    push_to_talk: bool,
    ptt_active: bool,
    server_muted: bool,
) -> bool {
    // PTT is a local gate on the same track, not a mute: the gateway state and the web stay unchanged.
    // With push-to-talk the held key decides, not the self-mute choice (React `setMicrophoneEnabledPTT`).
    let gated = if push_to_talk { !ptt_active } else { muted };
    gated || deaf || !speak || server_muted
}

async fn apply_audio(
    audio: Option<&PlatformAudio>,
    mic: Option<&LocalAudioTrack>,
    config: &Config,
    server_muted: bool,
    state: &watch::Sender<Snapshot>,
) {
    let (Some(audio), Some(mic)) = (audio, mic) else {
        state.send_modify(|s| { s.muted = true; s.forced_mute = true; s.error = Some("voice.micTestFailed"); });
        return;
    };
    configure_audio_processing(audio, config);
    // APM is configured separately so changing AGC does not restart capture.
    let muted = should_mute_microphone(
        config.muted,
        config.deaf,
        config.speak,
        config.push_to_talk,
        config.ptt_active,
        server_muted,
    );
    let mut capture_failed = false;
    if muted {
        // `LocalAudioTrack::mute()` returns early when `info.muted` is already true without disabling
        // the underlying WebRTC track, so always gate the native track directly as well.
        mic.disable();
        mic.mute();
        let _ = audio.stop_recording();
    } else {
        match start_capture(audio).await {
            Ok(()) => {
                // A fast UI gate may have disabled the RTC track without changing publication state.
                mic.enable();
                mic.unmute();
                state.send_modify(|s| {
                    if matches!(s.error, Some("voice.micTestFailed" | "voice.deviceApplyFailed")) { s.error = None; }
                });
            }
            Err(error) => {
                eprintln!("voice: start_recording failed: {error:?}");
                crate::diagnostics::record(&format!("voice: microphone capture start failed: {error}"));
                mic.disable();
                mic.mute();
                let _ = audio.stop_recording();
                capture_failed = true;
                state.send_modify(|s| s.error = Some("voice.micTestFailed"));
            }
        }
    }
    state.send_modify(|s| {
        s.muted = config.muted || config.deaf || !config.speak || server_muted || capture_failed;
        s.forced_mute = !config.speak || capture_failed
            || matches!(s.error, Some("voice.micTestFailed" | "voice.deviceApplyFailed"));
    });
}

/// Selects saved ADM devices, handling streams initialized before or during a call.
fn apply_devices(audio: &PlatformAudio, input: &str, output: &str) -> Result<(), String> {
    use livekit::prelude::{PlayoutDeviceId, RecordingDeviceId};
    let mut errors = Vec::new();
    for (is_input, saved_id) in [(true, input), (false, output)] {
        let available: Vec<String> = if is_input {
            audio.recording_devices().map(|device| device.id.as_str().to_owned()).collect()
        } else {
            audio.playout_devices().map(|device| device.id.as_str().to_owned()).collect()
        };
        let selected = device_selection::available_or_default(saved_id, available.iter().map(String::as_str));
        if selected != saved_id {
            crate::diagnostics::record(&format!("voice: saved {} device is unavailable in native audio; using system default", if is_input { "input" } else { "output" }));
        }
        let selection = (|| {
            #[cfg(windows)]
            let resolved = if selected == super::prefs::DEFAULT {
                super::devices::system_default(is_input)?
            } else {
                selected.to_owned()
            };
            #[cfg(windows)]
            let id = resolved.as_str();
            #[cfg(not(windows))]
            let id = selected;
            if is_input {
                // which endpoint the microphone is opened on, and what the ADM offers
                eprintln!("voice: microphone endpoint {id:?}");
                for device in audio.recording_devices() {
                    eprintln!("voice:   recording device #{} {:?} id={}", device.index, device.name, device.id.as_str());
                }
            }
            // Use stop/select/reinitialize even at join: acquiring the ADM may
            // already have initialized playback. Cold setters then fail.
            let result = if id == super::prefs::DEFAULT {
                if is_input {
                    audio.switch_recording_device_by_index(0)
                } else {
                    audio.switch_playout_device_by_index(0)
                }
            } else if is_input {
                audio.switch_recording_device(&RecordingDeviceId::from_unchecked_guid(id))
            } else {
                audio.switch_playout_device(&PlayoutDeviceId::from_unchecked_guid(id))
            };
            result.map_err(|e| e.to_string())
        })();
        if let Err(error) = selection {
            errors.push(format!("{}: {error}", if is_input { "Microphone" } else { "Output" }));
        }
    }
    if errors.is_empty() {
        Ok(())
    } else {
        Err(errors.join("; "))
    }
}
// Keep quiet speech and word endings after capture processing by sending continuous audio.
fn microphone_options(bitrate: u64) -> TrackPublishOptions {
    TrackPublishOptions {
        source: TrackSource::Microphone,
        audio_encoding: Some(livekit::options::AudioEncoding { max_bitrate: bitrate, ..livekit::options::audio::MUSIC.encoding }),
        red: true,
        dtx: false,
        ..Default::default()
    }
}

/// Prefer H264 only when this build actually offers a hardware H264 encoder.
/// Electron's Chromium backends are not available automatically in native libwebrtc.
fn optimal_codec() -> livekit::options::VideoCodec {
    encoder_profile().0
}

fn encoder_profile() -> (livekit::options::VideoCodec, livekit::webrtc::rtp_sender::VideoEncoderBackend) {
    use livekit::webrtc::{peer_connection_factory::PeerConnectionFactory, rtp_sender::VideoEncoderBackend as Backend, video_codec::VideoCodec};
    static PROFILE: OnceLock<(livekit::options::VideoCodec, Backend)> = OnceLock::new();
    *PROFILE.get_or_init(|| {
        let available: Vec<_> = Backend::list_available().into_iter().collect();
        let hardware_h264 = available.contains(&Backend::Hardware)
            && PeerConnectionFactory::default().video_encoder_codecs(Backend::Hardware).contains(&VideoCodec::H264);
        let profile = if hardware_h264 { (livekit::options::VideoCodec::H264, Backend::Hardware) } else { (livekit::options::VideoCodec::VP8, Backend::Software) };
        eprintln!("voice: video encoder backends {available:?}; selected {profile:?}");
        crate::diagnostics::record(&format!("video encoder backends {available:?}; selected {profile:?}"));
        profile
    })
}

/// Keep the requested top layer intact. Lower layers never exceed its dimensions,
/// frame rate or bitrate; modest CPUs encode fewer auxiliary layers.
fn video_options(
    is_screen: bool,
    limits: VideoLimits,
    others: usize,
    codec: livekit::options::VideoCodec,
) -> TrackPublishOptions {
    use livekit::options::VideoPreset;
    let cores = std::thread::available_parallelism().map_or(2, usize::from);
    let layer_heights: &[u32] = if others == 0 { &[] } else if is_screen { &[720] } else if cores <= 4 { &[216] } else { &[216, 540] };
    let layers: Vec<_> = layer_heights.iter().filter(|&&height| height < limits.height).map(|&height| {
        let width = (u64::from(limits.width) * u64::from(height) / u64::from(limits.height)) as u32 / 2 * 2;
        let ratio = (height as f64 / limits.height as f64).powi(2);
        VideoPreset::new(width.max(2), height, ((limits.bitrate as f64 * 1000.0 * ratio).round() as u64).max(64_000).min(limits.bitrate as u64 * 1000), limits.fps as f64)
    }).collect();
    TrackPublishOptions {
        source: if is_screen { TrackSource::Screenshare } else { TrackSource::Camera },
        video_encoding: Some(VideoEncoding { max_bitrate: limits.bitrate as u64 * 1000, max_framerate: limits.fps as f64 }),
        video_codec: codec,
        simulcast: !layers.is_empty(),
        simulcast_layers: Some(layers),
        video_encoder: if codec == encoder_profile().0 { encoder_profile().1 } else { livekit::webrtc::rtp_sender::VideoEncoderBackend::Software },
        degradation_preference: Some(livekit::webrtc::rtp_parameters::DegradationPreference::MaintainFramerateAndResolution),
        ..Default::default()
    }
}

async fn start_video(
    room: &Room,
    slot: &mut Option<Published>,
    selection: Source,
    share_audio: Option<bool>,

    config: &Config,
    state: &watch::Sender<Snapshot>,
) {
    let is_screen = selection.screen();
    let wants_audio = is_screen && share_audio.unwrap_or_else(super::quality_prefs::desktop_audio);
    let (limits, ceiling) = policy(config, is_screen).await;
    if slot.as_ref().is_some_and(|p| p.selection == selection && p.limits == limits && p.audio.is_some() == wants_audio && !p.capture.finished()) { return; }
    stop_video(room, slot, is_screen, config, state).await;
    let result = async {
        let capture = capture::start_with_limits(selection.clone(), ceiling, limits).await?;
        let resolution = capture.resolution();
        let encoding_limits = VideoLimits { width: resolution.width, height: resolution.height, ..limits };
        let track = LocalVideoTrack::create_video_track(if is_screen { "screen" } else { "camera" }, capture.source());
        let others = room.remote_participants().len();
        let codec = optimal_codec();
        let mut published = room.local_participant().publish_track(LocalTrack::Video(track.clone()), video_options(is_screen, encoding_limits, others, codec)).await;
        if published.is_err() && codec != livekit::options::VideoCodec::VP8 {
            published = room.local_participant().publish_track(LocalTrack::Video(track.clone()), video_options(is_screen, encoding_limits, others, livekit::options::VideoCodec::VP8)).await;
        }
        match published {
            Ok(publication) => Ok((capture, track, publication)),
            Err(error) => {
                eprintln!("voice: publishing {} failed: {error}", if is_screen { "screen" } else { "camera" });
                let mut capture = capture;
                capture.shutdown().await;
                Err(capture::StartError::Publish)
            }
        }
    }.await;
    match result {
        Ok((capture, track, publication)) => {
            let preview = (is_screen && config.preview).then(|| super::preview::Preview::start(track.rtc_track(), config.session.clone(), config.guild.clone(), config.channel.clone(), publication.sid().to_string()));
            let audio = if wants_audio { publish_desktop_audio(room).await } else { None };
            let audio_failed = wants_audio && audio.is_none();
            apply_capture_processing(config);
            *slot = Some(Published { selection, limits, capture, sid: publication.sid(), track, preview, audio });
            state.send_modify(|s| { if is_screen { s.screen = true; } else { s.camera = true; } s.error = audio_failed.then_some("voice.desktopAudioFailed"); });
            notify(config, is_screen, true).await;
        }
        Err(error) => {
            state.send_modify(|s| s.error = Some(error.message(is_screen)));
        }
    }
}

async fn publish_microphone(room: &Room, mic: Option<&LocalAudioTrack>, bitrate: u64) -> bool {
    let Some(mic) = mic else { return false };
    room.local_participant()
        .publish_track(
            LocalTrack::Audio(mic.clone()),
            microphone_options(bitrate),
        )
        .await
        .is_ok()
}
async fn stop_video(
    room: &Room,
    slot: &mut Option<Published>,
    screen: bool,
    config: &Config,
    state: &watch::Sender<Snapshot>,
) {
    if let Some(mut published) = slot.take() {
        drop(published.preview);
        published.capture.shutdown().await;
        drop(published.capture);
        if let Some(audio) = published.audio.take() {
            let _ = room.local_participant().unpublish_track(&audio.sid).await;
        }
        let _ = room.local_participant().unpublish_track(&published.sid).await;
        state.send_modify(|s| if screen { s.screen = false } else { s.camera = false });
        notify(config, screen, false).await;
    }
}
async fn notify(config: &Config, screen: bool, enabled: bool) {
    let (session, guild, channel) = (config.session.clone(), config.guild.clone(), config.channel.clone());
    let _ = tokio::task::spawn_blocking(move || {
        let api = crate::app_api::AppApi::for_session(session, 0)?;
        let state = crate::rest::services::voice::livekit_client::MediaState {
            video: (!screen).then_some(enabled),
            screen_share: screen.then_some(enabled),
        };
        crate::rest::services::voice::livekit_client::notify_media_state(&api, None, &state, &guild, &channel)
    })
    .await;
}
async fn policy(config: &Config, screen: bool) -> (VideoLimits, VideoLimits) {
    let requested = if screen { config.screen } else { config.camera };
    let (session, guild) = (config.session.clone(), config.guild.clone());
    let result = tokio::task::spawn_blocking(move || {
        let api = crate::app_api::AppApi::for_session(session, 0)?;
        crate::rest::services::voice::screen_share_policy::fetch_screen_share_policy(&api, Some(&guild), Some(true))
    })
    .await;
    let policy = if let Ok(Ok(policy)) = result {
        if let Some(data) = policy.data {
            if screen {
                VideoLimits::new(data.max_width, data.max_height, data.max_fps, data.max_bitrate_kbps)
            } else {
                let c = data.camera;
                VideoLimits::new(c.max_width, c.max_height, c.max_fps, c.max_bitrate_kbps)
            }
        } else if screen {
            VideoLimits::new(
                policy.max_width,
                policy.max_height,
                policy.max_fps,
                policy.max_bitrate_kbps,
            )
        } else if let Some(c) = policy.camera {
            VideoLimits::new(c.max_width, c.max_height, c.max_fps, c.max_bitrate_kbps)
        } else {
            requested.unwrap_or_default()
        }
    } else {
        // The quality dialog has already capped an explicit selection. A failed
        // policy refresh must not silently turn 1080p60 into the 720p30 default.
        requested.unwrap_or_default()
    };
    let limits = match requested {
        Some(want) => VideoLimits::new(
            i64::from(want.width.min(policy.width)),
            i64::from(want.height.min(policy.height)),
            i64::from(want.fps.min(policy.fps)),
            i64::from(want.bitrate.min(policy.bitrate)),
        ),
        None => policy,
    };
    (limits, policy)
}

#[cfg(test)]
mod runtime_tests {
    use super::*;
    use livekit::webrtc::audio_source::{native::NativeAudioSource, AudioSourceOptions, RtcAudioSource};

    #[test]
    fn selected_quality_is_the_top_layer_without_a_hidden_fps_or_size_cap() {
        for limits in [VideoLimits::new(1920, 1080, 60, 8000), VideoLimits::new(3840, 2160, 60, 20000), VideoLimits::new(640, 360, 5, 1500)] {
            for screen in [false, true] {
                let options = video_options(screen, limits, 3, livekit::options::VideoCodec::VP8);
                let encoding = options.video_encoding.unwrap();
                assert_eq!(encoding.max_framerate, limits.fps as f64);
                assert_eq!(encoding.max_bitrate, limits.bitrate as u64 * 1000);
                assert_eq!(options.degradation_preference, Some(livekit::webrtc::rtp_parameters::DegradationPreference::MaintainFramerateAndResolution));
                for layer in options.simulcast_layers.unwrap_or_default() {
                    assert!(layer.height < limits.height);
                    assert!(layer.width <= limits.width);
                    assert_eq!(layer.encoding.max_framerate, limits.fps as f64);
                    assert!(layer.encoding.max_bitrate <= encoding.max_bitrate);
                }
            }
        }
    }

    #[test]
    fn microphone_preserves_quiet_speech_and_keeps_packet_redundancy() {
        let options = microphone_options(128_000);
        assert_eq!(options.source, TrackSource::Microphone);
        assert_eq!(options.audio_encoding.unwrap().max_bitrate, 128_000);
        assert!(!options.dtx);
        assert!(options.red);
    }

    #[test]
    fn codec_cost_uses_new_frames_and_handles_resets_and_idle_streams() {
        assert_eq!(frame_processing_ms(None, 60, 0.6), None);
        assert_eq!(frame_processing_ms(Some((30, 0.3)), 60, 0.6), Some(10.0));
        assert_eq!(frame_processing_ms(Some((60, 0.6)), 60, 0.6), None);
        assert_eq!(frame_processing_ms(Some((60, 0.6)), 1, 0.01), None);
    }

    /// The capture sequence of `session()` on the real microphone: `cargo test --bin Jubbio probe_engine_capture -- --ignored --nocapture`.
    #[test]
    #[ignore = "requires an audio device"]
    fn probe_engine_capture_sequence() {
        let default = crate::voice::prefs::DEFAULT;
        for (label, enumerate_first) in [("alone", false), ("after a device list", true)] {
            if enumerate_first {
                let devices = crate::voice::devices::enumerate().map(|devices| devices.inputs.len());
                println!("device list first: {devices:?} inputs");
            }
            let audio = PlatformAudio::new().expect("platform audio");
            println!("[{label}] apply_devices: {:?}", apply_devices(&audio, default, default));
            let _ = audio.stop_recording();
            let _ = audio.configure_audio_processing(AudioProcessingOptions {
                echo_cancellation: false,
                noise_suppression: false,
                auto_gain_control: false,
                prefer_hardware_processing: false,
            });
            let mic = LocalAudioTrack::create_audio_track("microphone", audio.rtc_source());
            mic.mute();
            let started = capture_start::start_with_recovery(|| audio.start_recording(), || audio.stop_recording());
            println!("[{label}] start: {started:?}");
            let _ = audio.stop_recording();
        }
    }

    /// A device list refresh (another `PlatformAudio`) running while the call starts its microphone.
    #[test]
    #[ignore = "requires an audio device"]
    fn probe_capture_while_listing_devices() {
        let default = crate::voice::prefs::DEFAULT;
        let lister = std::thread::spawn(|| {
            for _ in 0..6 {
                let _ = crate::voice::devices::enumerate();
            }
        });
        let audio = PlatformAudio::new().expect("platform audio");
        let _ = apply_devices(&audio, default, default);
        let _ = audio.stop_recording();
        let mic = LocalAudioTrack::create_audio_track("microphone", audio.rtc_source());
        mic.mute();
        let mut results = Vec::new();
        for _ in 0..6 {
            results.push(capture_start::start_with_recovery(|| audio.start_recording(), || audio.stop_recording()));
            let _ = audio.stop_recording();
        }
        let _ = lister.join();
        println!("start while listing: {results:?}");
    }

    fn ui_engine() -> (Engine, RtcAudioTrack) {
        // Synthetic source only: these tests never open a microphone or join a room.
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        let track = runtime.block_on(async {
            let source = NativeAudioSource::new(AudioSourceOptions::default(), 48000, 1, 100);
            LocalAudioTrack::create_audio_track("runtime-regression", RtcAudioSource::Native(source)).rtc_track()
        });
        let (tx, _rx) = mpsc::unbounded_channel();
        let (_state, updates) = watch::channel(Snapshot::default());
        let (cancel, _cancelled) = tokio::sync::oneshot::channel();
        let engine = Engine {
            tx: Some(tx),
            updates,
            cancel: Some(cancel),
            immediate_audio: Arc::new(Mutex::new(ImmediateAudio {
                mic: Some(track.clone()),
                remote: BTreeMap::new(),
            })),
        };
        (engine, track)
    }

    #[test]
    fn ui_mute_and_deafen_gate_without_a_tokio_runtime() {
        let (engine, track) = ui_engine();
        assert!(tokio::runtime::Handle::try_current().is_err());
        for (muted, deaf) in [(true, false), (false, true)] {
            track.set_enabled(true);
            engine.send(Command::Audio { muted, deaf });
            assert!(!track.enabled());
        }
        track.set_enabled(true);
        engine.send(Command::PushToTalk(false));
        assert!(!track.enabled(), "releasing push-to-talk waits behind the busy engine");
    }

    #[test]
    fn ui_session_drop_gates_without_a_tokio_runtime() {
        let (engine, track) = ui_engine();
        assert!(tokio::runtime::Handle::try_current().is_err());
        track.set_enabled(true);
        drop(engine);
        assert!(!track.enabled());
    }

    #[test]
    fn stats_cursor_reads_rtt_and_first_sample_rates() {        use livekit::rtc_engine::SessionStats;
        use livekit::webrtc::stats::{dictionaries, CandidatePairStats, RtcStats};
        let pair = RtcStats::CandidatePair(CandidatePairStats {
            rtc: Default::default(),
            candidate_pair: dictionaries::CandidatePairStats {
                state: Some(livekit::webrtc::stats::IceCandidatePairState::Succeeded),
                current_round_trip_time: 0.042,
                ..Default::default()
            },
        });
        let stats = SessionStats {
            publisher_stats: vec![pair],
            subscriber_stats: Vec::new(),
        };
        let mut cursor = StatsCursor::default();
        let first = cursor.read(&stats);
        assert_eq!(first.rtt_ms, Some(42));
        // No previous sample, so no byte rate yet.
        assert_eq!(first.inbound_kbps, 0.0);
        assert_eq!(first.outbound_kbps, 0.0);
    }

    #[test]
    fn server_restrictions_come_from_local_metadata() {
        assert_eq!(parse_restrictions("{}"), (false, false, false));
        assert_eq!(parse_restrictions("not json"), (false, false, false));
        assert_eq!(
            parse_restrictions(r#"{"server_muted":true,"can_video":false,"can_stream":false}"#),
            (true, true, true)
        );
        assert_eq!(parse_restrictions(r#"{"can_video":true}"#), (false, false, false));
    }

    #[test]
    fn microphone_mute_enforces_self_deaf_permissions_server_mute_and_ptt() {
        assert!(!should_mute_microphone(false, false, true, false, false, false));
        assert!(should_mute_microphone(true, false, true, false, false, false));
        assert!(should_mute_microphone(false, true, true, false, false, false));
        assert!(should_mute_microphone(false, false, false, false, false, false));
        assert!(should_mute_microphone(false, false, true, false, false, true));
        // Push-to-talk still respects deafen, speak permission and server mute.
        assert!(!should_mute_microphone(false, false, true, true, true, false));
        assert!(should_mute_microphone(false, false, true, true, true, true));
        assert!(should_mute_microphone(false, true, true, true, true, false));
        assert!(should_mute_microphone(false, false, false, true, true, false));
        assert!(should_mute_microphone(false, false, true, true, false, false));
    }

    #[test]
    fn disabling_already_muted_local_audio_track_gates_native_rtc_track() {
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        let local = runtime.block_on(async {
            let source = NativeAudioSource::new(AudioSourceOptions::default(), 48000, 1, 100);
            LocalAudioTrack::create_audio_track("mute-regression", RtcAudioSource::Native(source))
        });
        local.mute();
        assert!(local.is_muted());
        // Simulate a desync where the underlying RTC track was re-enabled while `info.muted` stayed true.
        local.enable();
        assert!(local.is_enabled());
        // `mute()` alone returns early when `info.muted` is already true; `disable()` must gate it.
        local.disable();
        local.mute();
        assert!(!local.is_enabled());
        assert!(local.is_muted());
    }
}
