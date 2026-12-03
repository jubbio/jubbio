use super::{Source, VideoLimits};
use screencapturekit::{cv::CVPixelBufferLockFlags, prelude::*};
use std::{
    ffi::{c_char, c_void, CStr, CString},
    ptr::NonNull,
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc, Mutex,
    },
    time::{Duration, Instant},
};

type CameraFrame = unsafe extern "C" fn(*mut c_void, *const u8, usize, usize, usize, usize);
type CameraDevice = unsafe extern "C" fn(*mut c_void, *const c_char, *const c_char);
type FrameCallback = Box<dyn FnMut(&[u8], u32, u32, u32) + Send>;

unsafe extern "C" {
    fn jubbio_camera_list(device: CameraDevice, context: *mut c_void);
    fn jubbio_camera_open(id: *const c_char, height: u32, frame: CameraFrame, context: *mut c_void) -> *mut c_void;
    fn jubbio_camera_running(handle: *mut c_void) -> bool;
    fn jubbio_camera_close(handle: *mut c_void);
    fn CGGetActiveDisplayList(max: u32, displays: *mut u32, count: *mut u32) -> i32;
    fn CGPreflightScreenCaptureAccess() -> bool;
    fn CGRequestScreenCaptureAccess() -> bool;
}

pub(super) fn cameras() -> Vec<Source> {
    unsafe extern "C" fn add(context: *mut c_void, id: *const c_char, name: *const c_char) {
        if id.is_null() || name.is_null() {
            return;
        }
        // Enumeration is synchronous, and both strings are borrowed only for this call.
        unsafe {
            let cameras = &mut *context.cast::<Vec<Source>>();
            cameras.push(Source::Camera {
                id: CStr::from_ptr(id).to_string_lossy().into_owned(),
                name: CStr::from_ptr(name).to_string_lossy().into_owned(),
            });
        }
    }
    let mut cameras = Vec::new();
    unsafe { jubbio_camera_list(add, (&mut cameras as *mut Vec<Source>).cast()) };
    cameras
}

pub(super) fn displays() -> Vec<Source> {
    let mut count = 0;
    if unsafe { CGGetActiveDisplayList(0, std::ptr::null_mut(), &mut count) } != 0 || count == 0 {
        return Vec::new();
    }
    let mut ids = vec![0; count as usize];
    if unsafe { CGGetActiveDisplayList(count, ids.as_mut_ptr(), &mut count) } != 0 {
        return Vec::new();
    }
    ids.truncate(count as usize);
    ids.into_iter()
        .enumerate()
        .map(|(index, id)| Source::Screen {
            id: u64::from(id),
            name: format!("{} {}", crate::i18n::tr("voice.screenShare.screens"), index + 1),
            window: false,
        })
        .collect()
}

pub(super) async fn request_camera_access() -> bool {
    if nokhwa::nokhwa_check() {
        return true;
    }
    let (tx, rx) = tokio::sync::oneshot::channel();
    let tx = Mutex::new(Some(tx));
    nokhwa::nokhwa_initialize(move |granted| {
        if let Some(tx) = tx.lock().unwrap_or_else(|error| error.into_inner()).take() {
            let _ = tx.send(granted);
        }
    });
    rx.await.unwrap_or(false)
}

pub(super) fn request_screen_access() -> bool {
    unsafe { CGPreflightScreenCaptureAccess() || CGRequestScreenCaptureAccess() }
}

struct Camera {
    handle: NonNull<c_void>,
    _callback: Box<FrameCallback>,
}

impl Drop for Camera {
    fn drop(&mut self) {
        // The native close drains the serial delegate queue before Rust drops the closure.
        unsafe { jubbio_camera_close(self.handle.as_ptr()) };
    }
}

