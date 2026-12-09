//! Run the two ignored probes in separate processes against a loopback LiveKit
//! server on port 17880 with distinct, locally issued tokens for the same room.
use super::*;
use livekit::webrtc::{
    audio_frame::AudioFrame,
    audio_source::{native::NativeAudioSource, AudioSourceOptions, RtcAudioSource},
    audio_stream::native::NativeAudioStream,
};

const URL: &str = "ws://127.0.0.1:17880";
const FREQUENCIES: [f64; 3] = [400.0, 2000.0, 6000.0];

async fn connect(variable: &str) -> (Room, mpsc::UnboundedReceiver<RoomEvent>) {
    let token = std::env::var(variable).expect("supply a local test room token");
    tokio::time::timeout(
        Duration::from_secs(15),
        Room::connect(URL, &token, RoomOptions::default()),
    )
    .await
    .expect("local room connection timed out")
    .expect("connect to local room")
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
