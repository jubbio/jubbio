//! LiveKit on port 17880 with distinct local tokens. The duplex test uses two
//! synthetic clients in one process. Run the device probes separately.
use super::*;
use livekit::webrtc::{
    audio_frame::AudioFrame,
    audio_source::{native::NativeAudioSource, AudioSourceOptions, RtcAudioSource},
    audio_stream::native::NativeAudioStream,
};

const URL: &str = "ws://127.0.0.1:17880";

#[cfg(windows)]
struct Com;
#[cfg(windows)]
impl Com {
    fn new() -> Self {
        use windows::Win32::System::Com::*;
        unsafe { CoInitializeEx(None, COINIT_MULTITHREADED).unwrap() };
        Self
    }
}
#[cfg(windows)]
impl Drop for Com {
    fn drop(&mut self) { unsafe { windows::Win32::System::Com::CoUninitialize() } }
}

/// The level of this process's own Windows audio sessions, as the user hears them.
#[cfg(windows)]
fn output_peak() -> impl Fn() -> f32 {
    use windows::{core::Interface, Win32::{Media::Audio::{*, Endpoints::IAudioMeterInformation}, System::Com::*}};
    let sessions: IAudioSessionManager2 = unsafe {
        let devices: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL).unwrap();
        devices.GetDefaultAudioEndpoint(eRender, eConsole).unwrap().Activate(CLSCTX_ALL, None).unwrap()
    };
    move || {
        let mut peak = 0.0_f32;
        unsafe {
            let items = sessions.GetSessionEnumerator().unwrap();
            for index in 0..items.GetCount().unwrap() {
                let Ok(item) = items.GetSession(index) else { continue };
                let Ok(control) = item.cast::<IAudioSessionControl2>() else { continue };
                if control.GetProcessId().ok() == Some(std::process::id()) {
                    let meter = item.cast::<IAudioMeterInformation>().unwrap();
                    peak = peak.max(meter.GetPeakValue().unwrap_or_default());
                }
            }
        }
        peak
    }
}

// Use a dedicated, receive-only process. An incoming RTP counter alone cannot
// tell us if the native renderer is still feeding Windows.
#[cfg(windows)]
#[test]
#[ignore = "requires loopback.ps1 -Media ptt -OutputRecovery and a Windows output endpoint"]
fn room_output_recovery() {
    let _com = Com::new();
    let peak = output_peak();
    // Re-enter immediately after a clean close, reusing the process-wide ADM.
    for join in 1..=2 {
        check_join(&peak, join);
    }
}