pub(super) fn run_camera(
    id: &str,
    limits: VideoLimits,
    stop: &AtomicBool,
    mut frame: FrameCallback,
) -> Result<(), String> {
    unsafe extern "C" fn receive(
        context: *mut c_void,
        pixels: *const u8,
        len: usize,
        width: usize,
        height: usize,
        stride: usize,
    ) {
        // The delegate uses a serial queue, and the pixel buffer is locked for this call.
        unsafe {
            let callback = &mut *context.cast::<FrameCallback>();
            callback(
                std::slice::from_raw_parts(pixels, len),
                width as u32,
                height as u32,
                stride as u32,
            );
        }
    }
    let id = CString::new(id).map_err(|error| error.to_string())?;
    let period = Duration::from_secs_f64(1.0 / f64::from(limits.fps.max(1)));
    let mut next = Instant::now();
    let mut callback: Box<FrameCallback> = Box::new(Box::new(move |pixels, width, height, stride| {
        let now = Instant::now();
        if now >= next {
            next = (next + period).max(now);
            frame(pixels, width, height, stride);
        }
    }));
    let context = (&mut *callback as *mut FrameCallback).cast();
    let handle = NonNull::new(unsafe { jubbio_camera_open(id.as_ptr(), limits.height, receive, context) })
        .ok_or("AVFoundation could not open the camera")?;
    let camera = Camera {
        handle,
        _callback: callback,
    };
    while !stop.load(Ordering::Acquire) && unsafe { jubbio_camera_running(camera.handle.as_ptr()) } {
        std::thread::park_timeout(Duration::from_millis(250));
    }
    Ok(())
}

pub(super) fn run_display(id: u64, limits: VideoLimits, stop: &AtomicBool, frame: FrameCallback) -> Result<(), String> {
    use screencapturekit::{error::SCError, stream::delegate_trait::SCStreamDelegateTrait, SCFrameStatus};
    struct Delegate {
        failed: Arc<AtomicBool>,
        worker: std::thread::Thread,
    }
    impl SCStreamDelegateTrait for Delegate {
        fn did_stop_with_error(&self, error: SCError) {
            eprintln!("voice: ScreenCaptureKit stopped: {error}");
            self.failed.store(true, Ordering::Release);
            self.worker.unpark();
        }
    }
    let display = SCShareableContent::get()
        .map_err(|error| error.to_string())?
        .displays()
        .into_iter()
        .find(|display| u64::from(display.display_id()) == id)
        .ok_or("the selected display is no longer available")?;
    let filter = SCContentFilter::create()
        .with_display(&display)
        .with_excluding_windows(&[])
        .build()
        .map_err(|error| error.to_string())?;
    let (width, height) = limits.fit(display.width(), display.height());
    let config = SCStreamConfiguration::new()
        .with_width(width)
        .with_height(height)
        .with_pixel_format(PixelFormat::BGRA)
        .with_shows_cursor(true)
        .with_minimum_frame_interval(&CMTime::new(1, limits.fps.max(1) as i32));
    let failed = Arc::new(AtomicBool::new(false));
    let delegate = Delegate {
        failed: failed.clone(),
        worker: std::thread::current(),
    };
    let mut stream = SCStream::new_with_delegate(&filter, &config, delegate).map_err(|error| error.to_string())?;
    let frame = Mutex::new(frame);
    stream
        .add_output_handler(
            move |sample: CMSampleBuffer, kind| {
                if !matches!(kind, SCStreamOutputType::Screen)
                    || sample
                        .frame_status()
                        .is_some_and(|status| status != SCFrameStatus::Complete)
                {
                    return;
                }
                let Some(buffer) = sample.pixel_buffer() else { return };
                let Ok(pixels) = buffer.lock(CVPixelBufferLockFlags::READ_ONLY) else {
                    return;
                };
                // BGRA is packed and the read lock keeps its storage valid through conversion.
                if let Some(bytes) = unsafe { pixels.as_slice() } {
                    let mut frame = frame.lock().unwrap_or_else(|error| error.into_inner());
                    frame(
                        bytes,
                        pixels.width() as u32,
                        pixels.height() as u32,
                        pixels.bytes_per_row() as u32,
                    );
                }
            },
            SCStreamOutputType::Screen,
        )
        .map_err(|error| error.to_string())?;
    stream.start_capture().map_err(|error| error.to_string())?;
    while !stop.load(Ordering::Acquire) && !failed.load(Ordering::Acquire) {
        std::thread::park();
    }
    let _ = stream.stop_capture();
    Ok(())
}
