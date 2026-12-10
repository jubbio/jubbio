//! The camera inside a Flatpak sandbox: the camera portal (`org.freedesktop.portal.Camera`) hands over a PipeWire
//! connection that exposes only the cameras the person allowed; frames are read from it with the `pipewire` crate and
//! fed to the same converter as every other source. `nokhwa` opens `/dev/video*` directly, which the sandbox (rightly)
//! does not allow.
//!
//! Only formats whose pixels sit in one plane are negotiated (YUY2, NV12 in a single buffer, BGRx/BGRA, RGB, BGR);
//! a camera that offers only MJPEG is not usable here yet.
use super::{FramePacer, PixelFormat, VideoLimits};
use ashpd::desktop::camera::{self, Camera};
use pipewire as pw;
use pw::{properties::properties, spa};
use std::cell::RefCell;
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;
use std::time::{Duration, Instant};

fn runtime() -> Result<tokio::runtime::Runtime, String> {
    tokio::runtime::Builder::new_current_thread().enable_all().build().map_err(|error| error.to_string())
}

/// Whether the portal reports a camera. Listing must not prompt, so access is only requested when capture starts.
pub fn present() -> bool {
    static CACHE: Mutex<Option<(Instant, bool)>> = Mutex::new(None);
    if let Ok(cache) = CACHE.lock() {
        if let Some((at, value)) = *cache {
            if at.elapsed() < Duration::from_secs(10) {
                return value;
            }
        }
    }
    let value = runtime()
        .and_then(|runtime| {
            runtime.block_on(async {
                let camera = Camera::new().await.map_err(|error| error.to_string())?;
                camera.is_present().await.map_err(|error| error.to_string())
            })
        })
        .unwrap_or(false);
    if let Ok(mut cache) = CACHE.lock() {
        *cache = Some((Instant::now(), value));
    }
    value
}

struct Sample {
    pixels: Vec<u8>,
    width: u32,
    height: u32,
    stride: u32,
    format: PixelFormat,
}

struct State {
    format: spa::param::video::VideoInfoRaw,
    latest: Rc<RefCell<Option<Sample>>>,
}

fn pixel_format(format: spa::param::video::VideoFormat) -> Option<(PixelFormat, u32)> {
    use spa::param::video::VideoFormat as F;
    // the second value is the bytes per pixel of the first plane (NV12: per luma sample)
    Some(match format {
        F::YUY2 => (PixelFormat::Yuy2, 2),
        F::NV12 => (PixelFormat::Nv12, 1),
        F::BGRx | F::BGRA => (PixelFormat::Bgra, 4),
        F::RGB => (PixelFormat::Rgb24, 3),
        F::BGR => (PixelFormat::Bgr24 { bottom_up: false }, 3),
        _ => return None,
    })
}

fn format_request(limits: VideoLimits) -> Result<Vec<u8>, String> {
    use spa::param::video::VideoFormat as F;
    let object = spa::pod::object!(
        spa::utils::SpaTypes::ObjectParamFormat,
        spa::param::ParamType::EnumFormat,
        spa::pod::property!(spa::param::format::FormatProperties::MediaType, Id, spa::param::format::MediaType::Video),
        spa::pod::property!(spa::param::format::FormatProperties::MediaSubtype, Id, spa::param::format::MediaSubtype::Raw),
        spa::pod::property!(
            spa::param::format::FormatProperties::VideoFormat,
            Choice,
            Enum,
            Id,
            F::YUY2,
            F::YUY2,
            F::NV12,
            F::BGRx,
            F::BGRA,
            F::RGB,
            F::BGR
        ),
        spa::pod::property!(
            spa::param::format::FormatProperties::VideoSize,
            Choice,
            Range,
            Rectangle,
            spa::utils::Rectangle { width: limits.width, height: limits.height },
            spa::utils::Rectangle { width: 160, height: 120 },
            spa::utils::Rectangle { width: 4096, height: 4096 }
        ),
        spa::pod::property!(
            spa::param::format::FormatProperties::VideoFramerate,
            Choice,
            Range,
            Fraction,
            spa::utils::Fraction { num: limits.fps, denom: 1 },
            spa::utils::Fraction { num: 1, denom: 1 },
            spa::utils::Fraction { num: 120, denom: 1 }
        ),
    );
    spa::pod::serialize::PodSerializer::serialize(std::io::Cursor::new(Vec::new()), &spa::pod::Value::Object(object))
        .map(|(cursor, _)| cursor.into_inner())
        .map_err(|error| format!("{error:?}"))
}

