//! Native camera/desktop capture feeding LiveKit's raw or pre-encoded source.
use livekit::webrtc::{
    desktop_capturer::{DesktopCaptureSourceType, DesktopCapturer, DesktopCapturerOptions},
    native::yuv_helper,
    video_frame::{I420Buffer, VideoFrame, VideoRotation},
    video_source::{native::NativeVideoSource, RtcVideoSource, VideoResolution},
};
use std::sync::{
    atomic::{AtomicBool, Ordering},
    Arc,
};
use std::time::{Duration, Instant};

#[cfg(target_os = "macos")]
mod macos;
#[cfg(windows)]
pub(super) mod gpu;
#[cfg(all(target_os = "linux", feature = "flatpak"))]
mod portal;

/// Inside a Flatpak the camera is reached through the camera portal, not `/dev/video*`.
#[cfg(all(target_os = "linux", feature = "flatpak"))]
fn portal_camera() -> bool {
    crate::platform::flatpak()
}
#[cfg(not(all(target_os = "linux", feature = "flatpak")))]
fn portal_camera() -> bool {
    false
}

#[derive(Clone, Copy)]
struct CaptureClock { origin: Instant, epoch_us: i64 }
impl CaptureClock {
    fn new() -> Self {
        Self { origin: Instant::now(), epoch_us: std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default().as_micros() as i64 }
    }
    fn timestamp_us(self) -> i64 { self.epoch_us.saturating_add(self.origin.elapsed().as_micros() as i64) }
}

/// Pace against absolute deadlines, so conversion/capture time does not accumulate as FPS drift.
struct FramePacer {
    next: Instant,
    period: Duration,
    #[cfg(windows)]
    timer: Option<std::os::windows::io::OwnedHandle>,
}
impl FramePacer {
    fn new(fps: u32) -> Self {
        Self {
            next: Instant::now(),
            period: Duration::from_secs_f64(1.0 / fps.max(1) as f64),
            #[cfg(windows)]
            timer: None,
        }
    }

    #[cfg(windows)]
    fn enable_screen_timer(&mut self) {
        use std::os::windows::io::FromRawHandle;
        use windows_sys::Win32::System::Threading::{
            CreateWaitableTimerExW, CREATE_WAITABLE_TIMER_HIGH_RESOLUTION, TIMER_ALL_ACCESS,
        };
        // Only this worker waits on the handle. No change to global timer resolution.
        let handle = unsafe {
            CreateWaitableTimerExW(std::ptr::null(), std::ptr::null(), CREATE_WAITABLE_TIMER_HIGH_RESOLUTION, TIMER_ALL_ACCESS)
        };
        if !handle.is_null() {
            self.timer = Some(unsafe { std::os::windows::io::OwnedHandle::from_raw_handle(handle) });
        }
    }

    fn wait(&mut self) {
        self.next += self.period;
        let now = Instant::now();
        if self.next < now { self.next = now; }
        #[cfg(windows)]
        let remaining = self.next.saturating_duration_since(now);
        // Keep longer waits interruptible via unpark when stopping a low-FPS share.
        #[cfg(windows)]
        if !remaining.is_zero() && remaining <= Duration::from_millis(34) {
            use std::os::windows::io::AsRawHandle;
            use windows_sys::Win32::System::Threading::{SetWaitableTimer, WaitForSingleObject};
            if let Some(timer) = &self.timer {
                let due = -((remaining.as_nanos() / 100).max(1) as i64);
                let handle = timer.as_raw_handle();
                unsafe {
                    if SetWaitableTimer(handle, &due, 0, None, std::ptr::null(), 0) != 0 {
                        if WaitForSingleObject(handle, 40) != windows_sys::Win32::Foundation::WAIT_FAILED {
                            return;
                        }
                    }
                }
            }
        }
        std::thread::park_timeout(self.next.saturating_duration_since(Instant::now()));
    }
    #[cfg(any(not(target_os = "macos"), test))]
    fn accept_captured(&mut self, now: Instant) -> bool {
        if now < self.next { return false; }
        self.next += self.period;
        if self.next <= now { self.next = now + self.period; }
        true
    }
}

