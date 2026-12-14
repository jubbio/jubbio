//! One anonymous shared mapping per share. Only the spawned process is
//! given a handle. A full slot drops a preview, never an encoded frame.
use livekit::webrtc::video_frame::{I420Buffer, VideoBuffer};
#[cfg(windows)]
use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
use std::{
    io,
    sync::atomic::{AtomicU32, Ordering},
};
#[cfg(windows)]
use windows_sys::Win32::{
    Foundation::{DuplicateHandle, DUPLICATE_SAME_ACCESS, INVALID_HANDLE_VALUE},
    System::{Memory::*, Threading::GetCurrentProcess},
};

const BYTES: usize = 3840 * 2160 * 3 / 2;
const HEADER: usize = 4;

#[cfg(unix)]
pub(super) struct Slot(super::unix::Mapping);

#[cfg(unix)]
impl Slot {
    pub(super) fn launch(cmd: std::process::Command) -> io::Result<(std::process::Child, Self, usize)> {
        let (child, map, handle) = super::unix::Mapping::launch(cmd, HEADER + BYTES, rand::random())?;
        Ok((child, Self(map), handle))
    }

    pub(super) fn open(handle: usize) -> io::Result<Self> {
        super::unix::Mapping::open(handle, HEADER + BYTES).map(Self)
    }

    fn address(&self) -> *mut u8 {
        self.0.address()
    }
}

#[cfg(windows)]
pub(super) struct Slot(MEMORY_MAPPED_VIEW_ADDRESS);

// Each view has one owner. Ownership of the payload alternates between
// processes via the aligned, lock-free atomic at the start of the mapping.
#[cfg(windows)]
unsafe impl Send for Slot {}

#[cfg(windows)]
impl Slot {
    fn address(&self) -> *mut u8 {
        self.0.Value.cast()
    }
    pub(super) fn create(child: &std::process::Child) -> io::Result<(Self, usize)> {
        unsafe {
            let map = CreateFileMappingW(
                INVALID_HANDLE_VALUE,
                std::ptr::null(),
                PAGE_READWRITE,
                0,
                (HEADER + BYTES) as u32,
                std::ptr::null(),
            );
            if map.is_null() {
                return Err(io::Error::last_os_error());
            }
            let map = OwnedHandle::from_raw_handle(map);
            let slot = Self::open(map.as_raw_handle() as usize)?;
            let mut remote = std::ptr::null_mut();
            if DuplicateHandle(
                GetCurrentProcess(),
                map.as_raw_handle(),
                child.as_raw_handle(),
                &mut remote,
                0,
                0,
                DUPLICATE_SAME_ACCESS,
            ) == 0
            {
                return Err(io::Error::last_os_error());
            }
            Ok((slot, remote as usize))
        }
    }

    pub(super) fn open(handle: usize) -> io::Result<Self> {
        // The duplicate in the child lives until process termination.
        let view = unsafe { MapViewOfFile(handle as _, FILE_MAP_WRITE, 0, 0, HEADER + BYTES) };
        if view.Value.is_null() {
            return Err(io::Error::last_os_error());
        }
        Ok(Self(view))
    }
}

impl Slot {
    fn full(&self) -> &AtomicU32 {
        unsafe { &*self.address().cast::<AtomicU32>() }
    }

    fn valid(w: u32, h: u32) -> bool {
        (2..=3840).contains(&w) && (2..=2160).contains(&h) && w % 2 == 0 && h % 2 == 0
    }

    pub(super) fn write(&mut self, image: &I420Buffer) -> bool {
        let (w, h) = (image.width(), image.height());
        if !Self::valid(w, h) || self.full().load(Ordering::Acquire) != 0 {
            return false;
        }
        let (y, u, v) = image.data();
        let (sy, su, sv) = image.strides();
        let mut pos = 0;
        let bytes = unsafe { std::slice::from_raw_parts_mut(self.address().add(HEADER), BYTES) };
        for (plane, stride, width, height) in [(y, sy, w, h), (u, su, w / 2, h / 2), (v, sv, w / 2, h / 2)] {
            let n = width as usize;
            if stride == width {
                let size = n * height as usize;
                bytes[pos..pos + size].copy_from_slice(&plane[..size]);
                pos += size;
                continue;
            }
            for row in plane.chunks_exact(stride as usize).take(height as usize) {
                bytes[pos..pos + n].copy_from_slice(&row[..n]);
                pos += n;
            }
        }
        if pos != (w * h * 3 / 2) as usize {
            return false;
        }
        self.full().store(1, Ordering::Release);
        true
    }

