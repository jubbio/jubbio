//! The share thread owns the entire WGC/MF session. Only compressed access units
//! are published. A private raw track serves the local viewer and thumbnail reader.
use super::*;
use livekit::prelude::LocalVideoTrack;
use livekit::webrtc::video_frame::{EncodedFrameType, EncodedVideoCodec, EncodedVideoFrame};
use std::{ffi::c_void, ptr::NonNull, sync::atomic::AtomicU32};
#[path = "gpu_budget.rs"]
mod gpu_budget;

// Same safety bounds as VideoLimits. Use the actual submitted frame size
// below, including when a running share switches presets.
const MAX_PREVIEW_WIDTH: u32 = 3840;
const MAX_PREVIEW_HEIGHT: u32 = 2160;

#[repr(C)]
struct Input {
    width: u32,
    height: u32,
    fps: u32,
    bps: u32,
    key: u32,
    preview: u32,
    high: u32,
}

#[repr(C)]
#[derive(Default)]
struct Output {
    data: *const u8,
    thumbnail: *const u8,
    timestamp_us: i64,
    width: u32,
    height: u32,
    thumb_w: u32,
    thumb_h: u32,
    length: u32,
    key: u32,
    vendor: u32,
    rate_drops: u32,
    busy_drops: u32,
    encode_us: u32,
    thumb_stride: u32,
}

unsafe extern "C" {
    fn jubbio_share_open(id: u64, window: u32, handle: *mut *mut c_void) -> i32;
    fn jubbio_share_next(handle: *mut c_void, input: *const Input, output: *mut Output) -> i32;
    fn jubbio_share_recover(handle: *mut c_void, error: i32) -> i32;
    fn jubbio_share_close(handle: *mut c_void);
}

struct Session(NonNull<c_void>);

impl Drop for Session {
    fn drop(&mut self) {
        // Created, used and destroyed on the same worker, including on cancellation.
        unsafe { jubbio_share_close(self.0.as_ptr()) };
    }
}

#[derive(Default)]
pub(super) struct Control {
    budget: std::sync::Mutex<gpu_budget::VideoBudget>,
    protecting: AtomicBool,
    reserve_repairs: AtomicBool,
    smaller_key: AtomicBool,
    high: AtomicBool,
    adaptive_height: AtomicU32,
    relieve_audio: AtomicBool,
    pub preview: AtomicU32,
    pub request_key: AtomicBool,
    pub retry_raw: AtomicBool,
    pub sample: std::sync::Mutex<Option<EncoderSample>>,
    #[cfg(test)]
    pub reset: AtomicU32,
}

#[derive(Clone, Copy, Debug, serde::Serialize, serde::Deserialize)]
pub(crate) struct EncoderSample {
    pub vendor: u32,
    pub average_ms: f32,
    pub recent_drops: u32,
    pub seconds: f32,
    pub target_kbps: u32,
    pub ceiling_kbps: u32,
    // Transport the effective limitation on VideoStat, including WebRTC's reason.
    #[serde(skip)]
    pub limitation: Option<&'static str>,
}

#[derive(Default)]
struct Measurements {
    frames: u64,
    time_us: u64,
    max_us: u32,
    prior: (u32, u32),
    last_report: Option<Instant>,
}

impl Measurements {
    fn record(&mut self, frame: &Output, bps: u32, ceiling_kbps: u32, elapsed: &mut Instant, control: &Control) {
        self.frames += 1;
        self.time_us += u64::from(frame.encode_us);
        self.max_us = self.max_us.max(frame.encode_us);
        let period = elapsed.elapsed();
        if period < Duration::from_secs(2) {
            return;
        }
        let rate = frame.rate_drops.wrapping_sub(self.prior.0);
        let busy = frame.busy_drops.wrapping_sub(self.prior.1);
        let sample = EncoderSample {
            vendor: frame.vendor,
            average_ms: self.time_us as f32 / (self.frames as f32 * 1000.0),
            recent_drops: rate.saturating_add(busy),
            seconds: period.as_secs_f32(),
            target_kbps: bps / 1000,
            ceiling_kbps,
            limitation: if rate > 0 {
                // The local burst guard can engage even at the full channel
                // ceiling. Only WebRTC can report a bandwidth limitation.
                Some("bitrate")
            } else if busy > 0 {
                Some("encoder")
            } else {
                None
            },
        };
        *control.sample.lock().unwrap_or_else(|e| e.into_inner()) = Some(sample);
        if (sample.limitation.is_some() || self.max_us > 100_000)
            && self.last_report.is_none_or(|t| t.elapsed() >= Duration::from_secs(10))
        {
            self.last_report = Some(Instant::now());
            crate::diagnostics::record(&format!(
                "video: GPU {}p target={}kbps ceiling={}kbps encode_avg={}us max={}us replaced_bitrate={} replaced_encoder={}",
                frame.height,
                bps / 1000,
                ceiling_kbps,
                self.time_us / self.frames,
                self.max_us,
                rate,
                busy
            ));
        }
        *self = Self {
            prior: (frame.rate_drops, frame.busy_drops),
            last_report: self.last_report,
            ..Self::default()
        };
        *elapsed = Instant::now();
    }
}