#[cfg(any(not(target_os = "macos"), test))]
fn camera_mode_score(format: nokhwa::utils::CameraFormat, limits: VideoLimits) -> (u64, bool, u32, u8) {
    use nokhwa::utils::FrameFormat;
    let res = format.resolution();
    let distance = u64::from(res.width().abs_diff(limits.width)) + u64::from(res.height().abs_diff(limits.height));
    let smaller = res.width() < limits.width || res.height() < limits.height;
    let format_cost = match format.format() { FrameFormat::NV12 => 0, FrameFormat::YUYV => 1, FrameFormat::RAWRGB | FrameFormat::RAWBGR => 2, _ => 3 };
    (distance * if smaller { 2 } else { 1 }, format.frame_rate() < limits.fps, format.frame_rate().abs_diff(limits.fps), format_cost)
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Source {
    Camera { id: String, name: String },
    Screen { id: u64, name: String, window: bool },
}
impl Source {
    pub fn screen(&self) -> bool {
        matches!(self, Self::Screen { .. })
    }
    pub fn name(&self) -> &str {
        match self {
            Self::Camera { name, .. } | Self::Screen { name, .. } => name,
        }
    }
}
mod quality;
pub use quality::VideoLimits;
use quality::OutputQuality;
pub fn sources() -> Vec<Source> {
    #[cfg(target_os = "macos")]
    let mut out = macos::cameras();
    #[cfg(not(target_os = "macos"))]
    let mut out = Vec::new();
    #[cfg(all(target_os = "linux", feature = "flatpak"))]
    if portal_camera() && portal::present() {
        let name = if crate::i18n::language() == "tr" { "Kamera" } else { "Camera" };
        out.push(Source::Camera { id: "portal".to_owned(), name: name.to_owned() });
    }
    #[cfg(not(target_os = "macos"))]
    if portal_camera() {
        // listed above, through the portal
    } else if let Ok(cameras) = nokhwa::query(nokhwa::utils::ApiBackend::Auto) {
        out.extend(cameras.into_iter().map(|c| Source::Camera {
            id: c.index().to_string(),
            name: c.human_name().to_string(),
        }));
    }
    // Virtual cameras (OBS, AMD Privacy View, capture cards) are DirectShow filters that Media Foundation never lists.
    #[cfg(windows)]
    for name in super::dshow::list() {
        if !out.iter().any(|source| matches!(source, Source::Camera { name: known, .. } if known.eq_ignore_ascii_case(&name))) {
            out.push(Source::Camera { id: format!("dshow:{name}"), name });
        }
    }
    #[cfg(target_os = "macos")]
    out.extend(macos::displays());
    for window in [false, true] {
        if cfg!(target_os = "macos") && !window { continue; }
        let options = DesktopCapturerOptions::new(if window {
            DesktopCaptureSourceType::Window
        } else {
            DesktopCaptureSourceType::Screen
        });
        if let Some(capturer) = DesktopCapturer::new(options) {
            out.extend(
                capturer
                    .get_source_list()
                    .into_iter()
                    .enumerate()
                    .map(|(i, s)| Source::Screen {
                        id: s.id(),
                        name: if s.title().is_empty() {
                            format!("{} {}", crate::i18n::tr("voice.screenShare.screens"), i + 1)
                        } else {
                            s.title()
                        },
                        window,
                    }),
            );
        }
    }
    out
}
/// A downscaled BGRA still of a screen or window, drawn on the source picker tile (the web shows `thumbnail`).
pub struct Thumb {
    pub width: u32,
    pub height: u32,
    pub bgra: Vec<u8>,
}

const THUMB_WIDTH: u32 = 400;

/// One still frame of a desktop source, shrunk to `THUMB_WIDTH`. Blocking: call from a worker thread only.
fn thumbnail(window: bool, id: u64) -> Option<Thumb> {
    use std::sync::Mutex;
    let mut capturer = DesktopCapturer::new(DesktopCapturerOptions::new(if window {
        DesktopCaptureSourceType::Window
    } else {
        DesktopCaptureSourceType::Screen
    }))?;
    let selected = capturer.get_source_list().into_iter().find(|s| s.id() == id)?;
    let still: Arc<Mutex<Option<(u32, u32, Vec<u8>)>>> = Arc::new(Mutex::new(None));
    let sink = still.clone();
    capturer.start_capture(Some(selected), move |frame| {
        if let Ok(frame) = frame {
            let (w, h, stride) = (frame.width(), frame.height(), frame.stride() as usize);
            if w <= 0 || h <= 0 || stride < w as usize * 4 {
                return;
            }
            let data = frame.data();
            let mut packed = Vec::with_capacity(w as usize * h as usize * 4);
            for row in 0..h as usize {
                packed.extend_from_slice(&data[row * stride..row * stride + w as usize * 4]);
            }
            *sink.lock().unwrap() = Some((w as u32, h as u32, packed));
        }
    });
    for _ in 0..10 {
        capturer.capture_frame();
        if still.lock().unwrap().is_some() {
            break;
        }
        std::thread::sleep(Duration::from_millis(40));
    }
    let (w, h, packed) = still.lock().unwrap().take()?;
    let full = image::RgbaImage::from_raw(w, h, packed)?;
    let target_w = THUMB_WIDTH.min(w);
    let target_h = ((h as f64 * target_w as f64 / w as f64).round() as u32).max(1);
    // channel order is irrelevant to the resampling, the bytes stay BGRA
    let small = image::imageops::thumbnail(&full, target_w, target_h);
    Some(Thumb { width: target_w, height: target_h, bgra: small.into_raw() })
}

/// Hands each screen and window still to `deliver` as it is captured (screens first, the quick ones).
pub fn thumbnails(mut deliver: impl FnMut(String, Thumb)) {
    for window in [false, true] {
        let Some(capturer) = DesktopCapturer::new(DesktopCapturerOptions::new(if window {
            DesktopCaptureSourceType::Window
        } else {
            DesktopCaptureSourceType::Screen
        })) else {
            continue;
        };
        let ids: Vec<u64> = capturer.get_source_list().into_iter().map(|s| s.id()).collect();
        drop(capturer);
        for id in ids {
            if let Some(thumb) = thumbnail(window, id) {
                deliver(format!("screen:{window}:{id}"), thumb);
            }
        }
    }
}

/// The size and rate of the frames a capture really delivers (after the policy scaling), read once a second.
pub struct Live {
    output: OutputQuality,
    height: std::sync::atomic::AtomicU32,
    fps: std::sync::atomic::AtomicU32,
    frames: std::sync::atomic::AtomicU32,
    window: std::sync::Mutex<Instant>,
}

impl Live {
    fn new(limits: VideoLimits) -> Arc<Self> {
        Arc::new(Self { output: OutputQuality::new(limits), height: Default::default(), fps: Default::default(), frames: Default::default(), window: std::sync::Mutex::new(Instant::now()) })
    }
    fn record(&self, height: u32) {
        self.height.store(height, Ordering::Relaxed);
        let frames = self.frames.fetch_add(1, Ordering::Relaxed) + 1;
        let mut window = self.window.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        let elapsed = window.elapsed();
        if elapsed >= Duration::from_secs(1) {
            self.fps.store((frames as f64 / elapsed.as_secs_f64()).round() as u32, Ordering::Relaxed);
            self.frames.store(0, Ordering::Relaxed);
            *window = Instant::now();
        }
    }
}

pub struct Capture {
    live: Arc<Live>,
    stop: Arc<AtomicBool>,
    worker: Option<std::thread::JoinHandle<()>>,
    source: NativeVideoSource,
    #[cfg(windows)]
    gpu: Option<(Arc<gpu::Control>, livekit::prelude::LocalVideoTrack)>,
    #[cfg(windows)]
    camera_cancel: nokhwa_bindings_windows::wmf::ReadCancellation,
}
impl Capture {
    #[cfg(windows)]
    pub(crate) fn uses_gpu(&self) -> bool {
        self.gpu.is_some()
    }
    #[cfg(windows)]
    pub(crate) fn gpu_sample(&self) -> Option<gpu::EncoderSample> {
        let control = &self.gpu.as_ref()?.0;
        *control.sample.lock().unwrap_or_else(|e| e.into_inner())
    }

    #[cfg(all(windows, test))]
    pub fn gpu_reset_test(&self, trigger: bool) -> u32 {
        let control = &self.gpu.as_ref().unwrap().0;
        if trigger { control.reset.store(1, Ordering::Release); }
        control.reset.load(Ordering::Acquire)
    }

    pub fn retry_raw(&self) -> bool {
        #[cfg(windows)]
        if let Some((control, _)) = &self.gpu {
            return control.retry_raw.load(Ordering::Acquire);
        }
        false
    }

    pub fn preview_mode(&self, viewing: bool, thumbnail: bool) {
        #[cfg(windows)]
        if let Some((control, _)) = &self.gpu {
            let mode = if viewing { 2 } else { u32::from(thumbnail) };
            control.preview.store(mode, Ordering::Release);
        }
        #[cfg(not(windows))]
        let _ = (viewing, thumbnail);
    }

    pub fn local_track<'a>(&'a self, published: &'a livekit::prelude::LocalVideoTrack) -> &'a livekit::prelude::LocalVideoTrack {
        #[cfg(windows)]
        if let Some((_, preview)) = &self.gpu { return preview; }
        published
    }

    #[cfg(windows)]
    pub fn request_key(&self) {
        if let Some((control, _)) = &self.gpu { control.request_key.store(true, Ordering::Release); }
    }
    pub fn set_limits(&self, track: &livekit::prelude::LocalVideoTrack, limits: VideoLimits) -> Result<(), String> { self.live.output.change(track, limits) }
    pub fn source(&self) -> RtcVideoSource {
        RtcVideoSource::Native(self.source.clone())
    }
    pub fn resolution(&self) -> VideoResolution { self.source.video_resolution() }
    /// `(height, frames per second)` of what is being captured right now.
    pub fn live(&self) -> (u32, u32) {
        (self.live.height.load(Ordering::Relaxed), self.live.fps.load(Ordering::Relaxed))
    }
    pub fn finished(&self) -> bool {
        self.worker.as_ref().is_none_or(|w| w.is_finished())
    }
    /// Release the device before opening its replacement, without blocking the media actor.
    pub async fn shutdown(&mut self) {
        self.stop.store(true, Ordering::Release);
        #[cfg(windows)]
        self.camera_cancel.cancel();
        if let Some(worker) = self.worker.take() {
            worker.thread().unpark();
            let _ = tokio::task::spawn_blocking(move || worker.join()).await;
        }
    }
}
impl Drop for Capture {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Release);
        #[cfg(windows)]
        self.camera_cancel.cancel();
        if let Some(worker) = self.worker.take() {
            worker.thread().unpark();
            let _ = worker.join();
        }
    }
}
pub enum StartError {
    #[cfg(target_os = "macos")]
    Permission,
    Capture,
    Publish,
}