    pub(super) fn read(&mut self, w: u32, h: u32) -> Option<I420Buffer> {
        if !Self::valid(w, h) || self.full().load(Ordering::Acquire) != 1 {
            return None;
        }
        let mut image = I420Buffer::new(w, h);
        let (sy, su, sv) = image.strides();
        let (y, u, v) = image.data_mut();
        let bytes = unsafe { std::slice::from_raw_parts(self.address().add(HEADER), BYTES) };
        let mut pos = 0;
        for (plane, stride, width, height) in [(y, sy, w, h), (u, su, w / 2, h / 2), (v, sv, w / 2, h / 2)] {
            let n = width as usize;
            if stride == width {
                let size = n * height as usize;
                plane[..size].copy_from_slice(&bytes[pos..pos + size]);
                pos += size;
                continue;
            }
            for row in plane.chunks_exact_mut(stride as usize).take(height as usize) {
                row[..n].copy_from_slice(&bytes[pos..pos + n]);
                pos += n;
            }
        }
        self.full().store(0, Ordering::Release);
        Some(image)
    }
}

#[cfg(windows)]
impl Drop for Slot {
    fn drop(&mut self) {
        unsafe {
            UnmapViewOfFile(self.0);
        }
    }
}

#[cfg(all(windows, test))]
#[test]
fn preview_backpressure_and_plane_boundaries() {
    let handle = unsafe {
        CreateFileMappingW(
            INVALID_HANDLE_VALUE,
            std::ptr::null(),
            PAGE_READWRITE,
            0,
            (HEADER + BYTES) as u32,
            std::ptr::null(),
        )
    };
    assert!(!handle.is_null());
    let handle = unsafe { OwnedHandle::from_raw_handle(handle) };
    let mut sender = Slot::open(handle.as_raw_handle() as usize).unwrap();
    let mut reader = Slot::open(handle.as_raw_handle() as usize).unwrap();
    for (w, h) in [(1280, 720), (1920, 1080), (3840, 2160)] {
        assert!(reader.read(w, h).is_none());
        let mut original = I420Buffer::new(w, h);
        let (y, u, v) = original.data_mut();
        y.fill(36);
        u.fill(47);
        v.fill(183);
        assert!(sender.write(&original));
        assert!(!sender.write(&original));
        assert!(reader.read(w + 1, h).is_none());
        let decoded = reader.read(w, h).unwrap();
        assert_eq!(decoded.data(), original.data());
    }
}

#[cfg(all(unix, test))]
#[test]
fn inherited_preview_from_an_independent_process() {
    use std::io::Write;
    use std::process::{Command, Stdio};
    let mut cmd = Command::new(std::env::current_exe().unwrap());
    cmd.args([
        "--ignored",
        "--exact",
        "voice::engine::share_process::preview::inherited_preview_child",
        "--nocapture",
    ])
    .stdin(Stdio::piped())
    .stdout(Stdio::null());
    let (mut child, mut slot, fd) = Slot::launch(cmd).unwrap();
    assert_ne!(child.id(), std::process::id());
    child.stdin.take().unwrap().write_all(&fd.to_ne_bytes()).unwrap();
    assert!(child.wait().unwrap().success());
    let frame = slot.read(3840, 2160).expect("child must publish one frame");
    let (y, u, v) = frame.data();
    assert_eq!((y[0], y[y.len() - 1], u[0], v[0]), (63, 63, 102, 240));
    assert!(slot.read(3840, 2160).is_none());
}

#[cfg(all(unix, test))]
#[test]
#[ignore = "subprocess entry for the shared preview test"]
fn inherited_preview_child() {
    use std::io::Read;
    let mut data = [0u8; std::mem::size_of::<usize>()];
    std::io::stdin().read_exact(&mut data).unwrap();
    let mut slot = Slot::open(usize::from_ne_bytes(data)).unwrap();
    let mut frame = I420Buffer::new(3840, 2160);
    let (y, u, v) = frame.data_mut();
    y.fill(63);
    u.fill(102);
    v.fill(240);
    assert!(slot.write(&frame));
    assert!(!slot.write(&frame));
}
