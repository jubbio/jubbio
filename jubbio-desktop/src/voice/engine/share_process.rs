//! Independent screen publisher. Private pipes carry bounded control messages,
//! never pixels, microphone samples or the signed-in user's session.
use super::*;
use livekit::webrtc::{
    stats::RtcStats,
    video_frame::{I420Buffer, VideoFrame, VideoRotation},
    video_source::{native::NativeVideoSource, RtcVideoSource, VideoResolution},
};
use serde::{Deserialize, Serialize};
#[cfg(windows)]
use std::os::windows::process::CommandExt;
use std::{
    io::{self, BufRead, BufReader, Read, Write},
    process::{Child, Command, Stdio},
};
mod preview;
#[cfg(unix)]
mod unix;

#[derive(Serialize, Deserialize)]
struct Start {
    ticket: screen_client::Ticket,
    voice_pid: u32,
    id: u64,
    window: bool,
    limits: VideoLimits,
    ceiling: VideoLimits,
    audio: crate::voice::desktop_audio::Sound,
    gpu: bool,
    mapping: usize,
}

#[derive(Serialize, Deserialize)]
enum Control {
    Preview(bool, bool),
    Limits(VideoLimits),
    Repair,
    Voice(Vec<Voice>),
    Stop,
}

#[derive(Serialize, Deserialize)]
enum Event {
    Ready {
        pid: u32,
        sid: String,
        audio: bool,
        gpu: bool,
    },
    Denied,
    Failed,
    AudioLost,
    QualityFailed,
    RetryRaw,
    Report {
        live: (u32, u32),
        videos: Vec<VideoStat>,
        kbps: f32,
        audio_kbps: Option<f32>,
    },
    Frame(u32, u32, i64),
}

// Preserve the audio-first guard across the two independent congestion
// controllers. Only counters actually used by VideoBudget cross the pipe.
#[derive(Serialize, Deserialize)]
enum Voice {
    Sent(u32, u64, f64),
    Received(u64, f64, f64),
}

impl Voice {
    fn from_stats(stat: &RtcStats) -> Option<Self> {
        match stat {
            RtcStats::OutboundRtp(r) if r.stream.kind == "audio" => Some(Self::Sent(
                r.stream.ssrc,
                r.sent.packets_sent,
                r.outbound.total_packet_send_delay,
            )),
            RtcStats::RemoteInboundRtp(r) if r.stream.kind == "audio" => Some(Self::Received(
                r.remote_inbound.round_trip_time_measurements,
                r.remote_inbound.round_trip_time,
                r.remote_inbound.fraction_lost,
            )),
            _ => None,
        }
    }

    fn stats(self) -> RtcStats {
        match self {
            Self::Sent(ssrc, packets, delay) => {
                let mut r = livekit::webrtc::stats::OutboundRtpStats::default();
                r.stream.kind = "audio".into();
                r.stream.ssrc = ssrc;
                r.sent.packets_sent = packets;
                r.outbound.total_packet_send_delay = delay;
                RtcStats::OutboundRtp(r)
            }
            Self::Received(reports, rtt, loss) => {
                let mut r = livekit::webrtc::stats::RemoteInboundRtpStats::default();
                r.stream.kind = "audio".into();
                r.remote_inbound.round_trip_time_measurements = reports;
                r.remote_inbound.round_trip_time = rtt;
                r.remote_inbound.fraction_lost = loss;
                RtcStats::RemoteInboundRtp(r)
            }
        }
    }
}

fn send(out: &mut impl Write, msg: &impl Serialize) -> io::Result<()> {
    let mut json = serde_json::to_vec(msg)?;
    json.push(b'\n');
    out.write_all(&json)?;
    out.flush()
}

fn receive<T: serde::de::DeserializeOwned>(input: &mut impl BufRead) -> Option<T> {
    let mut line = Vec::new();
    input.take(65536).read_until(b'\n', &mut line).ok()?;
    if line.last() != Some(&b'\n') {
        return None;
    }
    serde_json::from_slice(&line).ok()
}

// A separate executable name, without a second updater or a version-skewed
// SDK. Only launch a link we just created to this exact running image. On a
// read-only install launch that image directly, still in a new process.
#[cfg(windows)]
struct Image(Option<std::path::PathBuf>);

#[cfg(windows)]
impl Drop for Image {
    fn drop(&mut self) {
        if let Some(dir) = &self.0 {
            let _ = std::fs::remove_file(dir.join("JubbioShare.exe"));
            let _ = std::fs::remove_dir(dir);
        }
    }
}

struct Process {
    child: Child,
    #[cfg(windows)]
    _image: Image,
}