impl StartError {
    pub fn message(self, screen: bool) -> &'static str {
        match (self, screen) {
            #[cfg(target_os = "macos")]
            (Self::Permission, false) => "voicePermission.cameraPermissionTitle",
            #[cfg(target_os = "macos")]
            (Self::Permission, true) => "voicePermission.screenPermissionTitle",
            (_, false) => "voicePermission.cameraErrorTitle",
            (_, true) => "voicePermission.screenErrorTitle",
        }
    }
}

pub async fn start(selection: Source, limits: VideoLimits) -> Result<Capture, StartError> {
    start_with_limits(selection, limits, limits).await
}

#[cfg(target_os = "macos")]
pub(super) async fn screen_access() -> bool {
    tokio::task::spawn_blocking(macos::request_screen_access).await.unwrap_or(false)
}

pub async fn start_with_limits(selection: Source, limits: VideoLimits, output: VideoLimits) -> Result<Capture, StartError> {
    #[cfg(target_os = "macos")]
    {
        let granted = if selection.screen() {
            screen_access().await
        } else {
            macos::request_camera_access().await
        };
        if !granted { return Err(StartError::Permission); }
    }
    let source = NativeVideoSource::new(
        VideoResolution {
            width: output.width,
            height: output.height,
        },
        selection.screen(),
    );
    let stop = Arc::new(AtomicBool::new(false));
    let (ready, started) = tokio::sync::oneshot::channel();
    let (source_worker, stop_worker) = (source.clone(), stop.clone());
    let live = Live::new(output);
    let live_worker = live.clone();
    #[cfg(windows)]
    let camera_cancel = nokhwa_bindings_windows::wmf::ReadCancellation::new();
    #[cfg(windows)]
    let worker_cancel = camera_cancel.clone();
    let worker = std::thread::Builder::new()
        .name("jubbio-capture".into())
        .spawn(move || {
            #[cfg(windows)]
            let _read_scope = worker_cancel.enter();
            if stop_worker.load(Ordering::Acquire) { return; }
            let mut ready = Some(ready);
            // Match the SDK's startup keepalive epoch, then advance monotonically.
            let origin = CaptureClock::new();
            #[cfg(target_os = "macos")]
            if matches!(&selection, Source::Camera { .. } | Source::Screen { window: false, .. }) {
                let running = stop_worker.clone();
                let frame = Box::new(move |pixels: &[u8], width, height, stride| {
                    if !running.load(Ordering::Acquire)
                        && submit_frame(&source_worker, &live_worker, pixels, width, height, stride, PixelFormat::Bgra, limits.fps, origin)
                    {
                        if let Some(ready) = ready.take() { let _ = ready.send(()); }
                    }
                });
                let result = match selection {
                    Source::Camera { id, .. } => macos::run_camera(&id, limits, &stop_worker, frame),
                    Source::Screen { id, .. } => macos::run_display(id, limits, &stop_worker, frame),
                };
                if let Err(error) = result { eprintln!("voice: macOS video capture: {error}"); }
                return;
            }
            let mut pacer = FramePacer::new(limits.fps);
            match selection {
                #[cfg(target_os = "macos")]
                Source::Camera { .. } => unreachable!("macOS cameras use AVFoundation"),
                #[cfg(not(target_os = "macos"))]
                Source::Camera { id, name: _name } => {
                    let mut frame = |pixels: &[u8], width, height, stride, format| {
                        let captured = submit_frame(&source_worker, &live_worker, pixels, width, height, stride, format, limits.fps, origin);
                        if captured {
                            if let Some(ready) = ready.take() { let _ = ready.send(()); }
                        }
                        captured
                    };
                    #[cfg(windows)]
                    {
                        let direct_only = id.strip_prefix("dshow:");
                        let dshow_first = direct_only.is_some() || super::dshow::is_obs(&_name);
                        if dshow_first
                            && run_dshow_camera(direct_only.unwrap_or(&_name), limits, &stop_worker, &mut frame)
                        {
                            return;
                        }
                        if direct_only.is_some() || stop_worker.load(Ordering::Acquire) {
                            return;
                        }
                        let delivered = run_nokhwa_camera(id, limits, &stop_worker, &mut frame);
                        if !delivered && !dshow_first && !stop_worker.load(Ordering::Acquire)
                            && super::dshow::list().iter().any(|name| name.eq_ignore_ascii_case(&_name))
                        {
                            run_dshow_camera(&_name, limits, &stop_worker, &mut frame);
                        }
                    }
                    #[cfg(not(windows))]
                    {
                        #[cfg(all(target_os = "linux", feature = "flatpak"))]
                        if portal_camera() {
                            portal::run(limits, &stop_worker, &mut frame);
                            return;
                        }
                        run_nokhwa_camera(id, limits, &stop_worker, &mut frame);
                    }
                }
                Source::Screen { id, window, .. } => {
                    #[cfg(windows)]
                    pacer.enable_screen_timer();
                    let mut options = DesktopCapturerOptions::new(if window {
                        DesktopCaptureSourceType::Window
                    } else {
                        DesktopCaptureSourceType::Screen
                    });
                    options.set_include_cursor(true);
                    let Some(mut capturer) = DesktopCapturer::new(options) else {
                        return;
                    };
                    let Some(selected) = capturer.get_source_list().into_iter().find(|s| s.id() == id) else {
                        return;
                    };
                    let failed = Arc::new(AtomicBool::new(false));
                    let capture_failed = failed.clone();
                    let cadence = live_worker.clone();
                    capturer.start_capture(Some(selected), move |frame| match frame {
                        Ok(frame) => {
                            if frame.width() <= 0 || frame.height() <= 0 {
                                return;
                            }
                            if submit_frame(&source_worker, &live_worker,
                                frame.data(),
                                frame.width() as u32,
                                frame.height() as u32,
                                frame.stride(),
                                PixelFormat::Bgra,
                                0, // The polling loop already paces this source.
                                origin,
                            ) {
                                if let Some(ready) = ready.take() {
                                    let _ = ready.send(());
                                }
                            }
                        }
                        Err(livekit::webrtc::desktop_capturer::CaptureError::Permanent) => {
                            capture_failed.store(true, Ordering::Release);
                        }
                        _ => {}
                    });
                    while !stop_worker.load(Ordering::Acquire) && !failed.load(Ordering::Acquire) {
                        pacer.period = Duration::from_secs_f64(1.0 / f64::from(cadence.output.fps()));
                        capturer.capture_frame();
                        pacer.wait();
                    }
                }
            }
        })
        .map_err(|_| StartError::Capture)?;
    // This guard stops the device even when startup is cancelled or times out.
    let mut capture = Capture {
        live,
        stop,
        worker: Some(worker),
        source,
        #[cfg(windows)]
        gpu: None,
        #[cfg(windows)]
        camera_cancel,
    };
    match tokio::time::timeout(Duration::from_secs(10), started).await {
        Ok(Ok(())) => Ok(capture),
        result => {
            if result.is_err() {
                eprintln!("voice: the capture source delivered no frame within 10 s");
            } else {
                eprintln!("voice: the capture source stopped before its first frame");
            }
            capture.shutdown().await;
            Err(StartError::Capture)
        }
    }
}

