//! Two real local LiveKit participants. Input is generated in process.
//! Neither the microphone nor the system audio capture device is opened.
use super::*;
use livekit::webrtc::{
    audio_frame::AudioFrame,
    audio_source::{native::NativeAudioSource, AudioSourceOptions, RtcAudioSource},
    audio_stream::native::NativeAudioStream,
    video_frame::{I420Buffer, VideoFrame, VideoRotation},
    video_source::{native::NativeVideoSource, RtcVideoSource, VideoResolution},
};
use std::sync::Mutex;
#[path = "network_loopback.rs"]
mod network;

fn tone(hz: usize, sample: usize) -> f64 {
    (std::f64::consts::TAU * (hz * sample) as f64 / 48_000.).sin()
}

// All sine waves make an integral number of cycles per 10 ms. The left
// and right pilots detect accidental downmix even if the sink asks for stereo.
fn sound(channels: u32, marker: usize) -> AudioFrame<'static> {
    let mut block = AudioFrame::new(48_000, channels, 480);
    for (n, sample) in block.data.to_mut().iter_mut().enumerate() {
        let i = n / channels as usize;
        let hz = if channels == 1 {
            600
        } else if n % 2 == 0 {
            400
        } else {
            900
        };
        *sample = (2200. * tone(hz, i) + 850. * tone(6100, i) + 3500. * tone(marker, i)) as i16;
    }
    block
}

fn amplitude(pcm: &[i16], stride: usize, hz: usize) -> f64 {
    let (mut x, mut y) = (0., 0.);
    for (i, &s) in pcm.iter().step_by(stride).enumerate() {
        let (sin, cos) = (std::f64::consts::TAU * (hz * i) as f64 / 48_000.).sin_cos();
        x += s as f64 * cos;
        y += s as f64 * sin;
    }
    2. * x.hypot(y) / 480.
}

fn percentile(samples: &mut [u128], p: usize) -> u128 {
    samples.sort_unstable();
    samples[samples.len() * p / 100]
}

const PILOTS: [usize; 4] = [1500, 2300, 3100, 3900];
type Marker = Arc<Mutex<[Option<Instant>; PILOTS.len()]>>;

pub(in crate::voice::engine) async fn synthetic_desktop(room: &Room) -> Option<ScreenAudio> {
    let source = desktop_source();
    let track = LocalAudioTrack::create_audio_track("desktop", RtcAudioSource::Native(source.clone()));
    let budget = desktop_budget::DesktopBudget::new(track.clone());
    let publication = room.local_participant().publish_track(LocalTrack::Audio(track), desktop_options()).await.ok()?;
    Some(ScreenAudio {
        sid: publication.sid(),
        budget,
        _capture: Box::new(()),
        pump: tokio::spawn(produce(source, 2, Arc::new(Mutex::new([None; PILOTS.len()])))),
    })
}

async fn produce(source: NativeAudioSource, channels: u32, sent: Marker) {
    let steady = sound(channels, 0);
    let blocks = PILOTS.map(|hz| sound(channels, hz));
    let mut guard = crate::voice::desktop_audio::FeedbackGuard::default();
    let mut output = AudioFrame::new(48_000, channels, 480);
    let mut tick = tokio::time::interval(Duration::from_millis(10));
    tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Burst);
    for i in 0..3600 {
        tick.tick().await;
        let n = (i / 40) % PILOTS.len();
        if i % 40 == 0 {
            sent.lock().unwrap()[n] = Some(Instant::now());
        }
        let frame = if i % 40 < 6 { &blocks[n] } else { &steady };
        if channels == 2 {
            output.data.to_mut().copy_from_slice(&frame.data);
            guard.process(output.data.to_mut());
            assert!(output.data == frame.data, "steady desktop audio triggered the feedback guard");
            source.capture_frame(&output).await.unwrap();
        } else {
            source.capture_frame(frame).await.unwrap();
        }
    }
}