fn budget(limits: VideoLimits, target: Option<u64>) -> u32 {
    let cap = u64::from(limits.bitrate) * 1000;
    target.unwrap_or(1_500_000).min(cap) as u32
}

// libwebrtc returns rate feedback via submitted frames. A single keyframe
// probe after a pause prevents a zero target from starving the sender.
#[derive(Default)]
struct Feedback {
    target: Option<u64>,
    paused: Option<Instant>,
    probing: bool,
}

impl Feedback {
    fn next(&mut self, limits: VideoLimits, rate: Option<u64>, now: Instant) -> (u32, bool) {
        if let Some(bps) = rate {
            self.target = rate;
            if bps == 0 {
                self.paused.get_or_insert(now);
            } else {
                self.paused = None;
                self.probing = false;
            }
        }
        let start = !self.probing
            && self
                .paused
                .is_some_and(|t| now.duration_since(t) >= Duration::from_secs(1));
        self.probing |= start;
        // Retain the allowance across asynchronous encoder events.
        (
            budget(limits, if self.probing { Some(64_000) } else { self.target }),
            start,
        )
    }

    fn sent(&mut self, now: Instant) {
        if self.probing {
            self.probing = false;
            self.paused = Some(now);
        }
    }
}

struct Worker {
    send: NativeVideoSource,
    local: NativeVideoSource,
    control: Arc<Control>,
    live: Arc<Live>,
    stop: Arc<AtomicBool>,
}