#[cfg(windows)]
fn run_dshow_camera(
    name: &str, limits: VideoLimits, stop: &AtomicBool,
    frame: &mut impl FnMut(&[u8], u32, u32, u32, PixelFormat) -> bool,
) -> bool {
    let Some(mut camera) = super::dshow::Camera::open(name, limits.width, limits.height, limits.fps) else {
        eprintln!("voice: DirectShow could not open {name:?}");
        return false;
    };
    let mut pacer = FramePacer::new(limits.fps);
    let first_frame_deadline = Instant::now() + Duration::from_secs(3);
    let mut delivered = false;
    while !stop.load(Ordering::Acquire) && (delivered || Instant::now() < first_frame_deadline) {
        if let Some(sample) = camera.frame() {
            let format = if sample.nv12 { PixelFormat::Nv12 } else { PixelFormat::Bgr24 { bottom_up: sample.bottom_up } };
            delivered |= frame(sample.pixels, sample.width, sample.height, sample.stride, format);
        }
        pacer.wait();
    }
    delivered
}

#[cfg(not(target_os = "macos"))]
fn run_nokhwa_camera(
    id: String, limits: VideoLimits, stop: &AtomicBool,
    frame: &mut impl FnMut(&[u8], u32, u32, u32, PixelFormat) -> bool,
) -> bool {
    use nokhwa::{pixel_format::RgbFormat, utils::{CameraIndex, FrameFormat, RequestedFormat, RequestedFormatType}, Camera};
    let index = id.parse::<u32>().map(CameraIndex::Index).unwrap_or(CameraIndex::String(id));
    let supported = [FrameFormat::NV12, FrameFormat::YUYV, FrameFormat::MJPEG, FrameFormat::RAWRGB, FrameFormat::RAWBGR];
    let requested = RequestedFormat::with_formats(RequestedFormatType::None, &supported);
    let mut camera = match Camera::new(index, requested) {
        Ok(camera) => camera,
        Err(error) => { eprintln!("voice: native camera open: {error}"); return false; }
    };
    let mut formats = camera.compatible_camera_formats().unwrap_or_default();
    formats.retain(|format| supported.contains(&format.format()));
    formats.sort_by_key(|format| camera_mode_score(*format, limits));
    let opened = formats.into_iter().take(12).take_while(|_| !stop.load(Ordering::Acquire)).any(|format| {
        let request = RequestedFormat::with_formats(RequestedFormatType::Exact(format), &supported);
        if camera.set_camera_requset(request).is_ok() && camera.open_stream().is_ok() { return true; }
        let _ = camera.stop_stream();
        false
    });
    if !opened { return false; }

    eprintln!("voice: camera negotiated {} (requested {}x{} @ {} fps)", camera.camera_format(), limits.width, limits.height, limits.fps);
    let device_fps = camera.camera_format().frame_rate();
    let mut pacer = FramePacer::new(limits.fps);
    let first_frame_deadline = Instant::now() + Duration::from_secs(3);
    let mut delivered = false;
    while !stop.load(Ordering::Acquire) && (delivered || Instant::now() < first_frame_deadline) {
        let sample = match camera.frame() {
            Ok(sample) => sample,
            Err(error) => { eprintln!("voice: native camera read: {error}"); break; }
        };
        // Reading is already paced by the device. Drain faster cameras before decoding.
        if (device_fps == 0 || device_fps > limits.fps) && !pacer.accept_captured(Instant::now()) {
            continue;
        }
        let res = sample.resolution();
        let direct = match sample.source_frame_format() {
            FrameFormat::NV12 => Some((PixelFormat::Nv12, res.width())),
            FrameFormat::YUYV => Some((PixelFormat::Yuy2, res.width() * 2)),
            FrameFormat::RAWRGB => Some((PixelFormat::Rgb24, res.width() * 3)),
            FrameFormat::RAWBGR => Some((PixelFormat::Bgr24 { bottom_up: false }, res.width() * 3)),
            _ => None,
        };
        if let Some((format, stride)) = direct {
            delivered |= frame(sample.buffer(), res.width(), res.height(), stride, format);
        } else if let Ok(rgb) = sample.decode_image::<RgbFormat>() {
            let (w, h) = rgb.dimensions();
            delivered |= frame(rgb.as_raw(), w, h, w * 3, PixelFormat::Rgb24);
        }
    }
    let _ = camera.stop_stream();
    delivered
}
#[derive(Clone, Copy)]
enum PixelFormat { Bgra, Rgb24, Bgr24 { bottom_up: bool }, Yuy2, Nv12 }