async fn listen(mut stream: NativeAudioStream, channels: usize, sent: Marker, start: Instant) {
    let mut silent = 0;
    let mut clipped = 0;
    let mut samples = 0;
    let mut gap = Vec::new();
    let mut age = Vec::new();
    let mut last = None;
    let mut last_mark = None;
    let mut own = 0.;
    let mut leak = 0.;
    let mut high = 0.;
    loop {
        let block = stream.next().await.expect("audio ended");
        let now = Instant::now();
        if now < start {
            continue;
        }
        if now >= start + Duration::from_secs(5) {
            break;
        }
        let pcm = block.data.as_ref();
        assert_eq!(pcm.len(), 480 * channels);
        if let Some(previous) = last {
            gap.push(now.duration_since(previous).as_millis());
        }
        last = Some(now);
        samples += 1;
        if pcm.iter().all(|s| s.unsigned_abs() < 80) {
            silent += 1;
        }
        if pcm.iter().any(|s| s.unsigned_abs() >= 32760) {
            clipped += 1;
        }
        high += amplitude(pcm, channels, 6100);
        if channels == 2 {
            own += (amplitude(pcm, 2, 400) + amplitude(&pcm[1..], 2, 900)) / 2.;
            leak += (amplitude(pcm, 2, 900) + amplitude(&pcm[1..], 2, 400)) / 2.;
        } else {
            own += amplitude(pcm, 1, 600);
        }
        if let Some(n) = PILOTS.iter().position(|&hz| amplitude(pcm, channels, hz) > 1300.) {
            let t = sent.lock().unwrap()[n];
            if t != last_mark {
                if let Some(t) = t {
                    age.push(now.saturating_duration_since(t).as_millis());
                }
                last_mark = t;
            }
        }
    }
    assert!(samples > 1 && !age.is_empty());
    let mark_count = age.len();
    let ratio = leak / own.max(1.);
    let median = percentile(&mut age, 50);
    eprintln!(
        "AUDIO {channels}ch n={samples} silence={silent} clip={clipped} pilot={:.0} high={:.0} cross={ratio:.3} marks={mark_count} age={median}/{}ms gap95={}ms max={}ms",
        own / samples as f64, high / samples as f64, percentile(&mut age, 95), percentile(&mut gap, 95), gap.last().unwrap()
    );
    // An unused MF encoder used to leave the microphone ~250 ms behind
    // even on localhost with no packet loss and no silent blocks.
    assert!(median < 150, "persistent audio backlog on local loopback");
    assert!(samples >= 450 && silent < 10 && clipped == 0 && mark_count >= 9);
    assert!(ratio < 0.08 && own / samples as f64 > 1650. && high / samples as f64 > 500.);
}

struct TestVideo {
    gpu_track: Option<LocalVideoTrack>,
    drawn: Arc<Mutex<[Option<Instant>; 1024]>>,
    _pattern: Option<Pattern>,
    capture: Option<Capture>,
    producer: Option<tokio::task::JoinHandle<()>>,
}

impl TestVideo {
    async fn start(room: &Room, mode: &str, limits: VideoLimits, window: Option<Pattern>) -> Self {
        let VideoLimits {
            width,
            height,
            fps,
            bitrate,
        } = limits;
        if mode == "gpu" {
            let pattern = window.expect("test window");
            let (capture, track, _) = publish_gpu_screen(room, &pattern.source, limits)
                .await
                .expect("GPU publish");
            capture.preview_mode(true, false);
            return Self {
                gpu_track: Some(track),
                drawn: pattern.drawn.clone(),
                _pattern: Some(pattern),
                capture: Some(capture),
                producer: None,
            };
        }
        let source = NativeVideoSource::new(VideoResolution { width, height }, true);
        let local = LocalVideoTrack::create_video_track("screen", RtcVideoSource::Native(source.clone()));
        let mut opts = video_options(true, limits, 1, optimal_codec());
        opts.simulcast = mode == "simulcast";
        let low = if height == 1080 { 720 } else { 360 };
        opts.simulcast_layers = Some(if opts.simulcast {
            vec![livekit::options::VideoPreset::new(
                low * 16 / 9,
                low,
                u64::from(bitrate) * 1000 * u64::from(low).pow(2) / u64::from(height).pow(2),
                fps as f64,
            )]
        } else {
            vec![]
        });
        room.local_participant()
            .publish_track(LocalTrack::Video(local), opts)
            .await
            .unwrap();
        let drawn = Arc::new(Mutex::new([None; 1024]));
        let stamps = drawn.clone();
        let producer = tokio::spawn(async move {
            let mut interval = tokio::time::interval(Duration::from_secs_f64(1. / fps as f64));
            interval.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
            let w = width as usize;
            let h = height as usize;
            for i in 0usize..1800 {
                interval.tick().await;
                let mut buf = I420Buffer::new_black(width, height);
                let stride = buf.strides().0 as usize;
                let (y, _, _) = buf.data_mut();
                for row in y.chunks_exact_mut(stride).take(h) {
                    row[w / 3 + (i * 9) % (w / 3)..w].fill(225);
                }
                for row in y[stride * (h / 8)..stride * (h / 4)].chunks_exact_mut(stride) {
                    for bit in 0..10 {
                        row[bit * w / 10..(bit + 1) * w / 10].fill(if i & (1 << bit) == 0 { 16 } else { 235 });
                    }
                }
                stamps.lock().unwrap()[i % 1024] = Some(Instant::now());
                source.capture_frame(&VideoFrame::new(VideoRotation::VideoRotation0, buf));
            }
        });
        Self {
            gpu_track: None,
            drawn,
            _pattern: None,
            capture: None,
            producer: Some(producer),
        }
    }