impl Worker {
    fn run(self, id: u64, window: bool, ready: tokio::sync::oneshot::Sender<u32>) -> Result<(), i32> {
        let mut raw = std::ptr::null_mut();
        let status = unsafe { jubbio_share_open(id, u32::from(window), &mut raw) };
        let session = Session(NonNull::new(raw).ok_or(status)?);
        let mut ready = Some(ready);
        let mut feedback = Feedback::default();
        let mut backoff = gpu_budget::AudioBackoff::default();
        let mut recovery = gpu_budget::ReferenceRecovery::default();
        let mut stats = Measurements::default();
        let mut measured = Instant::now();
        let mut recovered = false;
        let mut restoring: Option<Instant> = None;
        let clock = CaptureClock::new();
        while !self.stop.load(Ordering::Acquire) {
            if restoring.is_some_and(|since| since.elapsed() > Duration::from_secs(4)) {
                return Err(-3);
            }
            let limits = self.live.output.current();
            let step = if gpu_budget::fast_share(limits) {
                self.control.adaptive_height.load(Ordering::Acquire)
            } else {
                0
            };
            let rate = self.send.take_rate_control_request().map(|r| r.target_bitrate_bps);
            let now = Instant::now();
            let (bps, probe) = feedback.next(limits, rate, now);
            let relieve = self.control.relieve_audio.swap(false, Ordering::AcqRel);
            let protecting = self.control.protecting.load(Ordering::Relaxed);
            let bps = if gpu_budget::fast_share(limits) && self.control.reserve_repairs.load(Ordering::Relaxed) {
                bps.min(320_000)
            } else {
                bps
            };
            let hold = backoff.hold(limits, protecting, relieve, now);
            let (limits, bps) = gpu_budget::encoder_limits(limits, if hold { 0 } else { bps }, protecting);
            let limits = recovery.output(limits, self.control.smaller_key.swap(false, Ordering::AcqRel), now);
            let limits = gpu_budget::fit_step(limits, step);
            let key =
                self.control.request_key.swap(false, Ordering::AcqRel) | self.send.take_keyframe_request() | probe;
            let request = Input {
                width: limits.width,
                height: limits.height,
                fps: limits.fps,
                bps,
                key: u32::from(key),
                preview: self.control.preview.load(Ordering::Acquire),
                high: u32::from(self.control.high.load(Ordering::Acquire)),
            };
            let mut out = Output::default();
            // Both buffers belong to the session and live until the next call.
            let result = unsafe { jubbio_share_next(session.0.as_ptr(), &request, &mut out) };
            #[cfg(test)]
            let result = if result >= 0
                && result != 2
                && self
                    .control
                    .reset
                    .compare_exchange(1, 2, Ordering::AcqRel, Ordering::Acquire)
                    .is_ok()
            {
                0x887A0007u32 as i32 // simulated DXGI_ERROR_DEVICE_RESET
            } else {
                result
            };
            if result == 2 || self.stop.load(Ordering::Acquire) {
                return Ok(()); // User closed the shared window. Never select another.
            }
            if result < 0 {
                if !recovered && ready.is_none() {
                    // The native worker checks the error class and keeps the
                    // exact same WGC item. Never re-enumerate windows here.
                    match unsafe { jubbio_share_recover(session.0.as_ptr(), result) } {
                        0 => {
                            crate::diagnostics::record(&format!("video: rebuilding GPU capture ({result:#010x})"));
                            recovered = true;
                            restoring = Some(Instant::now());
                            continue;
                        }
                        1 => return Ok(()),
                        _ => {}
                    }
                }
                return Err(result);
            }
            if !out.thumbnail.is_null()
                && (2..=MAX_PREVIEW_WIDTH).contains(&out.thumb_w)
                && (2..=MAX_PREVIEW_HEIGHT).contains(&out.thumb_h)
                && out.thumb_w % 2 == 0
                && out.thumb_h % 2 == 0
                && (out.thumb_w..=16384).contains(&out.thumb_stride)
            {
                // The NV12 staging texture stays mapped until the next native
                // call. Respect D3D row padding and retain only the owned I420.
                let bytes = (out.thumb_stride * out.thumb_h * 3 / 2) as usize;
                let pixels = unsafe { std::slice::from_raw_parts(out.thumbnail, bytes) };
                if let Some(buffer) =
                    convert_pixels(pixels, out.thumb_w, out.thumb_h, out.thumb_stride, PixelFormat::Nv12)
                {
                    self.local.capture_frame(&VideoFrame {
                        rotation: VideoRotation::VideoRotation0,
                        timestamp_us: clock.timestamp_us(),
                        frame_metadata: None,
                        buffer,
                    });
                }
            }
            if result == 0 {
                continue;
            }
            if out.data.is_null() || out.length == 0 || ((ready.is_some() || restoring.is_some()) && out.key == 0) {
                return Err(-1);
            }
            let payload = unsafe { std::slice::from_raw_parts(out.data, out.length as usize) };
            #[cfg(test)]
            if out.key != 0 {
                if let Some(sps) = payload.windows(5).find(|p| p[..3] == [0, 0, 1] && p[3] & 31 == 7) {
                    eprintln!(
                        "PROFILE negotiated_high={} sps={} height={}",
                        request.high, sps[4], out.height
                    );
                }
            }
            let accepted = self.send.capture_encoded_frame(&EncodedVideoFrame {
                codec: EncodedVideoCodec::H264,
                payload,
                timestamp_us: clock.epoch_us.saturating_add(out.timestamp_us),
                frame_type: if out.key != 0 {
                    EncodedFrameType::Key
                } else {
                    EncodedFrameType::Delta
                },
                resolution: VideoResolution {
                    width: out.width,
                    height: out.height,
                },
                frame_metadata: None,
            });
            if !accepted {
                return Err(-2);
            }
            feedback.sent(Instant::now());
            if restoring.take().is_some() {
                crate::diagnostics::record("video: GPU capture restored with a keyframe");
                #[cfg(test)]
                self.control.reset.store(3, Ordering::Release);
            }
            stats.record(&out, request.bps, limits.bitrate, &mut measured, &self.control);
            self.live.record(out.height);
            if let Some(ready) = ready.take() {
                if ready.send(out.vendor).is_err() {
                    return Ok(());
                }
            }
        }
        Ok(())
    }
}