impl Process {
    fn launch(test_harness: bool) -> io::Result<(Self, preview::Slot, usize)> {
        let exe = std::env::current_exe()?;
        #[cfg(test)]
        let exe = if test_harness {
            exe
        } else {
            std::path::Path::new("target/debug")
                .join(format!("Jubbio{}", std::env::consts::EXE_SUFFIX))
                .canonicalize()?
        };
        // Keep the same signed binary and bundle identity for macOS screen
        // permissions. This also reuses the mounted executable in an AppImage.
        #[cfg(unix)]
        let mut cmd = Command::new(exe);
        #[cfg(windows)]
        let (mut cmd, image) = {
            // The signed Store package contains its own read-only worker.
            let packaged = crate::os::autostart::packaged();

            let dir = exe.with_file_name(format!(".share-{:016x}", rand::random::<u64>()));
            let link = dir.join("JubbioShare.exe");
            let image = if !packaged && std::fs::create_dir(&dir).is_ok() {
                if std::fs::hard_link(&exe, &link).is_ok() {
                    Image(Some(dir))
                } else {
                    let _ = std::fs::remove_dir(dir);
                    Image(None)
                }
            } else {
                Image(None)
            };
            let cmd = Command::new(if packaged {
                exe.with_file_name("JubbioShare.exe")
            } else if image.0.is_some() {
                link
            } else {
                exe
            });
            (cmd, image)
        };
        if !test_harness {
            cmd.arg("--screen-publisher").stderr(Stdio::null());
        }
        #[cfg(test)]
        {
            if test_harness {
                cmd.args([
                    "--exact",
                    "voice::engine::share_process::worker_entry",
                    "--ignored",
                    "--nocapture",
                    "--quiet",
                ]);
            }
            cmd.env_remove("JUBBIO_TEST_SCREEN_TOKEN")
                .env_remove("JUBBIO_TEST_SUBSCRIBE_TOKEN")
                .env_remove("JUBBIO_TEST_PUBLISH_TOKEN");
        }
        cmd.stdin(Stdio::piped()).stdout(Stdio::piped());
        #[cfg(windows)]
        {
            cmd.creation_flags(windows_sys::Win32::System::Threading::CREATE_NO_WINDOW);
            let child = cmd.spawn()?;
            let process = Self { child, _image: image };
            let (slot, mapping) = preview::Slot::create(&process.child)?;
            Ok((process, slot, mapping))
        }
        #[cfg(unix)]
        {
            let (child, slot, mapping) = preview::Slot::launch(cmd)?;
            Ok((Self { child }, slot, mapping))
        }
    }
}

impl Process {
    fn terminate(&mut self) {
        if !matches!(self.child.try_wait(), Ok(Some(_))) {
            let _ = self.child.kill();
            let _ = self.child.wait();
        }
    }
}

impl Drop for Process {
    fn drop(&mut self) {
        self.terminate();
    }
}

#[derive(Default)]
struct Health {
    live: (u32, u32),
    kbps: f32,
    audio_kbps: Option<f32>,
    videos: Vec<VideoStat>,
    retry_raw: bool,
    lost_audio: bool,
    quality_failed: bool,
}

