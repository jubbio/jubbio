//! DirectShow cameras. Virtual cameras (OBS Virtual Camera, AMD Privacy View, most capture-card drivers) are
//! DirectShow filters that Media Foundation never lists, while browsers show them. This module lists the
//! DirectShow video inputs and reads frames through a SampleGrabber and NullRenderer.
//! OBS can provide NV12 directly without relying on an installed RGB converter.
use std::ffi::c_void;
use windows::core::{Interface, GUID};
use windows::Win32::Media::DirectShow::{IAMStreamConfig, IBaseFilter, ICaptureGraphBuilder2, ICreateDevEnum, IGraphBuilder, IMediaControl};
use windows::Win32::Media::MediaFoundation::{AM_MEDIA_TYPE, VIDEOINFOHEADER};
use windows::Win32::System::Com::StructuredStorage::IPropertyBag;
use windows::Win32::System::Com::{CoCreateInstance, CoInitializeEx, CoTaskMemFree, CoUninitialize, IEnumMoniker, IMoniker, CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED};

const CLSID_SYSTEM_DEVICE_ENUM: GUID = GUID::from_u128(0x62BE5D10_60EB_11d0_BD3B_00A0C911CE86);
const CLSID_VIDEO_INPUT_CATEGORY: GUID = GUID::from_u128(0x860BB310_5D01_11d0_BD3B_00A0C911CE86);
const CLSID_FILTER_GRAPH: GUID = GUID::from_u128(0xe436ebb3_524f_11ce_9f53_0020af0ba770);
const CLSID_CAPTURE_GRAPH_BUILDER2: GUID = GUID::from_u128(0xBF87B6E1_8C27_11d0_B3F0_00AA003761C5);
const CLSID_SAMPLE_GRABBER: GUID = GUID::from_u128(0xC1F400A0_3F08_11d3_9F0B_006008039E37);
const CLSID_NULL_RENDERER: GUID = GUID::from_u128(0xC1F400A4_3F08_11d3_9F0B_006008039E37);
const IID_ISAMPLE_GRABBER: GUID = GUID::from_u128(0x6B652FFF_11FE_4fce_92AD_0266B5D7C78F);
const PIN_CATEGORY_CAPTURE: GUID = GUID::from_u128(0xfb6c4281_0353_11d1_905f_0000c0cc16ba);
const MEDIATYPE_VIDEO: GUID = GUID::from_u128(0x73646976_0000_0010_8000_00AA00389B71);
const MEDIASUBTYPE_RGB24: GUID = GUID::from_u128(0xe436eb7d_524f_11ce_9f53_0020af0ba770);
const MEDIASUBTYPE_NV12: GUID = GUID::from_u128(0x3231564e_0000_0010_8000_00AA00389B71);
const FORMAT_VIDEO_INFO: GUID = GUID::from_u128(0x05589f80_c356_11ce_bf01_00aa0055595a);

struct ComApartment(bool);
impl ComApartment {
    fn enter() -> Self {
        Self(unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) }.is_ok())
    }
}
impl Drop for ComApartment {
    fn drop(&mut self) {
        if self.0 { unsafe { CoUninitialize() }; }
    }
}

fn monikers() -> Option<IEnumMoniker> {
    unsafe {
        let dev: ICreateDevEnum = CoCreateInstance(&CLSID_SYSTEM_DEVICE_ENUM, None, CLSCTX_INPROC_SERVER).ok()?;
        let mut list = None;
        dev.CreateClassEnumerator(&CLSID_VIDEO_INPUT_CATEGORY, &mut list, 0).ok()?;
        list
    }
}

fn friendly_name(moniker: &IMoniker) -> Option<String> {
    unsafe {
        let bag: IPropertyBag = moniker.BindToStorage(None, None).ok()?;
        let mut value = windows::core::VARIANT::default();
        bag.Read(windows::core::w!("FriendlyName"), &mut value, None).ok()?;
        windows::core::BSTR::try_from(&value).ok().map(|name| name.to_string()).filter(|name| !name.is_empty())
    }
}

/// The friendly names of every DirectShow video input device.
pub fn list() -> Vec<String> {
    let _com = ComApartment::enter();
    let Some(list) = monikers() else { return Vec::new() };
    let mut names = Vec::new();
    unsafe {
        loop {
            let mut slot = [None];
            let mut fetched = 0u32;
            if list.Next(&mut slot, Some(&mut fetched)).is_err() || fetched == 0 {
                break;
            }
            if let Some(name) = slot[0].take().and_then(|moniker| friendly_name(&moniker)) {
                names.push(name);
            }
        }
    }
    names
}