pub(crate) async fn start(selection: &Source, output: VideoLimits) -> Option<Capture> {
    let &Source::Screen { id, window, .. } = selection else {
        return None;
    };
    if std::env::var_os("JUBBIO_DISABLE_GPU_SHARE").is_some() {
        return None;
    }
    let stop = Arc::new(AtomicBool::new(false));
    let control = Arc::new(Control::default());
    let live = Live::new(output);
    let source = NativeVideoSource::new_encoded(VideoResolution {
        width: output.width,
        height: output.height,
    });
    let local = NativeVideoSource::new(
        VideoResolution {
            width: output.width,
            height: output.height,
        },
        true,
    );
    // The SDK emits black frames at 10 Hz until capture_frame is first called.
    // Stop that task before attaching any sinks. Otherwise an idle preview
    // burns CPU and the first thumbnail upload can select a keepalive frame.
    local.capture_frame(&VideoFrame {
        rotation: VideoRotation::VideoRotation0,
        timestamp_us: 0,
        frame_metadata: None,
        buffer: I420Buffer::new_black(480, 270),
    });
    let preview = LocalVideoTrack::create_video_track("share-preview", RtcVideoSource::Native(local.clone()));
    let (ready, started) = tokio::sync::oneshot::channel();
    let worker = Worker {
        send: source.clone(),
        local,
        control: control.clone(),
        live: live.clone(),
        stop: stop.clone(),
    };
    let handle = std::thread::Builder::new()
        .name("jubbio-gpu-share".into())
        .spawn(move || {
            let control = worker.control.clone();
            if let Err(hr) = worker.run(id, window, ready) {
                control.retry_raw.store(true, Ordering::Release);
                crate::diagnostics::record(&format!("video: GPU share unavailable ({hr:#010x})"));
            }
        })
        .ok()?;
    let mut capture = Capture {
        live,
        stop,
        worker: Some(handle),
        source,
        gpu: Some((control, preview)),
        camera_cancel: nokhwa_bindings_windows::wmf::ReadCancellation::new(),
    };
    match tokio::time::timeout(Duration::from_secs(4), started).await {
        Ok(Ok(vendor)) => {
            let size = capture.resolution();
            crate::diagnostics::record(&format!(
                "video: WGC/D3D11 H264 {vendor:#06x} {}x{} @ {}",
                size.width, size.height, output.fps
            ));
            Some(capture)
        }
        failed => {
            if failed.is_err() {
                crate::diagnostics::record("video: no hardware screen frame within 4s, trying raw capture");
            }
            capture.shutdown().await;
            None
        }
    }
}

// Verify the actual SPS profile, including a live downgrade and a fresh
// session after teardown. No real desktop or microphone is accessed.
#[cfg(test)]
pub(crate) fn test_h264_profiles(window: u64) {
    for _ in 0..2 {
        let mut raw = std::ptr::null_mut();
        assert_eq!(unsafe { jubbio_share_open(window, 1, &mut raw) }, 0);
        let session = Session(NonNull::new(raw).unwrap());
        for high in [0, 1, 0] {
            let mut req = Input {
                width: 1920,
                height: 1080,
                fps: 60,
                bps: 8_000_000,
                key: 1,
                preview: 0,
                high,
            };
            let deadline = Instant::now() + Duration::from_secs(4);
            loop {
                assert!(Instant::now() < deadline, "missing IDR");
                let mut out = Output::default();
                let result = unsafe { jubbio_share_next(session.0.as_ptr(), &req, &mut out) };
                req.key = 0;
                assert!(matches!(result, 0 | 1));
                if result != 1 || out.key == 0 {
                    continue;
                }
                let payload = unsafe { std::slice::from_raw_parts(out.data, out.length as usize) };
                let sps = payload
                    .windows(5)
                    .find(|p| p[..3] == [0, 0, 1] && p[3] & 31 == 7)
                    .unwrap();
                eprintln!("PROFILE requested_high={high} sps={}", sps[4]);
                assert!(sps[4] == 66 || (high == 1 && sps[4] == 100));
                break;
            }
        }
    }
}

