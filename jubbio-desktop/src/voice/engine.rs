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
mod output_recovery;
mod screen_client;
mod drawing;
mod share_process;
pub(crate) use share_process::run_screen_publisher;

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
#[cfg(all(test, windows))]
mod gpu_share_test;
mod desktop_budget;
#[cfg(windows)]
mod playout;
#[cfg(windows)]
mod screen_repair;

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
        #[cfg(windows)]
        output_recovery::on_rtc_message(&message);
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
#[derive(Clone, Default, Debug, serde::Serialize, serde::Deserialize)]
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
    #[cfg(windows)]
    pub(crate) gpu: Option<capture::gpu::EncoderSample>,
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
    pub desktop_kbps: Option<f32>,
    pub mic_limit_kbps: Option<u64>,
    pub loss_pct: f32,
    pub jitter_ms: f32,
    pub avail_out_kbps: Option<f32>,
    pub avail_in_kbps: Option<f32>,
    /// `UDP · host → srflx`, or empty while unknown.
    pub transport: String,
    pub videos: Vec<VideoStat>,
}
#[derive(PartialEq, Eq)]
pub(super) struct RemoteMember {
    pub name: String,
    pub sid: String,
    pub joined_at_ms: i64,
}

pub(super) type RemoteMembers = Arc<BTreeMap<String, RemoteMember>>;

impl super::VoiceUi {
    /// Scope submissions to this LiveKit session. A new engine starts at zero.
    pub(crate) fn screen_submission(&self) -> Option<(&str, u64)> {
        self.engine.as_ref()?;
        Some((&self.snapshot.local_sid, self.snapshot.screen_command_revision))
    }
}