/// Asks for access, opens the portal's PipeWire remote and returns it with the node of the first camera.
fn open_remote() -> Result<(std::os::fd::OwnedFd, Option<u32>), String> {
    runtime()?.block_on(async {
        let camera = Camera::new().await.map_err(|error| error.to_string())?;
        // The desktop shows its own permission prompt here and fails the request when the person says no.
        camera.request_access().await.map_err(|error| error.to_string())?;
        let remote = camera.open_pipe_wire_remote().await.map_err(|error| error.to_string())?;
        let streams = camera::pipewire_streams(remote.try_clone().map_err(|error| error.to_string())?)
            .await
            .map_err(|error| error.to_string())?;
        Ok((remote, streams.first().map(|stream| stream.node_id())))
    })
}

/// Delivers camera frames to `frame` until `stop`; true when at least one frame was accepted.
pub fn run(limits: VideoLimits, stop: &AtomicBool, frame: &mut impl FnMut(&[u8], u32, u32, u32, PixelFormat) -> bool) -> bool {
    match capture(limits, stop, frame) {
        Ok(delivered) => delivered,
        Err(error) => {
            eprintln!("voice: portal camera: {error}");
            false
        }
    }
}

fn capture(
    limits: VideoLimits,
    stop: &AtomicBool,
    frame: &mut impl FnMut(&[u8], u32, u32, u32, PixelFormat) -> bool,
) -> Result<bool, String> {
    let (remote, node) = open_remote()?;
    if stop.load(Ordering::Acquire) {
        return Ok(false);
    }
    let error = |error: pw::Error| error.to_string();
    pw::init();
    let mainloop = pw::main_loop::MainLoop::new(None).map_err(error)?;
    let context = pw::context::Context::new(&mainloop).map_err(error)?;
    let core = context.connect_fd(remote, None).map_err(error)?;
    let stream = pw::stream::Stream::new(
        &core,
        "jubbio-camera",
        properties! {
            *pw::keys::MEDIA_TYPE => "Video",
            *pw::keys::MEDIA_CATEGORY => "Capture",
            *pw::keys::MEDIA_ROLE => "Camera",
        },
    )
    .map_err(error)?;

    let latest = Rc::new(RefCell::new(None));
    let _listener = stream
        .add_local_listener_with_user_data(State { format: Default::default(), latest: latest.clone() })
        .param_changed(|_, state, id, param| {
            let Some(param) = param else { return };
            if id != spa::param::ParamType::Format.as_raw() {
                return;
            }
            let Ok((media_type, media_subtype)) = spa::param::format_utils::parse_format(param) else { return };
            if media_type != spa::param::format::MediaType::Video || media_subtype != spa::param::format::MediaSubtype::Raw {
                return;
            }
            let _ = state.format.parse(param);
        })
        .process(|stream, state| {
            let Some(mut buffer) = stream.dequeue_buffer() else { return };
            let datas = buffer.datas_mut();
            let Some((format, bytes_per_pixel)) = pixel_format(state.format.format()) else { return };
            let size = state.format.size();
            // a planar format split over several buffers cannot be read as one slice
            if size.width == 0 || size.height == 0 || datas.len() != 1 {
                return;
            }
            let data = &mut datas[0];
            let (offset, length, stride) = (data.chunk().offset() as usize, data.chunk().size() as usize, data.chunk().stride());
            let Some(bytes) = data.data() else { return };
            let Some(end) = offset.checked_add(length).filter(|end| *end <= bytes.len()) else { return };
            let stride = if stride > 0 { stride as u32 } else { size.width * bytes_per_pixel };
            *state.latest.borrow_mut() =
                Some(Sample { pixels: bytes[offset..end].to_vec(), width: size.width, height: size.height, stride, format });
        })
        .register()
        .map_err(error)?;

    let request = format_request(limits)?;
    let mut params = [spa::pod::Pod::from_bytes(&request).ok_or("the camera format request is malformed")?];
    stream
        .connect(
            spa::utils::Direction::Input,
            node,
            pw::stream::StreamFlags::AUTOCONNECT | pw::stream::StreamFlags::MAP_BUFFERS,
            &mut params,
        )
        .map_err(error)?;

    let mut pacer = FramePacer::new(limits.fps);
    let first_frame_deadline = Instant::now() + Duration::from_secs(5);
    let mut delivered = false;
    while !stop.load(Ordering::Acquire) && (delivered || Instant::now() < first_frame_deadline) {
        mainloop.loop_().iterate(Duration::from_millis(50));
        let sample = latest.borrow_mut().take();
        if let Some(sample) = sample {
            if pacer.accept_captured(Instant::now()) {
                delivered |= frame(&sample.pixels, sample.width, sample.height, sample.stride, sample.format);
            }
        }
    }
    let _ = stream.disconnect();
    Ok(delivered)
}