    async fn measure(
        &self,
        mut stream: NativeVideoStream,
        start: Instant,
        mode: &str,
        limits: VideoLimits,
        seconds: usize,
        restored: Option<Instant>,
    ) {
        let mut ages = Vec::new();
        let motion = std::env::var_os("JUBBIO_TEST_MOTION").is_some();
        let mut errors = (0u64, 0u64);
        let mut gaps = Vec::new();
        let mut previous = None;
        let mut last_id = None;
        let mut frames = 0;
        let mut wrong = 0;
        let mut heights = std::collections::BTreeMap::new();
        let mut last_height = 0;
        let mut first_fresh = None;
        let mut first_full = None;
        let deadline = start + Duration::from_secs(seconds as u64);
        loop {
            let Ok(next) = tokio::time::timeout_at(deadline.into(), stream.next()).await else {
                break;
            };
            let frame = next.expect("video ended");
            let now = Instant::now();
            if now < start {
                continue;
            }
            if now >= deadline {
                break;
            }
            let (h, w) = (frame.buffer.height(), frame.buffer.width());
            *heights.entry(h).or_insert(0usize) += 1;
            last_height = h;
            // Only the network fixture can switch through the screen ladder.
            // The full-size PSNR score below excludes lower resolutions.
            let fallback = mode == "network"
                && limits.height == 1080
                && matches!((w, h), (1600, 900) | (1280, 720) | (960, 540) | (640, 360));
            if (h != limits.height || w != limits.width) && !fallback {
                wrong += 1;
                continue;
            }
            frames += 1;
            let converted;
            let buf = if let Some(b) = frame.buffer.as_i420() {
                b
            } else {
                converted = frame.buffer.to_i420();
                &converted
            };
            let (y, _, _) = buf.data();
            let row = &y[buf.strides().0 as usize * (h as usize * 3 / 16)..];
            let mut id = 0usize;
            for bit in 0..10 {
                if row[(bit * 2 + 1) * w as usize / 20] > 128 {
                    id |= 1 << bit;
                }
            }
            if last_id == Some(id) {
                continue;
            }
            if let Some(t) = self.drawn.lock().unwrap()[id] {
                if motion && (w, h) == (1920, 1080) {
                    let offset = motion_offset(id);
                    for row in (280..1080).step_by(19) {
                        for col in (5..1920).step_by(23) {
                            let expected = 16 + (motion_gray(col + offset, row) * 219 + 127) / 255;
                            let actual = y[row * buf.strides().0 as usize + col];
                            errors.0 += u64::from(expected.abs_diff(u32::from(actual)).pow(2));
                            errors.1 += 1;
                        }
                    }
                }
                // Ignore queued pictures drawn during the outage, even if
                // they are delivered after the rate limit is lifted.
                if let Some(at) = restored.filter(|&at| t >= at) {
                    let elapsed = now.saturating_duration_since(at).as_millis();
                    first_fresh.get_or_insert(elapsed);
                    if h == limits.height && w == limits.width {
                        first_full.get_or_insert(elapsed);
                    }
                }
                ages.push(now.saturating_duration_since(t).as_millis());
                gaps.push(now.duration_since(previous.unwrap_or(start)).as_millis());
                previous = Some(now);
                last_id = Some(id);
            }
        }
        eprintln!("RES height_counts={heights:?} last={last_height}");
        if motion && errors.1 > 0 {
            let mse = errors.0 as f64 / errors.1 as f64;
            eprintln!("MOTION full_hd_y_psnr={:.2}dB", 10. * (255. * 255. / mse).log10());
        }
        if restored.is_some() {
            eprintln!("RECOVERY fresh_ms={first_fresh:?} full_ms={first_full:?}");
        }
        if mode == "network" && ages.is_empty() {
            eprintln!(
                "VIDEO network {}p{} fps=0 wrong={wrong} frozen_ms={}",
                limits.height,
                limits.fps,
                seconds * 1000
            );
            assert_eq!(wrong, 0);
            return;
        }
        assert!(!gaps.is_empty(), "no motion, {wrong} incorrect size frames");
        gaps.push(deadline.duration_since(previous.unwrap()).as_millis());
        eprintln!(
            "VIDEO {mode} {}p{} fps={:.1} unique={:.1} wrong={wrong} age={}/{}ms gap95={}ms max={}ms",
            limits.height,
            limits.fps,
            frames as f64 / seconds as f64,
            ages.len() as f64 / seconds as f64,
            percentile(&mut ages, 50),
            percentile(&mut ages, 95),
            percentile(&mut gaps, 95),
            gaps.last().unwrap()
        );
        assert_eq!(wrong, 0);
        if mode != "network" {
            assert!(ages.len() >= limits.fps as usize * 4);
        }
    }