fn open_filter(name: &str) -> Option<IBaseFilter> {
    let list = monikers()?;
    unsafe {
        loop {
            let mut slot = [None];
            let mut fetched = 0u32;
            if list.Next(&mut slot, Some(&mut fetched)).is_err() || fetched == 0 {
                return None;
            }
            let moniker = slot[0].take()?;
            if friendly_name(&moniker).is_some_and(|candidate| candidate.eq_ignore_ascii_case(name)) {
                return moniker.BindToObject::<_, _, IBaseFilter>(None, None).ok();
            }
        }
    }
}

/// `ISampleGrabber` (qedit.h is not part of the Windows metadata), reduced to the calls used here.
#[repr(C)]
struct SampleGrabberVtbl {
    query_interface: usize,
    add_ref: unsafe extern "system" fn(*mut c_void) -> u32,
    release: unsafe extern "system" fn(*mut c_void) -> u32,
    set_one_shot: unsafe extern "system" fn(*mut c_void, i32) -> windows::core::HRESULT,
    set_media_type: unsafe extern "system" fn(*mut c_void, *const AM_MEDIA_TYPE) -> windows::core::HRESULT,
    get_connected_media_type: unsafe extern "system" fn(*mut c_void, *mut AM_MEDIA_TYPE) -> windows::core::HRESULT,
    set_buffer_samples: unsafe extern "system" fn(*mut c_void, i32) -> windows::core::HRESULT,
    get_current_buffer: unsafe extern "system" fn(*mut c_void, *mut i32, *mut i32) -> windows::core::HRESULT,
}

struct SampleGrabber(*mut c_void);

impl SampleGrabber {
    fn vtbl(&self) -> &SampleGrabberVtbl {
        unsafe { &**(self.0 as *mut *const SampleGrabberVtbl) }
    }
}

impl Drop for SampleGrabber {
    fn drop(&mut self) {
        unsafe {
            (self.vtbl().release)(self.0);
        }
    }
}

/// An open DirectShow camera that lends its buffered BGR24 sample without a pixel copy.
/// The largest width or height a camera may deliver (8K); a driver reports its own sizes, and a frame
/// is allocated as width × height × 4.
const MAX_SIDE: u32 = 8192;
/// The most one raw frame may be (RGB24 of the largest size, with room for row padding).
const MAX_FRAME_BYTES: u64 = (MAX_SIDE as u64) * (MAX_SIDE as u64) * 4;

pub struct Camera {
    control: IMediaControl,
    grabber: SampleGrabber,
    width: u32,
    height: u32,
    bottom_up: bool,
    nv12: bool,
    buffer: Vec<u8>,
    _com: ComApartment,
}

pub struct Frame<'a> {
    pub width: u32,
    pub height: u32,
    pub stride: u32,
    pub bottom_up: bool,
    pub nv12: bool,
    pub pixels: &'a [u8],
}

impl Camera {
    /// Opens the camera called `name`, preferring the mode closest to `width`×`height`.
    pub fn open(name: &str, width: u32, height: u32, fps: u32) -> Option<Self> {
        let formats = if is_obs(name) { [true, false] } else { [false, true] };
        formats.into_iter().find_map(|nv12| Self::open_format(name, width, height, fps, nv12))
    }