pub(super) struct Worker {
    process: Process,
    commands: std::sync::mpsc::SyncSender<Control>,
    health: Arc<Mutex<Health>>,
    reader: Option<tokio::task::JoinHandle<()>>,
    pub(super) preview: LocalVideoTrack,
    pub(super) sid: livekit::id::TrackSid,
    pub(super) audio: bool,
    pub(super) gpu: bool,
}
impl Worker {
    pub(super) async fn start(
        ticket: screen_client::Ticket,
        selection: &Source,
        limits: VideoLimits,
        ceiling: VideoLimits,
        audio: impl Into<crate::voice::desktop_audio::Sound>,
        gpu: bool,
    ) -> Result<Option<Self>, capture::StartError> {
        let Source::Screen { id, window, .. } = *selection else {
            return Ok(None);
        };
        let audio = audio.into();
        let setup = move || -> io::Result<_> {
            // Only the silent lifecycle test can use the normal executable.
            // Network tests must always use the synthetic audio producer.
            #[cfg(test)]
            let test_harness = audio.enabled() || std::env::var_os("JUBBIO_TEST_NATIVE_SHARE").is_none();
            #[cfg(not(test))]
            let test_harness = false;
            let (mut process, mut slot, mapping) = Process::launch(test_harness)?;
            let child = &mut process.child;
            let mut input = child.stdin.take().unwrap();
            let mut out = BufReader::new(child.stdout.take().unwrap());
            let start = Start {
                ticket,
                voice_pid: std::process::id(),
                id,
                window,
                limits,
                ceiling,
                audio,
                gpu,
                mapping,
            };
            let (commands, rx) = std::sync::mpsc::sync_channel(16);
            std::thread::Builder::new()
                .name("share-control".into())
                .spawn(move || {
                    if send(&mut input, &start).is_err() {
                        return;
                    }
                    drop(start);
                    for command in rx {
                        if send(&mut input, &command).is_err() {
                            break;
                        }
                    }
                })?;
            let health = Arc::new(Mutex::new(Health::default()));
            let status = health.clone();
            let source = NativeVideoSource::new(
                VideoResolution {
                    width: limits.width,
                    height: limits.height,
                },
                true,
            );
            source.capture_frame(&VideoFrame {
                rotation: VideoRotation::VideoRotation0,
                timestamp_us: 0,
                frame_metadata: None,
                buffer: I420Buffer::new_black(480, 270),
            });
            let preview = LocalVideoTrack::create_video_track("share-preview", RtcVideoSource::Native(source.clone()));
            let (ready, started) = tokio::sync::oneshot::channel();
            std::thread::Builder::new().name("share-events".into()).spawn(move || {
                // The test harness prints a banner before entering the worker.
                #[cfg(test)]
                while test_harness {
                    let mut banner = String::new();
                    if out.by_ref().take(4096).read_line(&mut banner).unwrap_or(0) == 0 {
                        return;
                    }
                    if banner.trim() == "SHARE-TEST" {
                        break;
                    }
                }
                let Some(event) = receive::<Event>(&mut out) else {
                    return;
                };
                if ready.send(event).is_err() {
                    return;
                }
                while let Some(event) = receive::<Event>(&mut out) {
                    match event {
                        Event::Frame(w, h, timestamp_us) => {
                            if let Some(buffer) = slot.read(w, h) {
                                source.capture_frame(&VideoFrame {
                                    rotation: VideoRotation::VideoRotation0,
                                    timestamp_us,
                                    frame_metadata: None,
                                    buffer,
                                });
                            }
                        }
                        Event::Report {
                            live,
                            videos,
                            kbps,
                            audio_kbps,
                        } => {
                            let mut state = status.lock().unwrap();
                            state.live = live;
                            state.videos = videos;
                            state.kbps = kbps;
                            state.audio_kbps = audio_kbps;
                        }
                        Event::AudioLost => status.lock().unwrap().lost_audio = true,
                        Event::QualityFailed => status.lock().unwrap().quality_failed = true,
                        Event::RetryRaw => status.lock().unwrap().retry_raw = true,
                        _ => break,
                    }
                }
            })?;
            Ok((process, commands, health, preview, started))
        };
        let Ok(Ok((process, commands, health, preview, started))) = tokio::task::spawn_blocking(setup).await else {
            return Ok(None);
        };
        let Ok(Ok(event)) = tokio::time::timeout(Duration::from_secs(16), started).await else {
            return Ok(None);
        };
        match event {
            Event::Ready { pid, sid, audio, gpu } if pid == process.child.id() && pid != std::process::id() => {
                let sid = sid.try_into().map_err(|_| capture::StartError::Publish)?;
                crate::diagnostics::record(&format!("video: independent WebRTC worker pid={pid}, GPU={gpu}"));
                Ok(Some(Self {
                    process,
                    commands,
                    health,
                    preview,
                    reader: None,
                    sid,
                    audio,
                    gpu,
                }))
            }
            Event::Denied => Err(capture::StartError::Publish),
            _ => Ok(None),
        }
    }