/// Returns true once valid pixels have been submitted, even when no WebRTC sink is attached yet.
fn submit_frame(
    source: &NativeVideoSource,
    live: &Live,
    pixels: &[u8],
    w: u32,
    h: u32,
    stride: u32,
    format: PixelFormat,
    input_fps: u32,
    origin: CaptureClock,
) -> bool {
    let timestamp_us = origin.timestamp_us();
    let Some(limits) = live.output.next_frame(input_fps) else { return false };
    let Some(mut buffer) = convert_pixels(pixels, w, h, stride, format) else { return false };
    let (target_w, target_h) = limits.fit(w, h);
    if (w, h) != (target_w, target_h) {
        buffer = buffer.scale(target_w as i32, target_h as i32);
    }
    let accepted = source.capture_frame(&VideoFrame {
        rotation: VideoRotation::VideoRotation0,
        timestamp_us,
        frame_metadata: None,
        buffer,
    });
    if accepted { live.record(target_h); }
    // The preview reader or sender is attached only after the capture reports its first frame.
    // AdaptFrame can reject frames up to that point, independently of whether capture works.
    true
}

fn convert_pixels(pixels: &[u8], w: u32, h: u32, stride: u32, format: PixelFormat) -> Option<I420Buffer> {
    if w == 0 || h == 0 || w > 16384 || h > 16384 { return None; }
    let bytes_per_pixel = match format { PixelFormat::Bgra => 4, PixelFormat::Rgb24 | PixelFormat::Bgr24 { .. } => 3, PixelFormat::Yuy2 => 2, PixelFormat::Nv12 => 1 };
    let extra = if matches!(format, PixelFormat::Nv12) { (stride as usize).checked_mul(h.div_ceil(2) as usize)? } else { 0 };
    let required = (stride as usize).checked_mul(h as usize)?.checked_add(extra)?;
    if stride < w * bytes_per_pixel || pixels.len() < required || (matches!(format, PixelFormat::Nv12 | PixelFormat::Yuy2) && w % 2 != 0) {
        return None;
    }
    let mut buffer = I420Buffer::new(w, h);
    let (sy, su, sv) = buffer.strides();
    let (y, u, v) = buffer.data_mut();
    match format {
        PixelFormat::Bgra => yuv_helper::argb_to_i420(pixels, stride, y, sy, u, su, v, sv, w as i32, h as i32),
        PixelFormat::Nv12 => {
            let (luma, chroma) = pixels.split_at(stride as usize * h as usize);
            yuv_helper::nv12_to_i420(luma, stride, chroma, stride, y, sy, u, su, v, sv, w as i32, h as i32);
        }
        _ => {
            let kind = match format { PixelFormat::Rgb24 => 0, PixelFormat::Bgr24 { .. } => 1, _ => 2 };
            let height = if matches!(format, PixelFormat::Bgr24 { bottom_up: true }) { -(h as i32) } else { h as i32 };
            // All source and destination lengths/strides were validated above (I420Buffer owns its planes).
            if unsafe { webrtc_sys::yuv_helper::ffi::packed_to_i420(pixels.as_ptr(), stride as i32, kind, y.as_mut_ptr(), sy as i32, u.as_mut_ptr(), su as i32, v.as_mut_ptr(), sv as i32, w as i32, height) }.is_err() { return None; }
        }
    }
    Some(buffer)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(windows)]
    #[test]
    fn screen_timer_can_be_replaced_and_dropped_during_capture() {
        for _ in 0..10 {
            let mut pacer = FramePacer::new(60);
            assert!(pacer.timer.is_none());
            pacer.enable_screen_timer();
            pacer.enable_screen_timer();
            pacer.wait();
            assert!(Instant::now() + Duration::from_millis(1) >= pacer.next);
        }
    }

    #[test]
    fn faster_camera_drops_surplus_frames_without_catching_up_after_a_stall() {
        let mut pacer = FramePacer::new(25);
        let start = pacer.next;
        let accepted: Vec<_> = (0..100).step_by(10)
            .filter(|ms| pacer.accept_captured(start + Duration::from_millis(*ms)))
            .collect();
        assert_eq!(accepted, [0, 40, 80]);
        let resumed = start + Duration::from_secs(3);
        assert!(pacer.accept_captured(resumed));
        assert!(!pacer.accept_captured(resumed + Duration::from_millis(10)));
        assert!(pacer.accept_captured(resumed + Duration::from_millis(40)));
    }

    #[test]
    fn valid_camera_pixels_start_capture_without_a_webrtc_sink() {
        let runtime = tokio::runtime::Builder::new_current_thread().build().unwrap();
        let _runtime = runtime.enter();
        let source = NativeVideoSource::new(
            VideoResolution { width: 4, height: 4 },
            false,
        );
        let live = Live::new(VideoLimits::default());
        let limits = VideoLimits::default();
        let origin = CaptureClock::new();
        let pixels = [128; 6];
        assert!(!submit_frame(&source, &live, &pixels[..5], 2, 2, 2, PixelFormat::Nv12, limits.fps, origin));
        assert!(submit_frame(&source, &live, &pixels, 2, 2, 2, PixelFormat::Nv12, limits.fps, origin));
        assert_eq!(source.video_resolution().width, 2);
        assert_eq!(live.height.load(Ordering::Relaxed), 0, "there is no sink yet");
    }
    #[test]
    fn dimensions_never_exceed_policy_or_stretch() {
        let limits = VideoLimits::default();
        assert_eq!(limits.fit(3840, 2160), (1280, 720));
        assert_eq!(limits.fit(1080, 1920), (404, 720));
        assert_eq!(limits.fit(640, 480), (640, 480));
    }

    #[test]
    fn camera_modes_keep_requested_fps_before_preferring_raw_formats() {
        use nokhwa::utils::{CameraFormat, FrameFormat, Resolution};
        let limits = VideoLimits::new(1920, 1080, 60, 8000);
        let mode = |format, fps| CameraFormat::new(Resolution::new(1920, 1080), format, fps);
        assert!(camera_mode_score(mode(FrameFormat::MJPEG, 60), limits) < camera_mode_score(mode(FrameFormat::NV12, 30), limits));
        assert!(camera_mode_score(mode(FrameFormat::NV12, 60), limits) < camera_mode_score(mode(FrameFormat::MJPEG, 60), limits));
        assert!(camera_mode_score(mode(FrameFormat::MJPEG, 120), limits) < camera_mode_score(mode(FrameFormat::NV12, 30), limits));
    }

    #[test]
    fn direct_camera_formats_preserve_colors_and_bottom_up_rows() {
        let rgb = [255, 0, 0, 255, 0, 0, 0, 255, 0, 0, 255, 0];
        let direct = convert_pixels(&rgb, 2, 2, 6, PixelFormat::Rgb24).unwrap();
        // The same two rows as a bottom-up, DWORD-padded BGR DIB.
        let dib = [0, 255, 0, 0, 255, 0, 0, 0, 0, 0, 255, 0, 0, 255, 0, 0];
        let flipped = convert_pixels(&dib, 2, 2, 8, PixelFormat::Bgr24 { bottom_up: true }).unwrap();
        assert_eq!(direct.data(), flipped.data());
        assert!(direct.data().0[0] < direct.data().0[2]);
        let nv12 = [81, 81, 81, 81, 90, 240];
        let yuv = convert_pixels(&nv12, 2, 2, 2, PixelFormat::Nv12).unwrap();
        assert_eq!(yuv.data(), (&[81, 81, 81, 81][..], &[90][..], &[240][..]));
        assert!(convert_pixels(&nv12[..5], 2, 2, 2, PixelFormat::Nv12).is_none());
        assert!(convert_pixels(&rgb, 2, 2, 5, PixelFormat::Rgb24).is_none());
    }
}