    fn open_format(name: &str, width: u32, height: u32, fps: u32, nv12: bool) -> Option<Self> {
        let com = ComApartment::enter();
        unsafe {
            let capture = open_filter(name)?;
            let graph: IGraphBuilder = CoCreateInstance(&CLSID_FILTER_GRAPH, None, CLSCTX_INPROC_SERVER).map_err(|e| eprintln!("voice: dshow open failed at line {}: {e}", line!())).ok()?;
            let builder: ICaptureGraphBuilder2 = CoCreateInstance(&CLSID_CAPTURE_GRAPH_BUILDER2, None, CLSCTX_INPROC_SERVER).map_err(|e| eprintln!("voice: dshow open failed at line {}: {e}", line!())).ok()?;
            builder.SetFiltergraph(&graph).map_err(|e| eprintln!("voice: dshow open failed at line {}: {e}", line!())).ok()?;
            graph.AddFilter(&capture, windows::core::w!("camera")).map_err(|e| eprintln!("voice: dshow open failed at line {}: {e}", line!())).ok()?;

            let grabber_filter: IBaseFilter = CoCreateInstance(&CLSID_SAMPLE_GRABBER, None, CLSCTX_INPROC_SERVER).map_err(|e| eprintln!("voice: dshow open failed at line {}: {e}", line!())).ok()?;
            graph.AddFilter(&grabber_filter, windows::core::w!("grabber")).map_err(|e| eprintln!("voice: dshow open failed at line {}: {e}", line!())).ok()?;
            let mut raw = std::ptr::null_mut();
            grabber_filter.query(&IID_ISAMPLE_GRABBER, &mut raw).ok().ok()?;
            if raw.is_null() {
                return None;
            }
            let grabber = SampleGrabber(raw);
            let mut wanted: AM_MEDIA_TYPE = std::mem::zeroed();
            wanted.majortype = MEDIATYPE_VIDEO;
            wanted.subtype = if nv12 { MEDIASUBTYPE_NV12 } else { MEDIASUBTYPE_RGB24 };
            wanted.formattype = FORMAT_VIDEO_INFO;
            (grabber.vtbl().set_media_type)(grabber.0, &wanted).ok().ok()?;
            (grabber.vtbl().set_buffer_samples)(grabber.0, 1).ok().ok()?;
            (grabber.vtbl().set_one_shot)(grabber.0, 0).ok().ok()?;

            // Let OBS negotiate its own native output. Some virtual filters tolerate
            // rendering the default format but reject changes through IAMStreamConfig.
            if !is_obs(name) {
                choose_mode(&builder, &capture, width, height, fps);
            }

            let null: IBaseFilter = CoCreateInstance(&CLSID_NULL_RENDERER, None, CLSCTX_INPROC_SERVER).map_err(|e| eprintln!("voice: dshow open failed at line {}: {e}", line!())).ok()?;
            graph.AddFilter(&null, windows::core::w!("sink")).map_err(|e| eprintln!("voice: dshow open failed at line {}: {e}", line!())).ok()?;
            builder
                .RenderStream(Some(&PIN_CATEGORY_CAPTURE), &MEDIATYPE_VIDEO, &capture, &grabber_filter, &null)
                .map_err(|e| eprintln!("voice: dshow open failed at line {}: {e}", line!())).ok()?;

            let mut connected: AM_MEDIA_TYPE = std::mem::zeroed();
            (grabber.vtbl().get_connected_media_type)(grabber.0, &mut connected).ok().ok()?;
            if connected.pbFormat.is_null() || (connected.cbFormat as usize) < std::mem::size_of::<VIDEOINFOHEADER>() {
                CoTaskMemFree(Some(connected.pbFormat.cast()));
                return None;
            }
            let header = &*(connected.pbFormat as *const VIDEOINFOHEADER);
            let (w, h) = (header.bmiHeader.biWidth, header.bmiHeader.biHeight);
            let bottom_up = !nv12 && h > 0;
            CoTaskMemFree(Some(connected.pbFormat as *const c_void));
            if w <= 0 || h == 0 || w as u32 > MAX_SIDE || h.unsigned_abs() > MAX_SIDE {
                return None;
            }
            let control: IMediaControl = graph.cast().map_err(|e| eprintln!("voice: dshow open failed at line {}: {e}", line!())).ok()?;
            control.Run().map_err(|e| eprintln!("voice: dshow open failed at line {}: {e}", line!())).ok()?;
            Some(Self { control, grabber, width: w as u32, height: h.unsigned_abs(), bottom_up, nv12, buffer: Vec::new(), _com: com })
        }
    }

    /// The newest sample, borrowed until the next read.
    pub fn frame(&mut self) -> Option<Frame<'_>> {
        unsafe {
            let mut size = 0i32;
            let hr = (self.grabber.vtbl().get_current_buffer)(self.grabber.0, &mut size, std::ptr::null_mut());
            if hr.is_err() || size <= 0 || size as u64 > MAX_FRAME_BYTES {
                return None;
            }
            self.buffer.resize(size as usize, 0);
            let hr = (self.grabber.vtbl().get_current_buffer)(self.grabber.0, &mut size, self.buffer.as_mut_ptr() as *mut i32);
            if hr.is_err() {
                return None;
            }
        }
        let (w, h) = (self.width as usize, self.height as usize);
        let (stride, rows) = if self.nv12 {
            (w, h + h.div_ceil(2))
        } else {
            ((w * 3 + 3) & !3, h)
        };
        let length = stride * rows;
        if self.buffer.len() < length {
            return None;
        }
        Some(Frame { width: self.width, height: self.height, stride: stride as u32, bottom_up: self.bottom_up, nv12: self.nv12, pixels: &self.buffer[..length] })
    }
}

pub(super) fn is_obs(name: &str) -> bool {
    name.trim().eq_ignore_ascii_case("OBS Virtual Camera")
}

impl Drop for Camera {
    fn drop(&mut self) {
        unsafe {
            let _ = self.control.Stop();
        }
    }
}