    #[cfg(test)]
    pub(super) async fn lose_parent(&mut self) {
        // Drop only the command pipe. Do not kill the child in this test.
        let (tx, _) = std::sync::mpsc::sync_channel(1);
        self.commands = tx;
        tokio::time::timeout(Duration::from_secs(3), async {
            while !self.ended() {
                tokio::time::sleep(Duration::from_millis(20)).await;
            }
        })
        .await
        .expect("orphaned screen publisher");
    }
    #[cfg(test)]
    pub(super) fn pid(&self) -> u32 {
        self.process.child.id()
    }
    pub(super) fn ended(&mut self) -> bool {
        !matches!(self.process.child.try_wait(), Ok(None))
    }
    pub(super) fn retry_raw(&self) -> bool {
        self.health.lock().unwrap().retry_raw
    }
    pub(super) fn check(&mut self, state: &watch::Sender<Snapshot>) {
        let mut health = self.health.lock().unwrap();
        if std::mem::take(&mut health.lost_audio) {
            self.audio = false;
            state.send_modify(|s| s.error = Some("voice.desktopAudioFailed"));
        }
        if std::mem::take(&mut health.quality_failed) {
            state.send_modify(|s| s.error = Some(capture::StartError::Publish.message(true)));
        }
    }
    pub(super) fn view(&mut self, visible: bool, owner: String, state: &watch::Sender<Snapshot>) {
        if let Some(task) = self.reader.take() {
            task.abort();
        }
        if visible {
            self.reader = Some(video_reader(
                self.preview.rtc_track(),
                self.sid.to_string(),
                owner,
                true,
                state.clone(),
            ));
        }
    }
    pub(super) fn preview_mode(&self, viewing: bool, card: bool) {
        let _ = self.commands.try_send(Control::Preview(viewing, card));
    }
    pub(super) fn set_limits(&self, limits: VideoLimits) -> Result<(), String> {
        self.commands
            .try_send(Control::Limits(limits))
            .map_err(|_| "screen publisher busy".into())
    }
    #[cfg(windows)]
    pub(super) fn repair(&self) {
        let _ = self.commands.try_send(Control::Repair);
    }
    pub(super) fn feedback(&self, reports: &[RtcStats]) {
        let _ = self
            .commands
            .try_send(Control::Voice(reports.iter().filter_map(Voice::from_stats).collect()));
    }
    pub(super) fn merge(&self, stats: &mut Stats) -> (u32, u32) {
        let state = self.health.lock().unwrap();
        stats.videos.extend(state.videos.iter().cloned());
        stats.outbound_kbps += state.kbps;
        stats.desktop_kbps = state.audio_kbps;
        state.live
    }
    pub(super) async fn close(&mut self) {
        if let Some(task) = self.reader.take() {
            task.abort();
            let _ = task.await;
        }
        let _ = self.commands.try_send(Control::Stop);
        let graceful = tokio::time::timeout(Duration::from_secs(2), async {
            while !self.ended() {
                tokio::time::sleep(Duration::from_millis(20)).await;
            }
        })
        .await;
        if graceful.is_err() && !self.ended() {
            crate::diagnostics::record("video: screen worker exceeded stop deadline, terminating");
            #[cfg(test)]
            eprintln!("WORKER forced stop");
            self.process.terminate();
        }
    }
}

impl Drop for Worker {
    fn drop(&mut self) {
        if let Some(task) = self.reader.take() {
            task.abort();
        }
    }
}
pub(crate) fn run_screen_publisher() {
    if !connect_policy::SCREEN_WORKER_ENABLED {
        return;
    }
    let mut input = BufReader::new(io::stdin());
    let Some(start) = receive::<Start>(&mut input) else {
        return;
    };
    let (tx, rx) = mpsc::channel(32);
    if std::thread::Builder::new()
        .name("voice-lifetime".into())
        .spawn(move || {
            while let Some(command) = receive::<Control>(&mut input) {
                if tx.blocking_send(command).is_err() {
                    return;
                }
            }
            // A closed pipe means the call process has gone away. This also
            // covers startup, a pending connect and an unresponsive RTC runtime.
            std::process::exit(0);
        })
        .is_err()
    {
        return;
    }
    let Ok(runtime) = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .thread_name("share-rtc")
        .enable_all()
        .build()
    else {
        return;
    };
    runtime.block_on(publish(start, rx));
    runtime.shutdown_timeout(Duration::from_millis(300));
}

fn emit(event: Event) -> bool {
    send(&mut io::stdout().lock(), &event).is_ok()
}