// Exercise live preset changes and delayed readback on a test-owned window.
#[cfg(test)]
pub(crate) fn test_preview_pressure(window: u64) {
    let mut raw = std::ptr::null_mut();
    let status = unsafe { jubbio_share_open(window, 1, &mut raw) };
    assert_eq!(status, 0);
    let session = Session(NonNull::new(raw).unwrap());
    let measure = |height: u32, fps, bps, ms, slow: bool| {
        let request = Input {
            width: height * 16 / 9,
            height,
            fps,
            bps,
            key: 0,
            preview: 2,
            high: 0,
        };
        let start = Instant::now();
        let mut count = 0;
        let mut encoded = 0;
        while start.elapsed() < Duration::from_millis(ms) {
            let mut out = Output::default();
            let result = unsafe { jubbio_share_next(session.0.as_ptr(), &request, &mut out) };
            assert!(matches!(result, 0 | 1), "GPU error {result}");
            encoded += result;
            if !out.thumbnail.is_null() {
                assert_eq!((out.thumb_w, out.thumb_h), (request.width, request.height));
                count += 1;
                if slow {
                    // Hold the mapped texture to simulate expensive readback.
                    std::thread::sleep(Duration::from_millis(10));
                }
            }
        }
        (encoded, count)
    };
    for (height, fps) in [(720, 5), (1080, 60), (720, 30), (720, 5)] {
        measure(height, fps, 8_000_000, 600, false);
        let (sent, shown) = measure(height, fps, 8_000_000, 2000, false);
        eprintln!("LOCAL {height}p{fps} sent={sent} shown={shown} in 2s");
        assert!((sent - shown).abs() <= 3, "preview diverged from encoder");
        if fps == 5 {
            assert!((9..=11).contains(&shown));
        }
    }
    // Allow any pending frame to finish. Nothing new should be displayed
    // while the sender has no budget, even though the window keeps moving.
    measure(720, 5, 0, 300, false);
    assert_eq!(measure(720, 5, 0, 500, false), (0, 0));
    measure(1080, 60, 8_000_000, 600, false);
    // A 10 ms read fits in the frame interval. Do not impose a second FPS cap.
    let (sent, shown) = measure(1080, 60, 8_000_000, 1000, true);
    eprintln!("LOCAL delayed read sent={sent} shown={shown} in 1s");
    assert!(sent > 40 && (sent - shown).abs() <= 3);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn measures_encoder_work_and_reports_only_new_limits() {
        let mut window = Measurements::default();
        let ctrl = Control::default();
        let mut out = Output {
            encode_us: 5000,
            vendor: 0x10de,
            ..Output::default()
        };
        let mut start = Instant::now();
        let mut sample = |frame: &Output, finish: bool| {
            if finish {
                start = Instant::now() - Duration::from_secs(3);
            }
            window.record(frame, 800_000, 800, &mut start, &ctrl);
            *ctrl.sample.lock().unwrap()
        };
        assert!(sample(&out, false).is_none());
        out.encode_us = 11000;
        out.busy_drops = 2;
        let first = sample(&out, true).unwrap();
        assert_eq!(first.vendor, 0x10de);
        assert_eq!(first.average_ms, 8.0);
        assert_eq!(first.limitation, Some("encoder"));
        out.rate_drops = 3;
        let next = sample(&out, true).unwrap();
        assert_eq!(next.recent_drops, 3);
        assert_eq!(next.target_kbps, next.ceiling_kbps);
        assert_eq!(next.limitation, Some("bitrate"));
        let clear = sample(&out, true).unwrap();
        assert_eq!(clear.limitation, None);
        assert_eq!(clear.recent_drops, 0);
    }

    #[test]
    fn zero_target_probes_once_and_resumes_at_the_allowed_rate() {
        let mut state = Feedback::default();
        let cap = VideoLimits::default();
        let t = Instant::now();
        let at = |ms| t + Duration::from_millis(ms);
        assert_eq!(state.next(cap, Some(0), t), (0, false));
        assert_eq!(state.next(cap, Some(0), at(950)), (0, false));
        assert_eq!(state.next(cap, None, at(1000)), (64_000, true));
        assert_eq!(state.next(cap, None, at(1030)), (64_000, false));
        state.sent(at(1040));
        assert_eq!(state.next(cap, None, at(1800)), (0, false));
        assert_eq!(state.next(cap, None, at(2040)), (64_000, true));
        assert_eq!(state.next(cap, Some(u64::MAX), at(2050)), (2_500_000, false));
        assert_eq!(state.next(cap, Some(500_000), at(2051)), (500_000, false));
        assert_eq!(state.next(cap, None, at(4000)), (500_000, false));
    }

    #[test]
    fn initial_rate_is_conservative_and_feedback_never_overrides_policy() {
        let limits = VideoLimits::new(3840, 2160, 60, 18_000);
        assert_eq!(budget(limits, None), 1_500_000);
        assert_eq!(budget(limits, Some(0)), 0);
        assert_eq!(budget(limits, Some(320_000)), 320_000);
        assert_eq!(budget(limits, Some(u64::MAX)), 18_000_000);
        assert_eq!(budget(VideoLimits::new(1280, 720, 30, 800), None), 800_000);
    }

    #[tokio::test]
    async fn invalid_window_is_not_treated_as_a_desktop() {
        let missing = Source::Screen {
            id: 0,
            name: "missing".into(),
            window: true,
        };
        assert!(start(&missing, VideoLimits::default()).await.is_none());
    }
}