/// Picks the camera mode nearest to the wanted size (never below it when a larger one exists) before the graph connects.
unsafe fn choose_mode(builder: &ICaptureGraphBuilder2, capture: &IBaseFilter, width: u32, height: u32, fps: u32) {
    let mut raw = std::ptr::null_mut();
    if builder
        .FindInterface(Some(&PIN_CATEGORY_CAPTURE), Some(&MEDIATYPE_VIDEO), capture, &IAMStreamConfig::IID, &mut raw)
        .is_err()
        || raw.is_null()
    {
        return;
    }
    let config: IAMStreamConfig = IAMStreamConfig::from_raw(raw);
    let (mut count, mut size) = (0i32, 0i32);
    if config.GetNumberOfCapabilities(&mut count, &mut size).is_err() || count <= 0 || size <= 0 {
        return;
    }
    let mut caps = vec![0u8; size as usize];
    let mut best: Option<(u64, *mut AM_MEDIA_TYPE)> = None;
    for index in 0..count {
        let mut media: *mut AM_MEDIA_TYPE = std::ptr::null_mut();
        if config.GetStreamCaps(index, &mut media, caps.as_mut_ptr()).is_err() || media.is_null() {
            continue;
        }
        let mode = &*media;
        let usable = mode.majortype == MEDIATYPE_VIDEO
            && mode.formattype == FORMAT_VIDEO_INFO
            && !mode.pbFormat.is_null()
            && mode.cbFormat as usize >= std::mem::size_of::<VIDEOINFOHEADER>();
        let mut keep = false;
        if usable {
            let header = &mut *(mode.pbFormat as *mut VIDEOINFOHEADER);
            let (w, h) = (header.bmiHeader.biWidth.unsigned_abs(), header.bmiHeader.biHeight.unsigned_abs());
            // a driver that offers an absurd size is not asked for it
            if w > MAX_SIDE || h > MAX_SIDE {
                free_type(media);
                continue;
            }
            // smaller than asked costs double, so a larger mode wins over a smaller one at equal distance
            let wanted_interval = 10_000_000 / i64::from(fps.max(1));
            // Ask the driver for the requested frame interval, within the mode's supported range.
            if caps.len() >= std::mem::size_of::<windows::Win32::Media::DirectShow::VIDEO_STREAM_CONFIG_CAPS>() {
                let range = std::ptr::read_unaligned(caps.as_ptr().cast::<windows::Win32::Media::DirectShow::VIDEO_STREAM_CONFIG_CAPS>());
                if range.MinFrameInterval > 0 && range.MaxFrameInterval >= range.MinFrameInterval {
                    header.AvgTimePerFrame = wanted_interval.clamp(range.MinFrameInterval, range.MaxFrameInterval);
                }
            }
            let actual_fps = if header.AvgTimePerFrame > 0 { (10_000_000 / header.AvgTimePerFrame) as u32 } else { 0 };
            let distance = (u64::from(w.abs_diff(width)) + u64::from(h.abs_diff(height))) * if w < width || h < height { 2 } else { 1 }
                + u64::from(actual_fps.abs_diff(fps)) * 100;
            if best.map(|(current, _)| distance < current).unwrap_or(true) {
                if let Some((_, old)) = best.replace((distance, media)) {
                    free_type(old);
                }
                keep = true;
            }
        }
        if !keep {
            free_type(media);
        }
    }
    if let Some((_, media)) = best {
        let _ = config.SetFormat(media);
        free_type(media);
    }
}

unsafe fn free_type(media: *mut AM_MEDIA_TYPE) {
    if media.is_null() {
        return;
    }
    if !(*media).pbFormat.is_null() {
        CoTaskMemFree(Some((*media).pbFormat as *const c_void));
    }
    CoTaskMemFree(Some(media as *const c_void));
}

#[cfg(test)]
mod tests {
    /// Run by hand with a camera present: prints the DirectShow devices and a frame size from each.
    #[test]
    #[ignore]
    fn read_a_frame_from_every_camera() {
        let names = super::list();
        println!("DSHOW cameras: {names:?}");
        for name in names {
            match super::Camera::open(&name, 1280, 720, 30) {
                Some(mut camera) => {
                    let mut got = None;
                    for _ in 0..40 {
                        if let Some(frame) = camera.frame() {
                            got = Some((frame.width, frame.height, frame.pixels.len()));
                            break;
                        }
                        std::thread::sleep(std::time::Duration::from_millis(100));
                    }
                    println!("DSHOW {name}: opened, frame {got:?}");
                }
                None => println!("DSHOW {name}: could not open"),
            }
        }
    }
}