#[derive(Clone, Default)]
pub struct Snapshot {
    pub(super) stage: Arc<super::stage::RoomState>,
    pub identity: String,
    pub(super) pen: super::pen::View,
    pub cinema_lights_off: bool,
    pub watch_revision: u64,
    pub(super) watch_tick: Option<super::watch_together::Tick>,
    pub phase: Phase,
    pub reconnect_generation: u64,
    pub camera: bool,
    pub screen: bool,
    /// Counts completed screen picker submissions, including denial and a
    /// no-op source change. Automatic capture recovery doesn't submit a command.
    pub screen_command_revision: u64,
    pub muted: bool,
    /// The engine itself keeps the microphone closed (no speak permission, publication or capture failed); the UI must follow.
    pub forced_mute: bool,
    pub encrypted: bool,
    pub can_speak: bool,
    pub can_video: bool,
    pub can_stream: bool,
    /// Server-side voice restrictions from the local participant's LiveKit metadata.
    pub server_muted: bool,
    pub server_deaf: bool,
    pub board_blocked: bool,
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
    pub(super) remote_members: RemoteMembers,
    /// Only SID-bound voice app metadata from this room, never a gateway fallback.
    pub(super) remote_apps: Arc<BTreeMap<String, super::apps::App>>,
    pub quality: BTreeMap<String, Quality>,
    /// Enabled cameras and screen shares, including tracks not currently viewed.
    pub media: std::collections::BTreeSet<(String, bool)>,
    /// Who watches whose screen share: publisher identity -> viewer identities (the web's `StreamViewersProvider`).
    pub viewers: BTreeMap<String, Vec<String>>,
    /// `(height, fps)` of the screen share this client sends, as captured (the web's live stream quality badge).
    pub screen_live: Option<(u32, u32)>,
    /// Applied quality ceiling, independent of transient network downscaling.
    pub screen_limits: Option<VideoLimits>,
    pub stats: Option<Stats>,
    pub(super) sound_events: std::collections::VecDeque<super::board_wire::Event>,
    pub(super) sound_blocked: std::collections::BTreeSet<String>,
    pub(super) local_sid: String,
    pub(super) dm_room: String,
    pub(super) dm_social_hint: Option<super::dm_social::Hint>,
    pub error: Option<&'static str>,
    pub remote_disconnect: bool,
    pub disconnect: Disconnect,
    pub authentication_failed: bool,
}
pub enum Command {
    Pen(super::pen::Command),
    Social(Option<super::social::PacketSink>),
    SocialData(livekit::DataPacket),
    WatchTick { nonce: i64, playing: bool, pos: i64 },
    DmSocialHint { peer: String, sid: String, id: String },
    SocialMix(BTreeMap<String, f32>),
    Preview(bool),
    ShowOwnScreen(bool),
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
    /// The audio route for this publication. None follows the normal desktop sound preference.
    Video { source: Source, audio: Option<super::desktop_audio::Sound> },
    StopVideo { screen: bool },
    Permissions { speak: bool, video: bool, stream: bool },
    /// Requested capture quality; the server policy still caps it.
    Quality { screen: bool, limits: VideoLimits },
    /// The participants whose screen shares are received (the web's watched streams); cameras follow the open page.
    Watch(Vec<String>),
    /// The volume (0.0–2.0) of one participant's microphone (`stream` false) or stream sound (`stream` true).
    Volume { identity: String, stream: bool, volume: f32 },
    /// Broadcast a guild soundboard id on the LiveKit data channel.
    Sound(Vec<u8>),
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
    pub stage: bool,
    pub speak: bool,
    pub video: bool,
    pub stream: bool,
    pub encrypted: bool,
    pub preview: bool,
    pub show_own_screen: bool,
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
    // Shared with the UI so that a queued press cannot undo a newer release.
    ptt_held: bool,
}
impl ImmediateAudio {
    fn apply_ptt(&self, mic: &LocalAudioTrack, allowed: bool) {
        if self.ptt_held && allowed {
            mic.enable();
            mic.unmute();
        } else {
            // Publishing enables the RTC track even if the SDK still reports
            // it as muted. In that state mute() by itself is a no-op.
            mic.disable();
            mic.mute();
        }
    }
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
        if let Command::PushToTalk(held) = &command {
            let mut audio = self.immediate_audio.lock().unwrap_or_else(|p| p.into_inner());
            audio.ptt_held = *held;
            if !held {
                if let Some(mic) = &audio.mic {
                    mic.set_enabled(false);
                }
            }
        }
        if let Command::InputMode { push_to_talk } = &command {
            // Saving a new binding clears the UI's held state. If a key is
            // still down, apply_voice_prefs sends a fresh press after this.
            let mut audio = self.immediate_audio.lock().unwrap_or_else(|p| p.into_inner());
            audio.ptt_held = false;
            if *push_to_talk {
                if let Some(mic) = &audio.mic { mic.set_enabled(false); }
            }
        }
        if let Command::Audio { muted, deaf } = &command {
            let mut audio = self.immediate_audio.lock().unwrap_or_else(|p| p.into_inner());
            if *muted || *deaf {
                if let Some(mic) = &audio.mic {
                    mic.set_enabled(false);
                }
            }
            if *deaf {
                audio.ptt_held = false;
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
        audio.ptt_held = false;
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
    audio_route: super::desktop_audio::Sound,
    limits: VideoLimits,
    sid: livekit::id::TrackSid,
    preview: Option<super::preview::Preview>,
    media: Media,
}

enum Media {
    Local(Box<LocalMedia>),
    Worker(Box<share_process::Worker>),
}

struct LocalMedia {
    capture: Capture,
    track: LocalVideoTrack,
    audio: Option<ScreenAudio>,
}

impl LocalMedia {
    fn local_track(&self) -> &LocalVideoTrack {
        self.capture.local_track(&self.track)
    }

    async fn retire_audio(&mut self, room: &Room) -> bool {
        if self.audio.as_ref().is_some_and(|a| a.pump.is_finished()) {
            if let Some(audio) = self.audio.take() {
                let _ = room.local_participant().unpublish_track(&audio.sid).await;
            }
            return true;
        }
        false
    }

    fn fast_feedback(&self) -> bool {
        #[cfg(windows)]
        { self.capture.fast_screen_feedback() }
        #[cfg(unix)]
        { let (h,fps) = self.capture.live(); h >= 720 && fps >= 30 }
    }

    fn feedback(&mut self, reports: &[livekit::webrtc::stats::RtcStats]) {
        let link = desktop_budget::outgoing_link(reports);
        let fast = self.fast_feedback();
        if let Some(audio) = self.audio.as_mut() {
            if let Err(error) = audio.budget.update(link.map(|(kbps, _)| kbps), fast, reports) {
                crate::diagnostics::record(&format!("voice: desktop bitrate update failed: {error}"));
            }
        }
        #[cfg(windows)]
        if let Err(error) = self.capture.update_screen_budget(&self.track, reports, link) {
            crate::diagnostics::record(&format!("video: screen bitrate update failed: {error}"));
        }
    }

    #[cfg(windows)]
    fn annotate(&self, stats: &mut Stats) {
        if let Some(sample) = self.capture.gpu_sample() {
            // WebRTC measures only the pass-through call. Substitute
            // actual preparation + hardware encode time for this track.
            for video in stats.videos.iter_mut().filter(|v| !v.inbound && v.implementation.contains("pre-encoded passthrough")) {
                let vendor = match sample.vendor { 0x10de => "NVIDIA", 0x1002 => "AMD", 0x8086 => "Intel", _ => "GPU" };
                video.implementation = format!("{vendor} D3D11");
                video.processing_ms = Some(sample.average_ms);
                video.gpu = Some(sample);
                if video.limitation.is_none() {
                    video.limitation = sample.limitation.map(str::to_owned);
                }
            }
        }
    }
}

impl Media {
    fn local_track(&self) -> &LocalVideoTrack {
        match self {
            Self::Local(m) => m.local_track(),
            Self::Worker(w) => &w.preview,
        }
    }

    fn preview_mode(&self, viewing: bool, card: bool) {
        match self {
            Self::Local(m) => m.capture.preview_mode(viewing, card),
            Self::Worker(w) => w.preview_mode(viewing, card),
        }
    }

    fn set_limits(&self, limits: VideoLimits) -> Result<(), String> {
        match self {
            Self::Local(m) => m.capture.set_limits(&m.track, limits),
            Self::Worker(w) => w.set_limits(limits),
        }
    }

    fn audio(&self) -> bool {
        match self {
            Self::Local(m) => m.audio.is_some(),
            Self::Worker(w) => w.audio,
        }
    }

    fn finished(&mut self) -> bool {
        match self {
            Self::Local(m) => m.capture.finished(),
            Self::Worker(w) => w.ended(),
        }
    }

    fn retry_raw(&self) -> bool {
        match self {
            Self::Local(m) => m.capture.retry_raw(),
            Self::Worker(w) => w.retry_raw(),
        }
    }
}

impl Published {
    fn fast_feedback(&self) -> bool {
        match &self.media {
            Media::Local(m) => (cfg!(windows) || m.audio.is_some()) && m.fast_feedback(),
            Media::Worker(w) => (w.gpu && self.limits.height == 1080 && self.limits.fps >= 50)
                || (cfg!(unix) && self.limits.height >= 720 && self.limits.fps >= 30),
        }
    }
}

// A pre-encoded H264 frame has no readable I420 buffer. Ignore late events
// for replaced publications rather than attaching a reader to compressed data.
fn local_reader_track<'a>(active: Option<&'a Published>, track: &'a LocalVideoTrack, screen: bool) -> Option<&'a LocalVideoTrack> {
    if !screen { return Some(track); }
    let active = active.filter(|p| p.sid == track.sid())?;
    Some(active.media.local_track())
}

/// A published desktop-sound track and what feeds it; dropping it stops both.
struct ScreenAudio {
    sid: livekit::id::TrackSid,
    budget: desktop_budget::DesktopBudget,
    _capture: Box<dyn Send>,
    pump: tokio::task::JoinHandle<()>,
}

impl Drop for ScreenAudio {
    fn drop(&mut self) {
        self.pump.abort();
    }
}

/// Process loopback already excludes our own call. Keep music and game audio
/// out of the speech-specific processing path.
fn desktop_source() -> livekit::webrtc::audio_source::native::NativeAudioSource {
    use livekit::webrtc::audio_source::{native::NativeAudioSource, AudioSourceOptions};
    NativeAudioSource::new(
        AudioSourceOptions { echo_cancellation: false, noise_suppression: false, auto_gain_control: false },
        super::desktop_audio::SAMPLE_RATE,
        super::desktop_audio::CHANNELS,
        // Pace short WASAPI bursts on WebRTC's audio clock. Leave the
        // microphone source and playout path independent.
        if cfg!(windows) { 20 } else { 10 },
    )
}

fn desktop_options() -> TrackPublishOptions {
    TrackPublishOptions {
        source: TrackSource::ScreenshareAudio,
        audio_encoding: Some(livekit::options::audio::MUSIC_HIGH_QUALITY_STEREO.encoding),
        dtx: false,
        red: true,
        ..Default::default()
    }
}

async fn publish_desktop_audio(room: &Room, voice_pid: u32, route: super::desktop_audio::Sound) -> Option<ScreenAudio> {
    use livekit::webrtc::audio_frame::AudioFrame;
    use livekit::webrtc::audio_source::RtcAudioSource;
    let (chunks, received) = super::desktop_audio::channel();
    let capture = tokio::task::spawn_blocking(move || route.start(chunks, voice_pid)).await.ok()??;
    let source = desktop_source();
    let track = LocalAudioTrack::create_audio_track("screen-audio", RtcAudioSource::Native(source.clone()));
    let budget = desktop_budget::DesktopBudget::new(track.clone());
    let publication = room
        .local_participant()
        .publish_track(LocalTrack::Audio(track), desktop_options())
        .await
        .ok()?;
    let pump = tokio::spawn(async move {
        let mut feedback = super::desktop_audio::FeedbackGuard::default();
        while let Ok((captured, mut chunk)) = received.recv().await {
            if captured.elapsed() >= super::desktop_audio::MAX_AGE { continue; }
            feedback.process(&mut chunk);
            let frame = AudioFrame {
                data: std::borrow::Cow::Owned(chunk),
                sample_rate: super::desktop_audio::SAMPLE_RATE,
                num_channels: super::desktop_audio::CHANNELS,
                samples_per_channel: super::desktop_audio::CHUNK as u32,
            };
            if let Err(error) = source.capture_frame(&frame).await {
                crate::diagnostics::record(&format!("voice: desktop audio submission failed: {error:?}"));
                break;
            }
        }
    });
    Some(ScreenAudio {
        sid: publication.sid(),
        budget,
        _capture: capture,
        pump,
    })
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
        s.screen_limits = None;
        s.screen_live = None;
        s.videos.clear();
        if result.is_err() && s.error.is_none() {
            s.error = Some("voice.screenShare.watchFailed");
        }
    });
}
struct AudioGuard(PlatformAudio, LocalAudioTrack);
impl Drop for AudioGuard {
    fn drop(&mut self) {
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
use super::board_wire;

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

// LiveKit can report several volume changes for the same speakers. The
// conference UI displays membership, not the raw levels or their ordering.
fn publish_speakers(state: &watch::Sender<Snapshot>, next: std::collections::BTreeSet<String>) {
    state.send_if_modified(|snapshot| {
        if snapshot.speaking == next {
            return false;
        }
        snapshot.speaking = next;
        true
    });
}

#[test]
fn speaker_updates_wake_ui_only_on_membership_change() {
    let (sender, mut receiver) = watch::channel(Snapshot::default());
    let pair = || ["1".to_string(), "2".to_string()].into_iter().collect();
    publish_speakers(&sender, Default::default());
    assert!(!receiver.has_changed().unwrap());
    publish_speakers(&sender, pair());
    assert!(receiver.has_changed().unwrap());
    assert_eq!(receiver.borrow_and_update().speaking, pair());
    publish_speakers(&sender, pair());
    assert!(!receiver.has_changed().unwrap());
    publish_speakers(&sender, Default::default());
    assert!(receiver.has_changed().unwrap());
    assert!(receiver.borrow().speaking.is_empty());
}

fn participant_quality(room: &Room) -> BTreeMap<String, Quality> {
    let mut out = BTreeMap::new();
    let local = room.local_participant();
    out.insert(local.identity().to_string(), Quality::from_livekit(local.connection_quality()));
    for participant in room.remote_participants().values() {
        // A separate screen publisher belongs to an existing member. It must
        // not trigger a second join/leave or appear in the call roster.
        let identity = participant.identity();
        if screen_client::owner(identity.as_str()) != identity.as_str() { continue; }
        out.insert(
            identity.to_string(),
            Quality::from_livekit(participant.connection_quality()),
        );
    }
    out
}

fn lights_off(room: &Room) -> bool {
    serde_json::from_str::<serde_json::Value>(&room.metadata())
        .is_ok_and(|value| value["cinema_lights_off"] == true)
}

fn sync_stage(room: &Room, snapshot: &mut Snapshot) {
    use super::stage::{Member, RoomState};
    let local = room.local_participant();
    let member = Member::read(&local.metadata());
    if !member.stage && snapshot.stage.members.is_empty() { return; }
    let mut next = RoomState { stage: RoomState::live(&room.metadata()), ..Default::default() };
    next.members.insert(local.identity().to_string(), member);
    for remote in room.remote_participants().values() {
        let id = remote.identity().to_string();
        if !id.starts_with("screen:") {
            next.members.insert(id, Member::read(&remote.metadata()));
        }
    }
    if *snapshot.stage != next { snapshot.stage = Arc::new(next); }
}

// A grant and member metadata can arrive in either order. Both must agree.
fn publication_grants(room: &Room, config: &mut Config) {
    let local = room.local_participant();
    let member = super::stage::Member::read(&local.metadata());
    config.stage |= member.stage;
    if let Some(grant) = local.permission() {
        let allowed = |source| grant.can_publish && (grant.can_publish_sources.is_empty() || grant.can_publish_sources.contains(&source));
        config.speak = allowed(2);
        config.video = allowed(1);
        config.stream = allowed(3);
    }
    if config.stage && (!member.speaker() || local.permission().is_none()) {
        config.speak = false;
        config.video = false;
        config.stream = false;
        config.muted = true;
    }
}

fn sync_participants(room: &Room, state: &watch::Sender<Snapshot>) {
    let speaking = speakers(room);
    let quality = participant_quality(room);
    state.send_modify(|s| {
        s.speaking = speaking;
        s.quality = quality;
        s.media = participant_media(room);
        sync_remote_members(room, s);
    });
}

fn sync_remote_members(room: &Room, snapshot: &mut Snapshot) {
    if room.connection_state() != ConnectionState::Connected { return; }
    let mut mics = BTreeMap::new();
    let mut members = BTreeMap::new();
    let mut apps = BTreeMap::new();
    snapshot.sound_blocked.clear();
    sync_stage(room, snapshot);
    snapshot.local_sid = room.local_participant().sid().to_string();
    snapshot.dm_room = room.name().to_string();
    for participant in room.remote_participants().values() {
        let id = participant.identity().to_string();
        if id.starts_with("screen:") {
            continue;
        }
        let open = participant.track_publications().values().any(|publication| publication.source() == TrackSource::Microphone && !publication.is_muted());
        let metadata = participant.metadata();
        if !board_wire::permitted(&metadata) || participant.permission().is_some_and(|p| !p.can_publish_data) {
            snapshot.sound_blocked.insert(id.clone());
        }
        if let Some(app) = super::apps::remote_app(participant.sid().as_str(), &metadata) {
            apps.insert(id.clone(), app);
        }
        members.insert(id.clone(), RemoteMember {
            name: participant.name(),
            sid: participant.sid().to_string(),
            joined_at_ms: participant.joined_at(),
        });
        mics.insert(id, open);
    }
    // A restart can begin while we are reading the room.
    if room.connection_state() != ConnectionState::Connected { return; }
    snapshot.mics = mics;
    if *snapshot.remote_apps != apps {
        snapshot.remote_apps = Arc::new(apps);
    }
    // Video, speaking and mute snapshots share the same roster allocation.
    if *snapshot.remote_members != members {
        snapshot.remote_members = Arc::new(members);
    }
}

fn participant_media(room: &Room) -> std::collections::BTreeSet<(String, bool)> {
    let mut media = std::collections::BTreeSet::new();
    for participant in room.remote_participants().values() {
        for publication in participant.track_publications().values() {
            if !publication.is_muted() && matches!(publication.source(), TrackSource::Camera | TrackSource::Screenshare) {
                media.insert((screen_client::owner(participant.identity().as_str()).to_owned(), publication.source() == TrackSource::Screenshare));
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
fn sync_restrictions(room: &Room, s: &mut Snapshot) {
    let (server_muted, video_blocked, stream_blocked) = parse_restrictions(&room.local_participant().metadata());
    let local = room.local_participant();
    let metadata = local.metadata();
    s.server_deaf = serde_json::from_str::<serde_json::Value>(&metadata).is_ok_and(|v| v["server_deaf"] == true);
    s.board_blocked = !board_wire::permitted(&metadata) || local.permission().is_some_and(|p| !p.can_publish_data);
    s.server_muted = server_muted;
    s.server_video_blocked = video_blocked;
    s.server_stream_blocked = stream_blocked;
}

/// (server_muted, video_blocked, stream_blocked) from the local participant metadata.
fn parse_restrictions(metadata: &str) -> (bool, bool, bool) {
    let value: serde_json::Value = serde_json::from_str(metadata).unwrap_or_default();
    (value["server_muted"] == true, value["can_video"] == false, value["can_stream"] == false)
}

/// Whether a publication of `identity` is received: microphones always, cameras while the room page is open, and a
/// participant's screen share (picture and sound) only while that participant is watched.
fn wanted(publication: &RemoteTrackPublication, identity: &str, viewing: bool, social: bool, watched: &std::collections::BTreeSet<String>) -> bool {
    let identity = screen_client::owner(identity);
    match publication.source() {
        TrackSource::Screenshare => viewing && watched.contains(identity),
        TrackSource::ScreenshareAudio => watched.contains(identity),
        _ if publication.kind() == TrackKind::Audio => true,
        _ => viewing && !social,
    }
}

/// Video subscriptions are opened only while the room panel is open; screen shares only for watched participants.
fn apply_subscriptions(room: &Room, viewing: bool, social: bool, watched: &std::collections::BTreeSet<String>) {
    for participant in room.remote_participants().values() {
        for publication in participant.track_publications().values() {
            configure_subscription(publication, wanted(publication, participant.identity().as_str(), viewing, social, watched));
        }
    }
}

fn configure_subscription(publication: &RemoteTrackPublication, enabled: bool) {
    if enabled && publication.kind() == TrackKind::Video && publication.simulcasted() {
        publication.set_video_quality(livekit::track::VideoQuality::High);
    }
    publication.set_subscribed(enabled);
}

// Use the throughput interval. The encoder's instantaneous FPS can be 60
// immediately after a stall even if only 40 frames/s went over the wire.
fn sender_fps(previous: Option<u64>, frames: u64, seconds: Option<f64>, fallback: u32) -> u32 {
    previous.zip(seconds)
        .and_then(|(last, dt)| frames.checked_sub(last).map(|n| (n as f64 / dt).round() as u32))
        .unwrap_or(fallback)
}

/// Previous byte/packet counters, so a stats sample becomes a rate.
#[derive(Default)]
struct StatsCursor {
    at: Option<std::time::Instant>,
    seq: u64,
    inbound: u64,
    outbound: u64,
    mic_track_id: Option<String>,
    has_desktop: bool,
    received: u64,
    lost: u64,
    /// Previous bytes, received packets (outbound: sent frames), lost packets.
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
        let mic_source = self.mic_track_id.as_deref().and_then(|id| raw.publisher_stats.iter().find_map(|stat| {
            match stat {
                RtcStats::MediaSource(s) if s.source.track_identifier == id => Some(s.rtc.id.as_str()),
                _ => None,
            }
        }));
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
                                #[cfg(windows)]
                                gpu: None,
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
                        let frames = u64::from(rtp.outbound.frames_sent);
                        next_streams.insert(id, (rtp.sent.bytes_sent, frames, 0));
                        if rtp.stream.kind == "audio" {
                            // Never label a second audio track as mic. With two sources
                            // and no source map, report unknown instead of guessing.
                            let source = &rtp.outbound.media_source_id;
                            let rate = if !self.has_desktop {
                                Some(&mut stats.mic_kbps)
                            } else if self.mic_track_id.is_none() {
                                Some(&mut stats.desktop_kbps)
                            } else if let Some(id) = mic_source.filter(|_| !source.is_empty()) {
                                Some(if id == source { &mut stats.mic_kbps } else { &mut stats.desktop_kbps })
                            } else { None };
                            if let Some(rate) = rate.filter(|_| before.is_some() && seconds.is_some()) {
                                *rate.get_or_insert(0.) += kbps;
                            }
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
                                fps: sender_fps(before.map(|prev| prev.1), frames, seconds, rtp.outbound.frames_per_second.round() as u32),
                                kbps,
                                codec: codec_of(list, &rtp.stream.codec_id),
                                implementation: rtp.outbound.encoder_implementation.clone(),
                                processing_ms: frame_processing_ms(self.processing.insert(rtp.rtc.id.clone(), (rtp.outbound.frames_encoded, rtp.outbound.total_encode_time)), rtp.outbound.frames_encoded, rtp.outbound.total_encode_time),
                                loss_pct: remote.map(|r| r.remote_inbound.fraction_lost as f32 * 100.0).unwrap_or(0.0),
                                jitter_ms: remote.map(|r| r.received.jitter as f32 * 1000.0).unwrap_or(0.0),
                                frames_dropped: 0,
                                #[cfg(windows)]
                                gpu: None,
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
    #[cfg(windows)]
    if super::quality_prefs::low_latency_video() {
        // WebRTC applies this to all incoming video for the process lifetime.
        // The menu lets viewers with variable network delay opt out.
        if livekit::webrtc::enable_zero_playout_delay().is_err() {
            crate::diagnostics::record("video: receiver runtime already active, keeping current playout delay");
        }
    }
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
    let mut social = None;
    let mut spatial = BTreeMap::new();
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
                Some(Command::InputMode { push_to_talk }) => config.push_to_talk = push_to_talk,
                Some(Command::Social(sink)) => social = sink,
                Some(Command::View(visible)) => viewing = visible,
                Some(Command::ShowOwnScreen(show)) => config.show_own_screen = show,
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
    publication_grants(&room, config);
    // The UI diffs every connected snapshot. A placeholder with no members
    // would turn the local identity and every existing peer into new arrivals.
    // Publish the baseline together, independent of microphone availability.
    state.send_modify(|s| {
        s.can_speak = config.speak;
        s.can_video = config.video;
        s.can_stream = config.stream;
        s.identity = room.local_participant().identity().to_string();
        s.cinema_lights_off = lights_off(&room);
        sync_restrictions(&room, s);
        sync_remote_members(&room, s);
        s.quality = participant_quality(&room);
        s.media = participant_media(&room);
        s.speaking = speakers(&room);
        s.phase = Phase::Connected;
    });
    let mut output_recovery = output_recovery::Recovery::new();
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
    // A moderator can change the local metadata while publication is in flight.
    state.send_if_modified(|s| {
        let previous = (s.server_muted, s.server_video_blocked, s.server_stream_blocked);
        sync_restrictions(&room, s);
        previous != (s.server_muted, s.server_video_blocked, s.server_stream_blocked)
    });
    apply_audio(audio.as_ref(), mic.as_ref(), mic_published, config, state, immediate_audio).await;
    apply_capture_processing(config);
    let mut watched: std::collections::BTreeSet<String> = std::collections::BTreeSet::new();
    // per-participant volumes: what the user saved, and the received audio tracks they apply to (identity, stream) -> (track id, sid)
    let mut volumes = super::volume_prefs::all();
    let mut audio_tracks: BTreeMap<(String, bool), (String, String)> = BTreeMap::new();
    #[cfg(windows)]
    let mut microphones = playout::Microphones::default();
    #[cfg(windows)]
    let mut screens = screen_repair::Screens::default();
    let mut sound_nonce = 0u64;
    let mut stats_cursor = StatsCursor::default();
    let mut camera: Option<Published> = None;
    let mut screen: Option<Published> = None;
    let mut cam_preview: Option<CameraPreview> = None;
    // who watches which stream: what the other participants announced, and what this client watches itself
    let mut viewers_remote: BTreeMap<String, Vec<String>> = BTreeMap::new();
    let mut viewers_local: Vec<String> = Vec::new();
    let mut readers = Readers(BTreeMap::new());
    let mut capture_health = tokio::time::interval(Duration::from_secs(1));
    capture_health.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
    // Keep the UI at two seconds while forwarding voice pressure to a busy publisher.
    let mut next_report = tokio::time::Instant::now();
    let mut next_feedback = next_report;
    let (pen_tx, mut pen_rx) = mpsc::channel(8);
    let mut drawing = drawing::Drawing::new(room.clone(), config, state, pen_tx);
    let mut pen_timer = tokio::time::interval(Duration::from_millis(80));
    pen_timer.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
    drawing.sync(viewing, &watched);
    loop {
        let live = room.connection_state() == ConnectionState::Connected;
        drawing.publication(if live { screen.as_ref() } else { None });
        let next_sample = if (cfg!(windows) && !viewers_local.is_empty()) || screen.as_ref().is_some_and(|p| p.fast_feedback()) {
            next_report.min(next_feedback)
        } else {
            next_report
        };
        tokio::select! {
            Some(result) = pen_rx.recv() => drawing.complete(result),
            _ = pen_timer.tick(), if drawing.running() => drawing.tick(),
            _ = output_recovery.ready(), if cfg!(windows) && !config.deaf
                && audio.is_some() && !audio_tracks.is_empty() => {
                #[cfg(windows)]
                if let Some(audio) = &audio {
                    let result = output_recovery::reopen(audio, &config.output_device);
                    output_recovery.complete(result.is_ok());
                    match result {
                        Ok(()) => crate::diagnostics::record("voice: audio output restarted"),
                        Err(error) => crate::diagnostics::record(&format!("voice: retrying audio output: {error}")),
                    }
                }
            }
            _ = tokio::time::sleep_until(next_sample) => {
                let now = tokio::time::Instant::now();
                let report = now >= next_report;
                if report { next_report = now + Duration::from_secs(2); }
                #[cfg(windows)]
                if report {
                    let listening = !config.deaf && !audio_tracks.is_empty() && state.borrow().phase == Phase::Connected;
                    output_recovery.observe_playout(listening && audio.as_ref().is_some_and(|a| !a.is_playout_initialized()));
                }
                next_feedback = now + Duration::from_millis(500);
                if let Ok(raw) = room.get_stats().await {
                    #[cfg(windows)]
                    microphones.observe(&raw.subscriber_stats, &raw.publisher_stats);
                    #[cfg(windows)]
                    if viewing {
                        screens.observe(&room, &raw.subscriber_stats, &raw.publisher_stats).await;
                    }
                    if let Some(published) = screen.as_mut().filter(|p| report || p.fast_feedback()) {
                        match &mut published.media {
                            Media::Local(m) => m.feedback(&raw.publisher_stats),
                            Media::Worker(w) => w.feedback(&raw.publisher_stats),
                        }
                    }
                    if !report { continue; }
                    #[allow(unused_mut)]
                    let mut stats = {
                        stats_cursor.mic_track_id = mic.as_ref().filter(|_| mic_published).map(|m| m.rtc_track().id());
                        stats_cursor.has_desktop = screen.as_ref().is_some_and(|p| matches!(&p.media, Media::Local(m) if m.audio.is_some()));
                        let mut stats = stats_cursor.read(&raw);
                        stats.mic_limit_kbps = config.audio_bitrate.or_else(|| metadata_microphone_bitrate(&room)).map(|bps| bps/1000);
                        stats
                    };
                    let screen_live = screen.as_ref().map(|p| match &p.media {
                        Media::Local(m) => {
                            #[cfg(windows)]
                            m.annotate(&mut stats);
                            m.capture.live()
                        }
                        Media::Worker(w) => w.merge(&mut stats),
                    });
                    state.send_modify(|s| { s.stats = Some(stats); s.screen_live = screen_live; });
                }
            }
            _ = super::exchange::Exchange::wait(exchange.as_ref()) => {
                if let Some(exchange) = &mut exchange { exchange.maintain(&room).await; }
            }
            _ = capture_health.tick(), if camera.is_some() || screen.is_some() => {
                if camera.as_mut().is_some_and(|p| p.media.finished()) {
                    stop_video(&room, &mut camera, false, config, state).await;
                    state.send_modify(|s| s.error = Some(capture::StartError::Capture.message(false)));
                }
                if screen.as_mut().is_some_and(|p| p.media.finished()) {
                    let retry = screen.as_ref().filter(|p| p.media.retry_raw() && config.stream)
                        .map(|p| (p.selection.clone(), if p.media.audio() { p.audio_route.clone() } else { false.into() }));
                    stop_video(&room, &mut screen, true, config, state).await;
                    if let Some((source, audio)) = retry {
                        start_video(&room, &mut screen, source, Some(audio), config, state, viewing, false).await;
                    } else {
                        state.send_modify(|s| s.error = Some(capture::StartError::Capture.message(true)));
                    }
                } else if let Some(published) = screen.as_mut() {
                    match &mut published.media {
                        Media::Local(m) => {
                            if m.retire_audio(&room).await {
                                state.send_modify(|s| s.error = Some("voice.desktopAudioFailed"));
                            }
                        }
                        Media::Worker(w) => w.check(state),
                    }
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
                    Command::Pen(action) => drawing.command(action, viewing, &watched).await,
                    Command::ShowOwnScreen(show) => {
                        config.show_own_screen = show;
                        if let Some(active) = &screen { active.media.preview_mode(viewing && show, config.preview); }
                    }
                    Command::Preview(enabled) => {
                        config.preview = enabled;
                        if let Some(published) = screen.as_mut() {
                            published.media.preview_mode(viewing && config.show_own_screen, enabled);
                            let local = published.media.local_track();
                            published.preview = if enabled { Some(super::preview::Preview::start(local.rtc_track(), config.session.clone(), config.guild.clone(), config.channel.clone(), published.sid.to_string())) } else { None };
                        }
                    }
                    Command::View(visible) => {
                        viewing = visible;
                        drawing.sync(viewing, &watched);
                        if let Some(active) = &mut screen {
                            active.media.preview_mode(visible && config.show_own_screen, config.preview);
                            if let Media::Worker(w) = &mut active.media {
                                w.view(visible, room.local_participant().identity().to_string(), state);
                            }
                        }
                        apply_subscriptions(&room, viewing, social.is_some(), &watched);
                        if visible {
                            for publication in room.local_participant().track_publications().values() {
                                if let Some(LocalTrack::Video(track)) = publication.track() {
                                    let key = track.sid().to_string();
                                    if let Some(old) = readers.0.remove(&key) { old.abort(); }
                                    let is_screen = publication.source() == TrackSource::Screenshare;
                                    if let Some(local) = local_reader_track(screen.as_ref(), &track, is_screen) {
                                        let identity = room.local_participant().identity().to_string();
                                        readers.0.insert(key.clone(), video_reader(local.rtc_track(), key, identity, is_screen, state.clone()));
                                    }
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
                        if config.speak && !mic_published {
                            mic_published = publish_microphone(&room, mic.as_ref(), mic_bitrate).await;
                            if !mic_published {
                                config.muted = true;
                                state.send_modify(|s| s.error = Some("voice.micTestFailed"));
                            }
                        }
                        apply_audio(audio.as_ref(), mic.as_ref(), mic_published, config, state, immediate_audio).await;
                        for participant in room.remote_participants().values() {
                            for publication in participant.track_publications().values() {
                                if let Some(RemoteTrack::Audio(track)) = publication.track() {
                                    if deaf { track.disable(); } else { track.enable(); }
                                }
                            }
                        }
                    }
                    Command::PushToTalk(active) => {
                        if !config.push_to_talk { continue; }
                        let allowed = config.speak && !config.deaf && !state.borrow().server_muted;
                        if active && allowed && (!mic_published || state.borrow().forced_mute) {
                            // Retry a failed device/publication only on an explicit press.
                            if !mic_published {
                                mic_published = publish_microphone(&room, mic.as_ref(), mic_bitrate).await;
                            }
                            if mic_published {
                                apply_audio(audio.as_ref(), mic.as_ref(), mic_published, config, state, immediate_audio).await;
                            }
                        } else if let Some(mic) = &mic {
                            // Only gate the local track. AdmProxy keeps capture ready.
                            immediate_audio.lock().unwrap_or_else(|p| p.into_inner())
                                .apply_ptt(mic, active && allowed && mic_published);
                        }
                    }
                    Command::InputMode { push_to_talk } => {
                        config.push_to_talk = push_to_talk;
                        apply_capture_processing(config);
                        apply_audio(audio.as_ref(), mic.as_ref(), mic_published, config, state, immediate_audio).await;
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
                        apply_audio(audio.as_ref(), mic.as_ref(), mic_published, config, state, immediate_audio).await;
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
                                match active.media.set_limits(limits) {
                                    Ok(()) => {
                                        active.limits = limits;
                                        if is_screen { state.send_modify(|s| s.screen_limits = Some(limits)); }
                                    }
                                    Err(error) => {
                                        eprintln!("voice: live quality change failed: {error}");
                                        state.send_modify(|s| s.error = Some(capture::StartError::Publish.message(is_screen)));
                                    }
                                }
                            }
                        }
                    }
                    Command::Social(sink) => {
                        // Destroying the native view does not run React's unmount
                        // effects. Free the avatar's seat while staying in voice.
                        if social.is_some() && sink.is_none() && !room.remote_participants().is_empty() {
                            let _ = room.local_participant().publish_data(livekit::DataPacket {
                                payload: br#"{"v":1,"type":"leave"}"#.to_vec(),
                                topic: Some("jubbio.social-room.v1".to_owned()),
                                reliable: true,
                                ..Default::default()
                            }).await;
                        }
                        social = sink;
                        if social.is_none() {
                            for (key, (id, _)) in &audio_tracks {
                                if !key.1 && spatial.contains_key(&key.0) {
                                    set_track_volume(id, volumes.get(key).copied().unwrap_or(1.0));
                                }
                            }
                            spatial.clear();
                        }
                        apply_subscriptions(&room, viewing, social.is_some(), &watched);
                    }
                    Command::DmSocialHint { peer, sid, id } => {
                        // A single addressed notification, never an authorization.
                        if config.guild.starts_with("dm-call-")
                            && room.connection_state() == ConnectionState::Connected
                            && room.remote_participants().values().any(|p| p.identity().as_str() == peer && p.sid().to_string() == sid)
                        {
                            let _ = room.local_participant().publish_data(livekit::DataPacket {
                                topic: Some(super::dm_social::TOPIC.to_owned()),
                                destination_identities: vec![peer.into()],
                                payload: id.into_bytes(),
                                reliable: true,
                                ..Default::default()
                            }).await;
                        }
                    }
                    Command::WatchTick { nonce, playing, pos } => {
                        if super::watch_together::enabled_in(&config.guild, social.is_some())
                            && room.connection_state() == ConnectionState::Connected
                            && !room.remote_participants().is_empty() && (0..172_800).contains(&pos)
                        {
                            let _ = room.local_participant().publish_data(livekit::DataPacket {
                                topic: Some(super::watch_together::TOPIC.into()),
                                payload: serde_json::json!({
                                    "v": 1, "t": "tick", "nonce": nonce, "playing": playing, "pos": pos
                                }).to_string().into_bytes(),
                                reliable: false,
                                ..Default::default()
                            }).await;
                        }
                    }
                    Command::SocialData(packet) => {
                        if social.is_some() {
                            let _ = room.local_participant().publish_data(packet).await;
                        }
                    }
                    Command::SocialMix(gains) => {
                        if social.is_some() {
                            for (key, (id, _)) in &audio_tracks {
                                if key.1 || spatial.get(&key.0) == gains.get(&key.0) { continue; }
                                let volume = volumes.get(key).copied().unwrap_or(1.0);
                                set_track_volume(id, volume * gains.get(&key.0).copied().unwrap_or(1.0));
                            }
                            spatial = gains;
                        }
                    }
                    Command::Volume { identity, stream, volume } => {
                        if let Some((id, _)) = audio_tracks.get(&(identity.clone(), stream)) {
                            let gain = if stream { 1.0 } else { spatial.get(&identity).copied().unwrap_or(1.0) };
                            set_track_volume(id, volume * gain);
                        }
                        volumes.insert((identity, stream), volume);
                    }
                    Command::Watch(identities) => {
                        // Our own share is delivered by local memory. Never
                        // subscribe to its SFU copy (including desktop audio).
                        let me = room.local_participant().identity();
                        watched = identities.into_iter().filter(|id| id != me.as_str()).collect();
                        drawing.sync(viewing, &watched);
                        apply_subscriptions(&room, viewing, social.is_some(), &watched);
                    }
                    Command::Sound(payload) => {
                        if config.deaf || !config.speak || state.borrow().board_blocked { continue; }
                        let _ = room.local_participant().publish_data(livekit::DataPacket {
                            payload,
                            topic: Some(board_wire::TOPIC.to_owned()),
                            reliable: true,
                            ..Default::default()
                        }).await;
                    }
                    Command::Permissions { speak, video, stream } => {
                        if config.stage { continue; }
                        config.speak = speak; config.video = video; config.stream = stream;
                        state.send_modify(|s| { s.can_speak = speak; s.can_video = video; s.can_stream = stream; });
                        if speak && !mic_published { mic_published = publish_microphone(&room, mic.as_ref(), mic_bitrate).await; }
                        apply_audio(audio.as_ref(), mic.as_ref(), mic_published, config, state, immediate_audio).await;
                        if !video { stop_video(&room, &mut camera, false, config, state).await; }
                        if !stream { stop_video(&room, &mut screen, true, config, state).await; }
                    }
                    Command::PreviewCamera { source, picker } => {
                        if source.is_none() && cam_preview.as_ref().is_some_and(|preview| preview.picker != picker) {
                            continue;
                        }
                        stop_camera_preview(&mut cam_preview, state).await;
                        if let Some(source) = source {
                            let track = camera.as_ref().filter(|p| p.selection == source).map(|p| p.media.local_track().rtc_track());
                            cam_preview = Some(CameraPreview::start(source, picker, track, state.clone()));
                        }
                    }
                    Command::StopVideo { screen: is_screen } => {
                        stop_video(&room, if is_screen { &mut screen } else { &mut camera }, is_screen, config, state).await;
                    }
                    Command::Video { source, audio: share_audio } => {
                        let is_screen = source.screen();
                        if if is_screen { !config.stream } else { !config.video } {
                            state.send_modify(|s| {
                                s.error = Some(if is_screen {
                                    s.screen_command_revision = s.screen_command_revision.wrapping_add(1);
                                    "voicePermission.streamTitle"
                                } else {
                                    "voicePermission.videoTitle"
                                });
                            });
                            continue;
                        }
                        if !is_screen {
                            stop_camera_preview(&mut cam_preview, state).await;
                        }
                        let slot = if is_screen { &mut screen } else { &mut camera };
                        start_video(&room, slot, source, share_audio, config, state, viewing, true).await;
                        if is_screen {
                            state.send_modify(|s| s.screen_command_revision = s.screen_command_revision.wrapping_add(1));
                        }
                    }
                }
            }
            event = events.recv() => {
                let Some(event) = event else { break };
                // the watched streams change with these; a reconnect or the first connect announces them again
                let viewers_changed = matches!(event, RoomEvent::TrackSubscribed { .. } | RoomEvent::TrackUnsubscribed { .. } | RoomEvent::TrackUnpublished { .. } | RoomEvent::ParticipantDisconnected(..));
                if config.stage && matches!(&event, RoomEvent::ParticipantMetadataChanged { participant: Participant::Local(_), .. }
                    | RoomEvent::ParticipantPermissionChanged { participant: Participant::Local(_), .. } | RoomEvent::Reconnected) {
                    publication_grants(&room, config);
                    state.send_modify(|s| {
                        sync_restrictions(&room, s);
                        sync_stage(&room, s);
                        s.can_speak = config.speak;
                        s.can_video = config.video;
                        s.can_stream = config.stream;
                    });
                    if !config.speak && mic_published {
                        if let Some(track) = &mic {
                            track.mute();
                            let _ = room.local_participant().unpublish_track(&track.sid()).await;
                        }
                        mic_published = false;
                    } else if config.speak && !mic_published {
                        mic_published = publish_microphone(&room, mic.as_ref(), mic_bitrate).await;
                    }
                    apply_audio(audio.as_ref(), mic.as_ref(), mic_published, config, state, immediate_audio).await;
                    if !config.video { stop_video(&room, &mut camera, false, config, state).await; }
                    if !config.stream { stop_video(&room, &mut screen, true, config, state).await; }
                }
                let viewers_announce = matches!(event, RoomEvent::Reconnected | RoomEvent::Connected { .. });
                if let RoomEvent::ParticipantDisconnected(participant) = &event {
                    viewers_remote.remove(participant.identity().as_str());
                    drawing.left(participant.sid().as_str());
                }
                if viewers_changed || viewers_announce || matches!(&event,
                    RoomEvent::RoomMetadataChanged { .. } | RoomEvent::ParticipantAttributesChanged { .. }
                    | RoomEvent::ParticipantMetadataChanged { .. } | RoomEvent::ParticipantPermissionChanged { .. }
                    | RoomEvent::TrackMuted { .. } | RoomEvent::TrackUnmuted { .. } | RoomEvent::Reconnecting) {
                    drawing.sync(viewing, &watched);
                }
                match event {
                    RoomEvent::DataReceived { payload, topic: Some(topic), participant: Some(peer), sender_identity, sender_sid, .. }
                        if topic == super::pen::TOPIC => {
                        if sender_identity.is_none_or(|id| id == peer.identity())
                            && sender_sid.is_none_or(|sid| sid == peer.sid()) {
                            drawing.receive(&peer, &payload);
                        }
                    }
                    RoomEvent::DataReceived { payload, topic: Some(topic), participant: Some(peer), sender_identity, sender_sid, .. }
                        if topic == super::dm_social::TOPIC && config.guild.starts_with("dm-call-") && payload.len() == 36 =>
                    {
                        if sender_identity.is_none_or(|id| id == peer.identity()) && sender_sid.is_none_or(|sid| sid == peer.sid()) {
                            state.send_if_modified(|s| super::dm_social::receive_hint(
                                s, peer.identity().as_str(), peer.sid().to_string(), &payload,
                            ));
                        }
                    }
                    RoomEvent::RoomMetadataChanged { .. } => state.send_modify(|s| {
                        s.cinema_lights_off = lights_off(&room);
                        if config.stage { sync_stage(&room, s); }
                    }),
                    RoomEvent::DataReceived { payload, topic: Some(topic), participant: Some(peer), .. }
                        if super::social::valid_packet(&topic, payload.len()) =>
                    {
                        if let Some(sink) = &social {
                            sink.receive(peer.identity().as_str(), &topic, &payload);
                        }
                    }
                    RoomEvent::DataReceived { payload, topic, participant: Some(participant), .. }
                        if super::watch_together::enabled_in(&config.guild, social.is_some()) && topic.as_deref() == Some(super::watch_together::TOPIC) && payload.len() <= 1024 =>
                    {
                        if let Ok(message) = serde_json::from_slice::<serde_json::Value>(&payload) {
                            if let (Some(playing), Some(pos)) = (message["playing"].as_bool(), message["pos"].as_f64()) {
                                if message["v"] == 1 && message["t"] == "tick" && (0.0..172_800.0).contains(&pos) {
                                    state.send_modify(|snapshot| {
                                        let seq = snapshot.watch_tick.as_ref().map_or(1, |tick| tick.seq.wrapping_add(1));
                                        snapshot.watch_tick = Some(super::watch_together::Tick {
                                            nonce: message["nonce"].as_i64(),
                                            seq, sender: participant.identity().to_string(), playing, pos: pos as i64,
                                        });
                                    });
                                }
                            }
                        }
                    }
                    RoomEvent::DataReceived { payload, topic, participant: None, .. }
                        if super::watch_together::enabled_in(&config.guild, social.is_some()) && topic.as_deref() == Some(super::watch_together::TOPIC) && payload.len() <= 1024 =>
                    {
                        if serde_json::from_slice::<serde_json::Value>(&payload).is_ok_and(|message| {
                            message["v"] == 1 && matches!(message["t"].as_str(), Some("load" | "state" | "stop"))
                        }) {
                            state.send_modify(|snapshot| snapshot.watch_revision = snapshot.watch_revision.wrapping_add(1));
                        }
                    }
                    #[cfg(windows)]
                    RoomEvent::DataReceived { payload, topic, participant: Some(participant), .. } if topic.as_deref() == Some(screen_repair::TOPIC) => {
                        if let Some(published) = screen.as_ref() {
                            let viewer = viewers_remote.get(participant.identity().as_str())
                                .is_some_and(|ids| ids.contains(&room.local_participant().identity().to_string()));
                            if viewer && payload.as_slice() == published.sid.as_str().as_bytes() {
                                match &published.media {
                                    Media::Local(m) => m.capture.repair_stalled_screen(),
                                    Media::Worker(w) => w.repair(),
                                }
                            }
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
                    RoomEvent::DataReceived { payload, topic: Some(topic), participant, sender_identity, sender_sid, .. }
                        if topic == board_wire::TOPIC || topic == board_wire::ENTRANCE => {
                        if config.deaf || participant.as_ref().is_some_and(|p| !board_wire::permitted(&p.metadata())) { continue; }
                        let sender = participant.as_ref().map(|p| p.identity().to_string())
                            .or_else(|| sender_identity.map(|id| id.to_string()).filter(|id| !id.is_empty()));
                        if sender.is_none() && sender_sid.is_some_and(|sid| !sid.to_string().is_empty()) { continue; }
                        if let Some(event) = board_wire::parse(&topic, &payload, &config.guild, sender, sound_nonce+1) {
                            sound_nonce += 1;
                            state.send_modify(|s| {
                                if s.sound_events.len() >= 32 { s.sound_events.pop_front(); }
                                s.sound_events.push_back(event);
                            });
                        }
                    }
                    RoomEvent::ParticipantConnected(participant) => {
                        if let Some(exchange) = &exchange { exchange.hello(&room, Some(participant.identity().to_string())).await; }
                        sync_participants(&room, state);
                    }
                    RoomEvent::ParticipantDisconnected(participant) => {
                        sync_participants(&room, state);
                        if let Some(exchange) = &mut exchange { exchange.left(&room, &participant).await; }
                    }
                    RoomEvent::ActiveSpeakersChanged { .. } => publish_speakers(state, speakers(&room)),
                    RoomEvent::ConnectionQualityChanged { .. } => {
                        let next = participant_quality(&room);
                        state.send_if_modified(|s| {
                            if s.quality == next { return false; }
                            s.quality = next;
                            true
                        });
                    }
                    RoomEvent::ParticipantNameChanged { .. }
                    | RoomEvent::TrackMuted { .. } | RoomEvent::TrackUnmuted { .. } => {
                        sync_participants(&room, state);
                    }
                    RoomEvent::ParticipantMetadataChanged { participant: Participant::Local(_), .. } => {
                        state.send_modify(|s| sync_restrictions(&room, s));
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
                            for publication in publications { configure_subscription(&publication, wanted(&publication, participant.identity().as_str(), viewing, social.is_some(), &watched)); }
                        }
                        sync_participants(&room, state);
                    }
                    RoomEvent::TrackPublished { publication, participant } => {
                        configure_subscription(&publication, wanted(&publication, participant.identity().as_str(), viewing, social.is_some(), &watched));
                        sync_participants(&room, state);
                    }
                    RoomEvent::LocalTrackPublished { track: LocalTrack::Video(track), publication, .. } if viewing => {
                        let key = track.sid().to_string();
                        if let Some(old) = readers.0.remove(&key) { old.abort(); }
                        let is_screen = publication.source() == TrackSource::Screenshare;
                        if let Some(local) = local_reader_track(screen.as_ref(), &track, is_screen) {
                            let identity = room.local_participant().identity().to_string();
                            readers.0.insert(key.clone(), video_reader(local.rtc_track(), key, identity, is_screen, state.clone()));
                        }
                        sync_participants(&room, state);
                    }
                    RoomEvent::LocalTrackUnpublished { publication, .. } => {
                        let key = publication.sid().to_string();
                        if let Some(reader) = readers.0.remove(&key) { reader.abort(); }
                        state.send_modify(|s| { s.videos.remove(&key); });
                        sync_participants(&room, state);
                    }
                    RoomEvent::LocalTrackPublished { .. } | RoomEvent::TrackUnpublished { .. } => sync_participants(&room, state),
                    RoomEvent::ParticipantPermissionChanged { participant: Participant::Remote(_), .. }
                    | RoomEvent::ParticipantMetadataChanged { participant: Participant::Remote(_), .. } => sync_participants(&room, state),
                    RoomEvent::ParticipantPermissionChanged { participant: Participant::Local(_), .. } if !config.stage => {
                        state.send_modify(|s| sync_restrictions(&room, s));
                        if let Some(permission) = room.local_participant().permission() {
                            config.speak = permission.can_publish && (permission.can_publish_sources.is_empty() || permission.can_publish_sources.contains(&2));
                            config.video = permission.can_publish && (permission.can_publish_sources.is_empty() || permission.can_publish_sources.contains(&1));
                            config.stream = permission.can_publish && (permission.can_publish_sources.is_empty() || permission.can_publish_sources.contains(&3));
                            state.send_modify(|s| { s.can_speak = config.speak; s.can_video = config.video; s.can_stream = config.stream; });
                            if config.speak && !mic_published { mic_published = publish_microphone(&room, mic.as_ref(), mic_bitrate).await; }
                            apply_audio(audio.as_ref(), mic.as_ref(), mic_published, config, state, immediate_audio).await;
                            if !config.video { stop_video(&room, &mut camera, false, config, state).await; }
                            if !config.stream { stop_video(&room, &mut screen, true, config, state).await; }
                        }
                    }
                    RoomEvent::Reconnecting => state.send_modify(|s| s.phase = Phase::Reconnecting),
                    RoomEvent::Reconnected => {
                        apply_microphone_bitrate(mic.as_ref(), mic_bitrate, mic_published);
                        apply_subscriptions(&room, viewing, social.is_some(), &watched);
                        if let Some(exchange) = &exchange { exchange.hello(&room, None).await; }
                        sync_participants(&room, state);
                        state.send_modify(|s| { s.cinema_lights_off = lights_off(&room); s.reconnect_generation += 1; s.phase = Phase::Connected; });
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
                            #[cfg(windows)]
                            if publication.source() == TrackSource::Microphone {
                                microphones.subscribe(track.clone());
                            }
                            // the saved volume of this person's microphone or stream sound applies as soon as it arrives
                            let key = (screen_client::owner(participant.identity().as_str()).to_owned(), publication.source() == TrackSource::ScreenshareAudio);
                            let id = track.rtc_track().id();
                            let gain = if key.1 { 1.0 } else { spatial.get(&key.0).copied().unwrap_or(1.0) };
                            if gain != 1.0 || volumes.contains_key(&key) {
                                set_track_volume(&id, volumes.get(&key).copied().unwrap_or(1.0) * gain);
                            }
                            audio_tracks.insert(key, (id, track.sid().to_string()));
                            if config.deaf { track.disable(); }
                            immediate_audio.lock().unwrap_or_else(|p| p.into_inner()).remote.insert(track.sid().to_string(), track.rtc_track());
                        }
                        RemoteTrack::Video(track) => {
                            let sid = track.sid().to_string();
                            let (identity, screen) = (screen_client::owner(participant.identity().as_str()).to_owned(), publication.source() == TrackSource::Screenshare);
                            #[cfg(windows)]
                            if screen {
                                screens.subscribe(track.rtc_track().id(), sid.clone(), identity.clone());
                            }
                            if viewing {
                                if let Some(old) = readers.0.remove(&sid) { old.abort(); }
                                readers.0.insert(sid.clone(), video_reader(track.rtc_track(), sid, identity, screen, state.clone()));
                            }
                        }
                    },
                    RoomEvent::TrackUnsubscribed { track, .. } => {
                        let sid = track.sid().to_string();
                        #[cfg(windows)]
                        microphones.unsubscribe(&sid);
                        #[cfg(windows)]
                        screens.unsubscribe(&sid);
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
    drop(drawing);
    drop(camera);
    drop(screen);
    if let Some(mic) = &mic { mic.mute(); }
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
    webrtc_sys::audio_track::configure_microphone_activity(!config.push_to_talk, config.input_sensitivity, config.auto_gain);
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
        .map(|participant| screen_client::owner(participant.identity().as_str()).to_owned())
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
    state.send_if_modified(|s| {
        if s.viewers == map { return false; }
        s.viewers = map;
        true
    });
}

async fn refresh_viewers(room: &Room, remote: &BTreeMap<String, Vec<String>>, local: &mut Vec<String>, state: &watch::Sender<Snapshot>) {
    let next = watched_streams(room);
    if next != *local {
        *local = next;
        send_viewers(room, serde_json::json!({"v": 1, "t": "watch", "p": local}), None).await;
    }
    rebuild_viewers(room, remote, local, state);
}

pub(super) fn video_reader(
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
    // Local Unix capture uses libyuv's limited-range ARGBToI420 conversion.
    // Keep the existing BT.709 default for screen streams from other devices.
    let bt709 = screen && (cfg!(windows) || state.borrow().identity != identity);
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
            let pixels = Arc::new(super::video_image::VideoImage::new(buffer, bt709));
            let image = Arc::new(gpui::RenderImage::from_planar(stream_id, pixels.clone()));
            let player = playback.get_or_insert_with(|| Arc::new(super::video_image::VideoPlayback::new(image.clone())));
            player.publish(image);
            if screen { super::social::screen_ready(); }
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

async fn apply_audio(
    audio: Option<&PlatformAudio>,
    mic: Option<&LocalAudioTrack>,
    published: bool,
    config: &Config,
    state: &watch::Sender<Snapshot>,
    immediate: &Mutex<ImmediateAudio>,
) {
    let (Some(audio), Some(mic)) = (audio, mic) else {
        state.send_modify(|s| { s.muted = true; s.forced_mute = true; s.error = Some("voice.micTestFailed"); });
        return;
    };
    configure_audio_processing(audio, config);
    // AdmProxy leaves capture running between PTT presses. Stop it explicitly
    // on mute, loss of speaking permission, unpublish or disconnect.
    let allowed = config.speak && !config.deaf && !state.borrow().server_muted;
    let capture_wanted = published && allowed && (config.push_to_talk || !config.muted);
    let mut capture_failed = false;
    if !capture_wanted {
        mic.mute();
        let _ = audio.stop_recording();
    } else {
        if config.push_to_talk {
            let gate = immediate.lock().unwrap_or_else(|p| p.into_inner());
            if !gate.ptt_held { gate.apply_ptt(mic, false); }
        }
        match start_capture(audio).await {
            Ok(()) => {
                if config.push_to_talk {
                    immediate.lock().unwrap_or_else(|p| p.into_inner()).apply_ptt(mic, true);
                } else {
                    // A fast UI gate may have disabled the RTC track without changing publication state.
                    mic.enable();
                    mic.unmute();
                }
                state.send_modify(|s| {
                    if matches!(s.error, Some("voice.micTestFailed" | "voice.deviceApplyFailed")) { s.error = None; }
                });
            }
            Err(error) => {
                eprintln!("voice: start_recording failed: {error:?}");
                crate::diagnostics::record(&format!("voice: microphone capture start failed: {error}"));
                mic.mute();
                let _ = audio.stop_recording();
                capture_failed = true;
                state.send_modify(|s| s.error = Some("voice.micTestFailed"));
            }
        }
    }
    state.send_modify(|s| {
        s.muted = config.muted || !allowed || !published || capture_failed;
        s.forced_mute = !config.speak || !published || capture_failed
            || matches!(s.error, Some("voice.micTestFailed" | "voice.deviceApplyFailed"));
    });
}

/// Selects saved ADM devices, handling streams initialized before or during a call.
fn apply_devices(audio: &PlatformAudio, input: &str, output: &str) -> Result<(), String> {
    use livekit::prelude::{PlayoutDeviceId, RecordingDeviceId};
    let mut errors = Vec::new();
    for (is_input, saved_id) in [(true, input), (false, output)] {
        // Resolve the system default directly. Listing every endpoint, including
        // multiple identical recording enumerations, is unnecessary for it.
        let selected = if saved_id == super::prefs::DEFAULT {
            saved_id
        } else if is_input {
            let devices = audio.recording_devices().collect::<Vec<_>>();
            device_selection::available_or_default(saved_id, devices.iter().map(|device| device.id.as_str()))
        } else {
            let devices = audio.playout_devices().collect::<Vec<_>>();
            device_selection::available_or_default(saved_id, devices.iter().map(|device| device.id.as_str()))
        };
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

/// Screen sharing uses one stream even when viewers are already present.
/// Keep the auxiliary camera layers within the requested size and rate.
fn video_options(
    is_screen: bool,
    limits: VideoLimits,
    others: usize,
    codec: livekit::options::VideoCodec,
) -> TrackPublishOptions {
    use livekit::options::VideoPreset;
    let cores = std::thread::available_parallelism().map_or(2, usize::from);
    let layer_heights: &[u32] = if is_screen || others == 0 { &[] } else if cores <= 4 { &[216] } else { &[216, 540] };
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

#[cfg(windows)]
async fn publish_gpu_screen(
    room: &Room, selection: &Source, limits: VideoLimits,
) -> Option<(Capture, LocalVideoTrack, LocalTrackPublication)> {
    let mut capture = capture::gpu::start(selection, limits).await?;
    let track = LocalVideoTrack::create_video_track("screen", capture.source());
    let options = TrackPublishOptions {
        source: TrackSource::Screenshare,
        video_encoding: Some(VideoEncoding { max_bitrate: u64::from(limits.bitrate) * 1000, max_framerate: f64::from(limits.fps) }),
        video_codec: livekit::options::VideoCodec::H264,
        video_encoder: livekit::webrtc::rtp_sender::VideoEncoderBackend::PreEncoded,
        simulcast: false,
        degradation_preference: Some(livekit::webrtc::rtp_parameters::DegradationPreference::MaintainFramerateAndResolution),
        ..Default::default()
    };
    match room.local_participant().publish_track(LocalTrack::Video(track.clone()), options).await {
        Ok(publication) => {
            capture.request_key();
            Some((capture, track, publication))
        }
        Err(error) => {
            crate::diagnostics::record(&format!("video: pre-encoded publish failed: {error}"));
            capture.shutdown().await;
            None
        }
    }
}

async fn publish_video(
    room: &Room, selection: &Source, limits: VideoLimits, ceiling: VideoLimits, try_gpu: bool,
) -> Result<(Capture, LocalVideoTrack, LocalTrackPublication), capture::StartError> {
    let is_screen = selection.screen();
    #[cfg(windows)]
    if try_gpu && is_screen {
        if let Some(published) = publish_gpu_screen(room, selection, limits).await {
            return Ok(published);
        }
    }
    #[cfg(not(windows))]
    let _ = try_gpu;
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
}

async fn start_video(
    room: &Room,
    slot: &mut Option<Published>,
    selection: Source,
    share_audio: Option<super::desktop_audio::Sound>,
    config: &Config,
    state: &watch::Sender<Snapshot>,
    viewing: bool,
    try_gpu: bool,
) {
    let is_screen = selection.screen();
    let audio_route = if is_screen {
        share_audio.unwrap_or_else(|| super::quality_prefs::desktop_audio().into())
    } else {
        super::desktop_audio::Sound::Off
    };
    let wants_audio = audio_route.enabled();
    let (limits, ceiling) = policy(config, is_screen).await;
    if slot.as_mut().is_some_and(|p| p.selection == selection && p.limits == limits &&
        p.audio_route == audio_route && p.media.audio() == wants_audio && !p.media.finished()) { return; }
    stop_video(room, slot, is_screen, config, state).await;
    let result = async {
        if connect_policy::use_screen_worker(is_screen, config.encrypted) {
            // Ask in the GUI application's permission context, before the
            // short-lived worker ticket is requested.
            #[cfg(target_os = "macos")]
            if !capture::screen_access().await { return Err(capture::StartError::Permission); }
            if let Some(ticket) = screen_client::Ticket::open(room, config).await? {
                if let Some(mut worker) = share_process::Worker::start(ticket, &selection, limits, ceiling, audio_route.clone(), try_gpu).await? {
                    worker.view(viewing, room.local_participant().identity().to_string(), state);
                    return Ok((worker.sid.clone(), Media::Worker(Box::new(worker))));
                }
                crate::diagnostics::record("video: screen worker unavailable, using the voice connection");
            }
        }
        let (capture, track, publication) = publish_video(room, &selection, limits, ceiling, try_gpu && !config.encrypted).await?;
        let audio = if wants_audio { publish_desktop_audio(room, std::process::id(), audio_route.clone()).await } else { None };
        apply_capture_processing(config);
        Ok::<_, capture::StartError>((publication.sid(), Media::Local(Box::new(LocalMedia { capture, track, audio }))))
    }.await;
    match result {
        Ok((sid, media)) => {
            media.preview_mode(viewing && config.show_own_screen, config.preview);
            let preview = (is_screen && config.preview).then(|| super::preview::Preview::start(media.local_track().rtc_track(), config.session.clone(), config.guild.clone(), config.channel.clone(), sid.to_string()));
            let audio_failed = wants_audio && !media.audio();
            *slot = Some(Published { selection, limits, sid, preview, media, audio_route });
            state.send_modify(|s| { if is_screen { s.screen = true; s.screen_limits = Some(limits); } else { s.camera = true; } s.error = audio_failed.then_some("voice.desktopAudioFailed"); });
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
    if let Some(published) = slot.take() {
        drop(published.preview);
        match published.media {
            Media::Local(mut m) => {
                m.capture.shutdown().await;
                drop(m.capture);
                if let Some(audio) = m.audio.take() {
                    let _ = room.local_participant().unpublish_track(&audio.sid).await;
                }
                let _ = room.local_participant().unpublish_track(&published.sid).await;
            }
            Media::Worker(mut w) => {
                w.close().await;
                state.send_modify(|s| { s.videos.remove(published.sid.as_str()); });
            }
        }
        state.send_modify(|s| if screen { s.screen = false; s.screen_limits = None; s.screen_live = None; } else { s.camera = false });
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
        for limits in [VideoLimits::new(1280, 720, 30, 3000), VideoLimits::new(1920, 1080, 60, 8000), VideoLimits::new(3840, 2160, 60, 20000), VideoLimits::new(640, 360, 5, 1500)] {
            for screen in [false, true] {
                let options = video_options(screen, limits, 3, livekit::options::VideoCodec::VP8);
                assert_eq!(options.simulcast, !screen);
                assert_eq!(options.simulcast_layers.as_ref().unwrap().is_empty(), screen);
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
    fn desktop_preserves_both_channels_and_keeps_continuous_program_audio() {
        let options = desktop_options();
        assert_eq!(options.source, TrackSource::ScreenshareAudio);
        assert!(options.red);
        assert_eq!(options.audio_encoding.unwrap().max_bitrate, 128_000);
        assert!(!options.dtx);
        let source = desktop_source();
        assert_eq!(source.num_channels(), 2);
        assert_eq!(source.sample_rate(), 48_000);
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
                ..Default::default()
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
    fn ptt_release_wins_over_a_queued_press_and_preserves_remote_audio() {
        let (engine, remote) = ui_engine();
        let runtime = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
        runtime.block_on(async {
            let source = NativeAudioSource::new(AudioSourceOptions::default(), 48000, 1, 100);
            let mic = LocalAudioTrack::create_audio_track("ptt", RtcAudioSource::Native(source));
            mic.mute();
            remote.set_enabled(true);
            {
                let mut audio = engine.immediate_audio.lock().unwrap();
                audio.mic = Some(mic.rtc_track());
                audio.remote.insert("peer".into(), remote.clone());
            }
            engine.send(Command::PushToTalk(true));
            engine.immediate_audio.lock().unwrap().apply_ptt(&mic, false);
            assert!(!mic.is_enabled(), "permission denied");
            engine.immediate_audio.lock().unwrap().apply_ptt(&mic, true);
            assert!(mic.is_enabled() && remote.enabled());
            engine.send(Command::PushToTalk(false));
            assert!(!mic.is_enabled() && remote.enabled());
            engine.immediate_audio.lock().unwrap().apply_ptt(&mic, true);
            assert!(mic.is_muted() && !mic.is_enabled() && remote.enabled());
            engine.send(Command::PushToTalk(true));
            engine.immediate_audio.lock().unwrap().apply_ptt(&mic, true);
            assert!(mic.is_enabled());
            engine.send(Command::InputMode { push_to_talk: true });
            engine.immediate_audio.lock().unwrap().apply_ptt(&mic, true);
            assert!(mic.is_muted() && !mic.is_enabled() && remote.enabled());
            engine.send(Command::Audio { muted: true, deaf: true });
            assert!(!remote.enabled(), "explicit deafen must still work");
        });
    }

    #[test]
    fn sender_fps_includes_stalls_and_handles_a_new_ssrc() {
        assert_eq!(sender_fps(Some(100), 181, Some(2.0), 60), 41);
        assert_eq!(sender_fps(Some(100), 100, Some(2.0), 60), 0);
        assert_eq!(sender_fps(Some(100), 2, Some(2.0), 5), 5);
        assert_eq!(sender_fps(None, 100, None, 30), 30);
    }

    #[test]
    fn stats_separate_voice_from_screen_sound() {
        use livekit::{rtc_engine::SessionStats, webrtc::stats::{MediaSourceStats, OutboundRtpStats, RtcStats}};
        let sample = |bytes| {
            let mut source = MediaSourceStats::default();
            source.rtc.id = "voice-source".into();
            source.source.track_identifier = "voice-track".into();
            let audio = |id: &str, n| {
                let mut a = OutboundRtpStats::default();
                a.rtc.id = id.into();
                a.outbound.media_source_id = id.into();
                a.stream.kind = "audio".into();
                a.sent.bytes_sent = n;
                RtcStats::OutboundRtp(a)
            };
            SessionStats { subscriber_stats: vec![], publisher_stats: vec![audio("share-source",bytes*4u64),audio("voice-source",bytes),RtcStats::MediaSource(source)] }
        };
        let mut cursor = StatsCursor { mic_track_id: Some("voice-track".into()), has_desktop:true, ..Default::default() };
        cursor.read(&sample(0));
        cursor.at = Some(std::time::Instant::now() - Duration::from_secs(1));
        let stats = cursor.read(&sample(8000));
        assert!((stats.mic_kbps.unwrap()-64.).abs()<1.);
        assert!((stats.desktop_kbps.unwrap()-256.).abs()<2.);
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
}