async fn publish(start: Start, mut commands: mpsc::Receiver<Control>) {
    let Start {
        ticket,
        voice_pid,
        id,
        window,
        limits,
        ceiling,
        audio,
        gpu,
        mapping,
    } = start;
    let Ok(mut slot) = preview::Slot::open(mapping) else {
        return;
    };
    let mut client =
        match screen_client::Publisher::connect(&ticket.url, &ticket.token, &ticket.room, &ticket.identity).await {
            Ok(Some(c)) => c,
            Err(_) => {
                emit(Event::Denied);
                return;
            }
            Ok(None) => {
                emit(Event::Failed);
                return;
            }
        };
    drop(ticket);
    let selection = Source::Screen {
        id,
        window,
        name: String::new(),
    };
    let Ok((capture, track, publication)) = publish_video(&client.room, &selection, limits, ceiling, gpu).await else {
        emit(Event::Failed);
        return;
    };
    let allowed = client
        .room
        .local_participant()
        .permission()
        .is_some_and(|p| p.can_publish_sources.contains(&4));
    let audio = if audio.enabled() && allowed {
        #[cfg(not(test))]
        let sound = publish_desktop_audio(&client.room, voice_pid, audio).await;
        #[cfg(all(test, not(windows)))]
        let sound: Option<ScreenAudio> = None;
        #[cfg(all(test, windows))]
        let sound = {
            assert_ne!(voice_pid, std::process::id());
            gpu_share_test::media::synthetic_desktop(&client.room).await
        };
        sound
    } else {
        None
    };
    #[cfg(windows)]
    let is_gpu = capture.uses_gpu();
    #[cfg(not(windows))]
    let is_gpu = false;
    let mut media = LocalMedia { capture, track, audio };
    if !emit(Event::Ready {
        pid: std::process::id(),
        sid: publication.sid().to_string(),
        audio: media.audio.is_some(),
        gpu: is_gpu,
    }) {
        return;
    }
    let mut preview: Option<NativeVideoStream> = None;
    #[cfg(unix)]
    let mut card_due: Option<std::time::Instant> = None;
    let mut health = tokio::time::interval(Duration::from_millis(250));
    let mut feedback = tokio::time::interval(Duration::from_millis(500));
    health.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
    feedback.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
    let mut voice = Vec::new();
    let mut cursor = StatsCursor::default();
    let mut tick = 0u32;
    // The preview can start during the initial sender negotiation.
    // Coalesce changes until the first 500 ms feedback interval, without
    // depending on a subscriber, a bandwidth estimate or a stats response.
    let mut starting = true;
    let mut pending_limits = None;
    loop {
        tokio::select! {
            command = commands.recv() => match command {
                None | Some(Control::Stop) => break,
                Some(Control::Limits(limits)) => {
                    if starting {
                        pending_limits = Some(limits);
                    } else if media.capture.set_limits(&media.track, limits).is_err() {
                        emit(Event::QualityFailed);
                    }
                }
                Some(Control::Preview(view,card)) => {
                    media.capture.preview_mode(view,card);
                    #[cfg(unix)]
                    { card_due = (!view && card).then(std::time::Instant::now); }
                    if !view && !card { preview = None; }
                    else if preview.is_none() {
                        preview = Some(NativeVideoStream::new(media.local_track().rtc_track()));
                    }
                }
                Some(Control::Repair) => {
                    #[cfg(windows)]
                    media.capture.repair_stalled_screen();
                }
                Some(Control::Voice(v)) => voice = v.into_iter().map(Voice::stats).collect(),
            },
            _ = health.tick() => {
                if client.ended() {break;}
                if media.capture.finished() {
                    if media.capture.retry_raw() {emit(Event::RetryRaw);}
                    break;
                }
                if media.retire_audio(&client.room).await {emit(Event::AudioLost);}
            }
            _ = feedback.tick() => {
                let report = tick%4 == 0;
                tick = tick.wrapping_add(1);
                if starting && tick >= 2 {
                    starting = false;
                    if let Some(next) = pending_limits.take() {
                        if media.capture.set_limits(&media.track, next).is_err() {
                            emit(Event::QualityFailed);
                        }
                    }
                }
                if !report && !media.fast_feedback() { continue; }
                let Ok(mut raw) = client.room.get_stats().await else { continue; };
                if report {
                    cursor.has_desktop = media.audio.is_some();
                    let mut stats = cursor.read(&raw);
                    #[cfg(windows)]
                    media.annotate(&mut stats);
                    if !emit(Event::Report {live:media.capture.live(), videos:stats.videos,kbps:stats.outbound_kbps,audio_kbps:stats.desktop_kbps}) {break;}
                }
                raw.publisher_stats.extend_from_slice(&voice);
                media.feedback(&raw.publisher_stats);
            }
            frame = async {preview.as_mut().unwrap().next().await}, if preview.is_some() => {
                let Some(frame) = frame else {preview=None;continue;};
                #[cfg(unix)]
                if let Some(at) = &mut card_due {
                    if std::time::Instant::now() < *at {continue;}
                    *at = std::time::Instant::now() + Duration::from_secs(2);
                }
                if let Some(i420) = frame.buffer.as_i420() {
                    if slot.write(i420) && !emit(Event::Frame(frame.buffer.width(),frame.buffer.height(),frame.timestamp_us)) {break;}
                }
            }
        }
    }
    drop(preview);
    media.capture.shutdown().await;
    drop(media);
    let _ = tokio::time::timeout(Duration::from_millis(850), client.close()).await;
}

#[cfg(test)]
#[test]
#[ignore = "subprocess entry, requires private pipes"]
fn worker_entry() {
    println!("\nSHARE-TEST");
    run_screen_publisher();
}