    async fn stop(&mut self) {
        if let Some(task) = self.producer.take() {
            task.abort();
            let _ = task.await;
        }
        if let Some(mut capture) = self.capture.take() {
            capture.shutdown().await;
        }
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
#[ignore = "uses tools/gpu-share/loopback.ps1 with -Media"]
async fn media_livekit_loopback() {
    if std::env::var("JUBBIO_LOW_LATENCY_VIDEO").as_deref() == Ok("1") {
        livekit::webrtc::enable_zero_playout_delay().unwrap();
    }
    let mode = std::env::var("JUBBIO_TEST_MEDIA").unwrap();
    let h = std::env::var("JUBBIO_TEST_HEIGHT").unwrap().parse::<i64>().unwrap();
    let fps = std::env::var("JUBBIO_TEST_FPS").unwrap().parse::<i64>().unwrap();
    let bitrate = match (h, fps) {
        (720, 30) => 3000,
        (720, 60) => 3750,
        (1080, 30) => 5000,
        _ => 12_000,
    };
    let limits = VideoLimits::new(h * 16 / 9, h, fps, bitrate);
    let connect = |variable| async move {
        let mut opts = RoomOptions::default();
        opts.dynacast = true;
        Room::connect("ws://127.0.0.1:17880", &std::env::var(variable).unwrap(), opts)
            .await
            .unwrap()
    };
    let (receiver, mut rx) = connect("JUBBIO_TEST_SUBSCRIBE_TOKEN").await;
    let (sender, _events) = connect("JUBBIO_TEST_PUBLISH_TOKEN").await;
    // Share during an existing call. This also exercises audio recovery
    // after the initial GPU/encoder setup, before measuring steady state.
    let mut window = (mode == "gpu").then(|| Pattern::start(1920, 1080));
    let mut video = None;
    let mut mic = None;
    let mut producers = vec![];
    let mut markers = vec![];
    for channels in [1, 2] {
        if channels == 2 && mode != "audio" {
            let track = tokio::time::timeout(Duration::from_secs(10), async {
                loop {
                    if let RoomEvent::TrackSubscribed {
                        track: RemoteTrack::Audio(a),
                        ..
                    } = rx.recv().await.unwrap()
                    {
                        break a;
                    }
                }
            })
            .await
            .expect("microphone subscription timeout");
            mic = Some(NativeAudioStream::new(track.rtc_track(), 48000, 1));
            tokio::time::sleep(Duration::from_millis(1500)).await;
            video = Some(TestVideo::start(&sender, &mode, limits, window.take()).await);
        }
        let (source, options) = if channels == 1 {
            (
                NativeAudioSource::new(AudioSourceOptions::default(), 48000, 1, 0),
                microphone_options(64000),
            )
        } else {
            (desktop_source(), desktop_options())
        };
        let marker = Arc::new(Mutex::new([None; PILOTS.len()]));
        let local = LocalAudioTrack::create_audio_track(
            if channels == 1 { "mic" } else { "desktop" },
            RtcAudioSource::Native(source.clone()),
        );
        sender
            .local_participant()
            .publish_track(LocalTrack::Audio(local), options)
            .await
            .unwrap();
        producers.push(tokio::spawn(produce(source, channels, marker.clone())));
        markers.push(marker);
    }
    let mut desktop = None;
    let mut screen = None;
    tokio::time::timeout(Duration::from_secs(12), async {
        while mic.is_none() || desktop.is_none() || (video.is_some() && screen.is_none()) {
            if let RoomEvent::TrackSubscribed { track, publication, .. } = rx.recv().await.unwrap() {
                match track {
                    RemoteTrack::Audio(a) if publication.source() == TrackSource::Microphone => {
                        mic = Some(NativeAudioStream::new(a.rtc_track(), 48000, 1))
                    }
                    RemoteTrack::Audio(a) if publication.source() == TrackSource::ScreenshareAudio => {
                        desktop = Some(NativeAudioStream::new(a.rtc_track(), 48000, 2))
                    }
                    RemoteTrack::Video(v) => {
                        if publication.simulcasted() {
                            publication.set_video_quality(livekit::track::VideoQuality::High);
                        }
                        screen = Some(NativeVideoStream::new(v.rtc_track()));
                    }
                    _ => {}
                }
            }
        }
    })
    .await
    .expect("subscription timeout");
    let threads = std::env::var("JUBBIO_TEST_LOAD_THREADS")
        .ok()
        .map(|s| s.parse().unwrap())
        .unwrap_or(0);
    let load = Load::start(threads);
    let start = Instant::now() + Duration::from_millis(1500);
    let mic = tokio::spawn(listen(mic.unwrap(), 1, markers[0].clone(), start));
    let desktop = tokio::spawn(listen(desktop.unwrap(), 2, markers[1].clone(), start));
    tokio::time::timeout(Duration::from_secs(10), async {
        if let Some(stream) = screen {
            video.as_ref().unwrap().measure(stream, start, &mode, limits, 5, None).await;
        }
        mic.await.unwrap();
        desktop.await.unwrap();
    })
    .await
    .expect("media timeout");
    drop(load);
    for p in producers {
        p.abort();
        let _ = p.await;
    }
    let stats = sender.get_stats().await.unwrap();
    for stat in stats.publisher_stats {
        if let livekit::webrtc::stats::RtcStats::OutboundRtp(r) = stat {
            eprintln!(
                "RTP {} {}x{} {} frames, {} bytes, {}",
                r.stream.kind,
                r.outbound.frame_width,
                r.outbound.frame_height,
                r.outbound.frames_encoded,
                r.sent.bytes_sent,
                r.outbound.encoder_implementation
            );
        }
    }
    let stats = receiver.get_stats().await.unwrap();
    for stat in stats.subscriber_stats.into_iter().chain(stats.publisher_stats) {
        if let livekit::webrtc::stats::RtcStats::InboundRtp(r) = stat {
            if r.stream.kind == "audio" {
                eprintln!(
                    "RTP audio lost={} concealed={}/{} events={} buffer={:.1}ms",
                    r.received.packets_lost,
                    r.inbound.concealed_samples,
                    r.inbound.total_samples_received,
                    r.inbound.concealment_events,
                    1000. * r.inbound.jitter_buffer_delay / r.inbound.jitter_buffer_emitted_count.max(1) as f64
                );
            }
        }
    }
    if let Some(ref mut v) = video {
        v.stop().await;
    }
    sender.close().await.unwrap();
    receiver.close().await.unwrap();
}