/// Push-to-talk with the real engine, microphone and speakers. The synthetic
/// duplex test has no audio device, so it cannot see a key press reopen the
/// microphone and starve the renderer while other people are speaking.
#[cfg(windows)]
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
#[ignore = "requires loopback.ps1 -Media ptt -DevicePtt, a microphone and a Windows output endpoint"]
async fn room_ptt_keeps_other_voices_playing() {
    use std::time::Instant;
    const PRESSES: usize = 10;
    // Same native ADM policy as main, before creating any peer connections.
    webrtc_sys::audio_track::ffi::configure_native_microphone(100, true);

    // Never monitor the test microphone through the speakers: it could mask
    // a gap in the peer's signal. Mute events arrive even without subscribing.
    let mut options = RoomOptions::default();
    options.auto_subscribe = false;
    let (peer, mut peer_events) = connect_with_options("JUBBIO_TEST_SUBSCRIBE_TOKEN", options).await;
    let source = NativeAudioSource::new(AudioSourceOptions::default(), 48000, 1, 0);
    let voice = LocalAudioTrack::create_audio_track("peer", RtcAudioSource::Native(source.clone()));
    assert!(publish_microphone(&peer, Some(&voice), 64_000).await);
    let feed = tokio::spawn(async move {
        // Quiet on purpose: this plays on the speakers of the test machine.
        let mut tone = AudioFrame::new(48000, 1, 480);
        for (i, sample) in tone.data.to_mut().iter_mut().enumerate() {
            *sample = (150. * (std::f64::consts::TAU * i as f64 / 96.).sin()) as i16;
        }
        let mut tick = tokio::time::interval(Duration::from_millis(10));
        loop {
            tick.tick().await;
            source.capture_frame(&tone).await.unwrap();
        }
    });
    let engine = Engine::start(Config {
        url: URL.into(), token: std::env::var("JUBBIO_TEST_PUBLISH_TOKEN").unwrap(),
        session: Arc::new(crate::bench::OfflineSession), guild: "qa".into(), channel: "qa".into(),
        muted: false, deaf: false, stage: false, speak: true, video: false, stream: false, encrypted: false,
        preview: false, show_own_screen: false, camera: None, screen: None,
        input_device: "default".into(), output_device: "default".into(),
        noise_suppression: true, auto_gain: false, input_sensitivity: 0.0, input_volume: 100.0,
        push_to_talk: true, audio_bitrate: None,
    });
    let incoming = tokio::time::timeout(Duration::from_secs(15), async {
        loop {
            let track = engine.immediate_audio.lock().unwrap().remote.values().next().cloned();
            if let Some(track) = track { return track; }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    }).await.expect("the engine did not subscribe to the peer");

    let mut heard = NativeAudioStream::new(incoming, 48000, 1);
    let audio = PlatformAudio::new().unwrap();
    let _com = Com::new();
    let peak = output_peak();
    // Wait for actual output, not just subscription or an initialized device.
    const MIN_PEAK: f32 = 0.0005;
    tokio::time::timeout(Duration::from_secs(8), async {
        let mut audible = 0;
        while audible < 30 {
            heard.next().await.expect("peer stream ended during warm-up");
            audible = if peak() > MIN_PEAK { audible + 1 } else { 0 };
        }
    }).await.expect("no sustained signal from the peer on the Windows output");
    assert!(engine.updates.borrow().error.is_none(), "microphone unavailable: {:?}", engine.updates.borrow().error);
    let mic = engine.immediate_audio.lock().unwrap().mic.clone().expect("local microphone missing");
    assert!(!mic.enabled(), "microphone track live before the first press");
    while peer_events.try_recv().is_ok() {}

    // Keep both clocks across edges. Resetting them on key-down would hide
    // precisely the interruption caused by a slow microphone activation.
    let mut sample = tokio::time::interval(Duration::from_millis(4));
    sample.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
    let mut last_frame = Instant::now();
    let mut last_signal = last_frame;
    let mut worst_frame = Duration::ZERO;
    let mut worst_silence = Duration::ZERO;
    for press in 1..=PRESSES {
        for held in [true, false] {
            engine.send(Command::PushToTalk(held));
            if !held { assert!(!mic.enabled(), "release {press} did not gate the track immediately"); }
            let until = Instant::now() + Duration::from_millis(600);
            while Instant::now() < until {
                tokio::select! {
                    frame = heard.next() => {
                        frame.expect("peer stream ended during PTT");
                        let now = Instant::now();
                        worst_frame = worst_frame.max(now - last_frame);
                        last_frame = now;
                    }
                    _ = sample.tick() => {
                        let level = peak();
                        let now = Instant::now();
                        if level > MIN_PEAK { last_signal = now; }
                        worst_silence = worst_silence.max(now - last_signal);
                    }
                }
            }
            worst_frame = worst_frame.max(last_frame.elapsed());
            assert_eq!(mic.enabled(), held, "local track on cycle {press}, held={held}");
            assert!(audio.is_recording_initialized(), "capture stopped on cycle {press}, held={held}");
            let mut observed = Vec::new();
            while let Ok(event) = peer_events.try_recv() {
                match event {
                    RoomEvent::TrackUnmuted { .. } => observed.push(true),
                    RoomEvent::TrackMuted { .. } => observed.push(false),
                    _ => {}
                }
            }
            assert_eq!(observed, [held], "peer mute events on cycle {press}, held={held}");
        }
    }
    let mut updates = engine.updates.clone();
    drop(engine);
    tokio::time::timeout(Duration::from_secs(5), updates.wait_for(|s| s.phase == Phase::Closed))
        .await.expect("engine shutdown timed out").expect("engine stopped without closing");
    assert!(!audio.is_recording_initialized(), "microphone still open after disconnect");
    feed.abort();
    let _ = feed.await;
    peer.close().await.unwrap();

    eprintln!("PTT: {PRESSES} press/release cycles, longest frame gap {worst_frame:?}, Windows silence {worst_silence:?}");
    const MAX_GAP: Duration = Duration::from_millis(25);
    assert!(worst_frame <= MAX_GAP && worst_silence <= MAX_GAP, "key edges interrupted incoming audio");
}

#[cfg(windows)]
fn check_join(peak: &impl Fn() -> f32, join: u8) {
    let mut sounds = crate::voice::sounds::RoomSounds::default();
    let mut effects = Vec::new();
    let mut first_roster = None;
    let mut wait_for_signal = |updates: &mut watch::Receiver<Snapshot>| {
        let start = std::time::Instant::now();
        let mut consecutive = 0;
        while start.elapsed() < Duration::from_secs(6) {
            if updates.has_changed().unwrap() {
                let state = updates.borrow_and_update();
                if state.phase == Phase::Connected && first_roster.is_none() {
                    first_roster = Some((state.quality.len(), state.mics.len(), state.quality.contains_key(&state.identity)));
                }
                effects.extend(sounds.observe(state.phase, state.quality.keys().cloned().collect(), state.media.clone(), true));
            }
            if first_roster.is_none() {
                std::thread::sleep(Duration::from_millis(1));
                continue;
            }
            if peak() > 0.0001 { consecutive += 1; } else { consecutive = 0; }
            if consecutive == 5 { return start.elapsed(); }
            std::thread::sleep(Duration::from_millis(40));
        }
        panic!("no sustained signal in the test process's Windows audio session");
    };
    let engine = Engine::start(Config {
        url: URL.into(), token: std::env::var("JUBBIO_TEST_LISTENER_TOKEN").unwrap(),
        session: Arc::new(crate::bench::OfflineSession), guild: "qa".into(), channel: "qa".into(),
        muted: true, deaf: false, stage: false, speak: false, video: false, stream: false, encrypted: false,
        preview: false, show_own_screen: false, camera: None, screen: None,
        input_device: "default".into(), output_device: "default".into(),
        noise_suppression: false, auto_gain: false, input_sensitivity: 0.0, input_volume: 100.0,
        push_to_talk: false, audio_bitrate: None,
    });
    let mut updates = engine.updates.clone();
    eprintln!("join {join} initial output after {:?}", wait_for_signal(&mut updates));
    let audio = PlatformAudio::new().unwrap();
    assert!(audio.is_playout_initialized());
    if join == 1 {
        engine.send(Command::Audio { muted: true, deaf: true });
        std::thread::sleep(Duration::from_millis(350));
        assert_eq!(peak(), 0.0, "deafened listener still audible");
        engine.send(Command::Audio { muted: true, deaf: false });
        eprintln!("undeafened after {:?}", wait_for_signal(&mut updates));
    } else {
        for attempt in 1..=2 {
            audio.stop_playout().unwrap();
            std::thread::sleep(Duration::from_millis(350));
            assert_eq!(peak(), 0.0, "the output fault was not reproduced");
            assert!(!audio.is_playout_initialized());
            // The second stop leaves the device uninitialized without any log callback.
            if attempt == 1 {
                output_recovery::on_rtc_message("Playout error: rendering thread has ended pre-maturely");
            }
            eprintln!("restored output {attempt} after {:?}", wait_for_signal(&mut updates));
            assert!(audio.is_playout_initialized());
        }
    }
    assert!(updates.borrow().phase == Phase::Connected);
    assert_eq!(updates.borrow().reconnect_generation, 0);
    drop(audio);
    eprintln!("initial roster={first_roster:?} sound effects={effects:?}");
    assert_eq!(first_roster, Some((3, 2, true)));
    assert_eq!(effects, [crate::voice::sounds::Effect::Join]);
    drop(engine);
    for _ in 0..100 {
        if updates.borrow().phase == Phase::Closed { return; }
        std::thread::sleep(Duration::from_millis(50));
    }
    panic!("listener failed to shut down");
}
const FREQUENCIES: [f64; 3] = [400.0, 2000.0, 6000.0];

async fn connect(variable: &str) -> (Room, mpsc::UnboundedReceiver<RoomEvent>) {
    connect_with_options(variable, RoomOptions::default()).await
}

async fn connect_with_options(variable: &str, options: RoomOptions) -> (Room, mpsc::UnboundedReceiver<RoomEvent>) {
    let token = std::env::var(variable).expect("supply a local test room token");
    tokio::time::timeout(
        Duration::from_secs(15),
        Room::connect(URL, &token, options),
    )
    .await
    .expect("local room connection timed out")
    .expect("connect to local room")
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
#[ignore = "requires tools/gpu-share/loopback.ps1 -Media ptt"]
async fn room_ptt_duplex() {
    run_duplex(false).await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
#[ignore = "requires tools/gpu-share/loopback.ps1 -Media ptt -IceCheck"]
async fn room_ice_ports() {
    // Exercise a rejected join, then a resume, close and fresh join without
    // exiting the process. The parent observes sockets at each checkpoint.
    let mut options = RoomOptions::default();
    options.join_retries = 0;
    assert!(Room::connect(URL, "invalid", options).await.is_err());
    ice_checkpoint("rejected");
    run_duplex(true).await;
    ice_checkpoint("closed");
    run_duplex(false).await;
    ice_checkpoint("rejoined-closed");
}

fn ice_checkpoint(stage: &str) {
    println!("ICE checkpoint {stage}");
    std::io::Write::flush(&mut std::io::stdout()).unwrap();
    let mut line = String::new();
    std::io::stdin().read_line(&mut line).unwrap();
    assert_eq!(line.trim(), "continue", "missing loopback monitor");
}

async fn run_duplex(check_ice: bool) {
    async fn subscribe(events: &mut mpsc::UnboundedReceiver<RoomEvent>) -> RtcAudioTrack {
        loop {
            if let RoomEvent::TrackSubscribed {
                track: RemoteTrack::Audio(track),
                ..
            } = events.recv().await.unwrap()
            {
                return track.rtc_track();
            }
        }
    }
    let (local, mut local_events) = connect("JUBBIO_TEST_PUBLISH_TOKEN").await;
    let (peer, mut peer_events) = connect("JUBBIO_TEST_SUBSCRIBE_TOKEN").await;
    if check_ice {
        local.simulate_scenario(livekit::SimulateScenario::SignalReconnect).await.unwrap();
        tokio::time::timeout(Duration::from_secs(25), async {
            while let Some(event) = local_events.recv().await {
                if matches!(event, RoomEvent::Reconnected) { return; }
            }
            panic!("room closed while reconnecting");
        }).await.expect("signal reconnect timed out");
        ice_checkpoint("resumed");
    }
    let source = || NativeAudioSource::new(AudioSourceOptions::default(), 48000, 1, 0);
    let (talk, continuous) = (source(), source());
    let mic = LocalAudioTrack::create_audio_track("ptt", RtcAudioSource::Native(talk.clone()));
    let other = LocalAudioTrack::create_audio_track("peer", RtcAudioSource::Native(continuous.clone()));
    mic.mute();
    assert!(publish_microphone(&local, Some(&mic), 64_000).await);
    assert!(publish_microphone(&peer, Some(&other), 64_000).await);
    let (incoming, outbound) = tokio::time::timeout(Duration::from_secs(10), async {
        tokio::join!(subscribe(&mut local_events), subscribe(&mut peer_events))
    })
    .await
    .unwrap();
    let mut heard = NativeAudioStream::new(incoming.clone(), 48000, 1);
    let mut sent = NativeAudioStream::new(outbound, 48000, 1);
    let mut gates = ImmediateAudio {
        mic: Some(mic.rtc_track()),
        ..Default::default()
    };
    gates.remote.insert("peer".into(), incoming);
    let feed = tokio::spawn(async move {
        let mut tone = AudioFrame::new(48000, 1, 480);
        for (i, sample) in tone.data.to_mut().iter_mut().enumerate() {
            *sample = (5000. * (std::f64::consts::TAU * i as f64 / 48.).sin()) as i16;
        }
        let mut tick = tokio::time::interval(Duration::from_millis(10));
        loop {
            tick.tick().await;
            continuous.capture_frame(&tone).await.unwrap();
            talk.capture_frame(&tone).await.unwrap();
        }
    });
    // Subscription can precede media. Press PTT during actual incoming speech.
    tokio::time::timeout(Duration::from_secs(5), async {
        while !heard.next().await.unwrap().data.iter().any(|s| s.unsigned_abs() > 500) {}
    })
    .await
    .expect("peer did not start speaking");
    println!("PTT peer audible");
    std::io::Write::flush(&mut std::io::stdout()).unwrap();
    if check_ice && std::env::var_os("JUBBIO_TEST_ICE_SOAK").is_some() {
        // Cross WebRTC's real five-minute retry boundary with media flowing.
        // Drain both streams, checking incoming audio every second throughout.
        let end = tokio::time::Instant::now() + Duration::from_secs(315);
        let mut frames = 0;
        while tokio::time::Instant::now() < end {
            tokio::time::timeout(Duration::from_secs(1), async {
                loop {
                    tokio::select! {
                        frame = heard.next() => {
                            if frame.unwrap().data.iter().any(|s| s.unsigned_abs() > 500) { break; }
                        }
                        frame = sent.next() => { frame.unwrap(); }
                    }
                }
            }).await.expect("incoming audio stopped");
            frames += 1;
        }
        assert!(frames >= 315 * 95, "only {frames} audible frames");
        println!("ICE steady audio frames={frames}");
        ice_checkpoint("steady");
    }
    // Drain both receivers through each toggle. Allow the outbound jitter
    // buffer to drain, but count incoming gaps even at the exact key edge.
    let mut gap = 0;
    let mut longest = 0;
    let mut frames = 0;
    // Keep both publishers active during longer UI scroll measurements.
    let cycles = std::env::var("JUBBIO_TEST_PTT_CYCLES")
        .map(|value| value.parse::<usize>().expect("invalid PTT cycle count"))
        .unwrap_or(6);
    assert!((6..=60).contains(&cycles));
    for step in 0..=cycles * 2 {
        let held = step % 2 == 1;
        gates.ptt_held = held;
        gates.apply_ptt(&mic, true);
        assert_eq!(mic.is_enabled(), held);
        assert!(gates.remote["peer"].enabled());
        let start = tokio::time::Instant::now();
        let end = start + Duration::from_millis(500);
        let mut audible = 0;
        let before = frames;
        loop {
            tokio::select! {
                _ = tokio::time::sleep_until(end) => break,
                frame = heard.next() => {
                    let frame = frame.unwrap();
                    if step == 0 { continue; }
                    frames += 1;
                    if frame.data.iter().any(|s| s.unsigned_abs() > 500) {
                        gap = 0;
                    } else {
                        gap += 1;
                        longest = longest.max(gap);
                    }
                }
                frame = sent.next() => {
                    let frame = frame.unwrap();
                    if start.elapsed() >= Duration::from_millis(250)
                        && frame.data.iter().any(|s| s.unsigned_abs() > 500) {
                        audible += 1;
                    }
                }
            }
        }
        if step > 0 {
            assert!(frames - before >= 40, "incoming audio stalled on transition {step}");
        }
        if held {
            assert!(audible >= 10, "no outbound speech on press {step}");
        } else {
            assert_eq!(audible, 0, "microphone still transmitting after release {step}");
        }
    }
    eprintln!(
        "PTT cycles={cycles} incoming_frames={frames} longest_silent_ms={}",
        longest * 10
    );
    assert!(frames >= 95 * cycles && longest <= 2);
    feed.abort();
    let _ = feed.await;

    // No gateway is present on loopback. Verify that the real disconnect event
    // produces the same membership transition used by the GPUI roster tests.
    let user = peer.local_participant().identity().to_string();
    let sid = peer.local_participant().sid().to_string();
    let (state, _) = watch::channel(Snapshot::default());
    sync_participants(&local, &state);
    assert_eq!(state.borrow().remote_members[&user].sid, sid);
    assert!(state.borrow().mics.contains_key(&user));
    peer.close().await.unwrap();
    tokio::time::timeout(Duration::from_secs(5), async {
        while let Some(event) = local_events.recv().await {
            if matches!(event, RoomEvent::ParticipantDisconnected(p) if p.sid().to_string() == sid) {
                sync_participants(&local, &state);
                return;
            }
        }
        panic!("local room closed before peer departure");
    }).await.expect("missing LiveKit participant departure");
    assert!(!state.borrow().remote_members.contains_key(&user));
    assert!(!state.borrow().mics.contains_key(&user));
    local.close().await.unwrap();
}

#[tokio::test]
#[ignore = "requires local LiveKit server and a separate receiver process"]
async fn room_audio_sender() {
    let hardware = std::env::var_os("JUBBIO_TEST_DEVICE_MIC").is_some();
    webrtc_sys::audio_track::ffi::configure_native_microphone(100, true);
    if hardware {
        webrtc_sys::audio_track::enable_microphone_noise_measurement();
    }
    let _logs = webrtc_sys::webrtc::ffi::new_log_sink(|msg, _| {
        if msg.contains("Jubbio:")
            || msg.contains("DMO")
            || msg.contains("AEC with recording")
            || msg.contains("SetRecordingSampleRate")
            || msg.contains("Capture device index:")
        {
            eprint!("{msg}");
        }
    });
    let audio = hardware.then(|| PlatformAudio::new().unwrap());
    let mut synthetic = None;
    let source = if let Some(audio) = &audio {
        apply_devices(audio, super::super::prefs::DEFAULT, super::super::prefs::DEFAULT).unwrap();
        audio.stop_recording().unwrap();
        audio
            .configure_audio_processing(AudioProcessingOptions {
                echo_cancellation: false,
                noise_suppression: false,
                auto_gain_control: false,
                prefer_hardware_processing: false,
            })
            .unwrap();
        audio.rtc_source()
    } else {
        let source = NativeAudioSource::new(AudioSourceOptions::default(), 48000, 1, 100);
        synthetic = Some(source.clone());
        RtcAudioSource::Native(source)
    };
    let (room, _events) = connect("JUBBIO_TEST_PUBLISH_TOKEN").await;
    let mic = LocalAudioTrack::create_audio_track("microphone", source);
    mic.mute();
    assert!(publish_microphone(&room, Some(&mic), 64_000).await);
    if let Some(audio) = &audio {
        use livekit::rtc_engine::lk_runtime::LkRuntime;
        use livekit::webrtc::peer_connection_factory::native::PeerConnectionFactoryExt;
        assert!(!LkRuntime::instance().pc_factory().builtin_aec_is_available());
        start_capture(audio).await.unwrap();
    }
    mic.enable();
    mic.unmute();
    if let Some(source) = synthetic {
        // All frequencies have an integer number of periods per 10 ms frame.
        let mut frame = AudioFrame::new(48000, 1, 480);
        for (i, sample) in frame.data.to_mut().iter_mut().enumerate() {
            *sample = FREQUENCIES
                .iter()
                .map(|f| 3000.0 * (std::f64::consts::TAU * f * i as f64 / 48000.0).sin())
                .sum::<f64>() as i16;
        }
        let mut tick = tokio::time::interval(Duration::from_millis(10));
        for _ in 0..700 {
            tick.tick().await;
            source.capture_frame(&frame).await.unwrap();
        }
    } else {
        use webrtc_sys::audio_track::microphone_noise_stats;
        tokio::time::sleep(Duration::from_secs(1)).await;
        let before = microphone_noise_stats();
        tokio::time::sleep(Duration::from_secs(4)).await;
        let after = microphone_noise_stats();
        let frames = after.processed - before.processed;
        assert!(
            frames >= 350,
            "microphone delivered only {frames} ten-millisecond frames in four seconds"
        );
        let dbfs = |energy: u64| 10.0 * (energy as f64 / (frames * 480) as f64 / 32768.0_f64.powi(2)).log10();
        eprintln!(
            "Device RMS before/after filter {:.1}/{:.1} dBFS, {frames} frames",
            dbfs(after.input_energy - before.input_energy),
            dbfs(after.output_energy - before.output_energy)
        );
        tokio::time::sleep(Duration::from_secs(2)).await;
    }
    mic.mute();
    if let Some(audio) = audio {
        audio.stop_recording().unwrap();
    }
    room.close().await.unwrap();
}

#[tokio::test]
#[ignore = "requires local LiveKit server and a separate sender process"]
async fn room_audio_receiver() {
    let hardware = std::env::var_os("JUBBIO_TEST_DEVICE_MIC").is_some();
    let (room, mut events) = connect("JUBBIO_TEST_SUBSCRIBE_TOKEN").await;
    // A real conversation also creates an incoming audio channel on the publisher.
    let return_source = NativeAudioSource::new(AudioSourceOptions::default(), 48000, 1, 100);
    let return_track = LocalAudioTrack::create_audio_track("peer-microphone", RtcAudioSource::Native(return_source));
    assert!(publish_microphone(&room, Some(&return_track), 64_000).await);
    tokio::time::timeout(Duration::from_secs(25), async {
        let track = loop {
            if let RoomEvent::TrackSubscribed {
                track: RemoteTrack::Audio(track),
                publication,
                ..
            } = events.recv().await.expect("room closed")
            {
                assert_eq!(publication.source(), TrackSource::Microphone);
                break track;
            }
        };
        let mut stream = NativeAudioStream::new(track.rtc_track(), 48000, 1);
        let mut amplitudes = [0.0; 3];
        let mut power = 0.0;
        for index in 0..300 {
            let frame = stream.next().await.expect("received audio");
            if index < 100 {
                continue;
            } // Decoder and jitter buffer warm-up.
            let samples = frame.data.as_ref();
            assert_eq!(samples.len(), 480);
            for (band, hz) in FREQUENCIES.iter().enumerate() {
                let (mut re, mut im) = (0.0, 0.0);
                for (i, &sample) in samples.iter().enumerate() {
                    let (s, c) = (std::f64::consts::TAU * hz * i as f64 / 48000.0).sin_cos();
                    re += f64::from(sample) * c;
                    im += f64::from(sample) * s;
                }
                amplitudes[band] += 2.0 * re.hypot(im) / 480.0 / 200.0;
            }
            power += samples.iter().map(|&v| f64::from(v).powi(2)).sum::<f64>() / 480.0 / 200.0;
        }
        eprintln!(
            "Remote decoded RMS {:.1} dBFS, band amplitudes {amplitudes:.0?}",
            10.0 * (power / 32768.0_f64.powi(2)).log10()
        );
        assert!(power > 0.0, "receiver decoded only silence");
        if !hardware {
            for amplitude in amplitudes {
                assert!(
                    (1800.0..4200.0).contains(&amplitude),
                    "unexpected attenuation or gain: {amplitude}"
                );
            }
        }
    })
    .await
    .expect("remote audio timeout");
    room.close().await.unwrap();
}
