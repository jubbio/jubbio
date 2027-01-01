//! A presentation-only window. Only the local source picker can choose its
//! target. The native thread sees normalised vertices, never peer messages.
use super::{
    capture::Source,
    pen::{Ink, TTL},
};
use std::{
    ffi::c_void,
    sync::{Arc, Condvar, Mutex},
    thread,
    time::Duration,
};

#[repr(C)]
struct Vertex {
    x: u16,
    y: u16,
    first: u8,
    alpha: u8,
}

unsafe extern "C" {
    fn jubbio_ink_bind(source: u64, window: i32, pid: *mut u32) -> usize;
    fn jubbio_ink_create(handle: usize, pid: u32) -> *mut c_void;
    fn jubbio_ink_paint(view: *mut c_void, data: *const Vertex, count: usize, dirty: i32);
    fn jubbio_ink_close(view: *mut c_void);
}

#[derive(Default)]
struct Frame {
    latest: Option<Ink>,
    closed: bool,
}
type Mailbox = Arc<(Mutex<Frame>, Condvar)>;

pub(super) struct Overlay {
    handle: usize,
    pid: u32,
    worker: Option<Mailbox>,
}

impl Overlay {
    pub(super) fn new(source: &Source) -> Option<Self> {
        let Source::Screen { id, window, .. } = source else {
            return None;
        };
        let mut pid = 0;
        // Resolve once, when the publication starts. A display index must not
        // silently start targeting a different monitor after hot-plug.
        let handle = unsafe { jubbio_ink_bind(*id, i32::from(*window), &mut pid) };
        (handle != 0).then_some(Self {
            handle,
            pid,
            worker: None,
        })
    }
    pub(super) fn show(&mut self, ink: &Ink) {
        if self.worker.is_none() {
            let (handle, pid) = (self.handle, self.pid);
            let shared = Mailbox::default();
            let receiver = shared.clone();
            if thread::Builder::new()
                .name("screen-ink".into())
                .spawn(move || run(handle, pid, receiver))
                .is_err()
            {
                return;
            }
            self.worker = Some(shared);
        }
        if let Some(shared) = &self.worker {
            shared.0.lock().unwrap_or_else(|p| p.into_inner()).latest = Some(ink.clone());
            shared.1.notify_one();
        }
    }
    pub(super) fn clear(&mut self) {
        if let Some(shared) = self.worker.take() {
            let mut frame = shared.0.lock().unwrap_or_else(|p| p.into_inner());
            frame.closed = true;
            frame.latest = None;
            shared.1.notify_one();
        }
    }
}

impl Drop for Overlay {
    fn drop(&mut self) {
        self.clear();
    }
}

fn run(handle: usize, pid: u32, shared: Mailbox) {
    // The HWND, GDI resources and message queue stay on their owning thread.
    // A slow compositor can only overwrite one pending frame.
    let mut ink = Ink::default();
    let mut vertices = Vec::new();
    let mut native: *mut c_void = std::ptr::null_mut();
    loop {
        let guard = shared.0.lock().unwrap_or_else(|p| p.into_inner());
        let mut frame = if native.is_null() && guard.latest.is_none() && !guard.closed {
            shared
                .1
                .wait_while(guard, |f| f.latest.is_none() && !f.closed)
                .unwrap_or_else(|p| p.into_inner())
        } else {
            guard
        };
        if frame.closed {
            break;
        }
        let paint_start = std::time::Instant::now();
        let changed = frame.latest.is_some();
        if let Some(next) = frame.latest.take() {
            ink = next;
        }
        drop(frame);

        if ink.back().is_none_or(|last| last.time.elapsed() >= TTL) {
            if !native.is_null() {
                unsafe { jubbio_ink_close(native) };
                native = std::ptr::null_mut();
            }
            ink = Ink::default();
            continue;
        }
        if native.is_null() {
            native = unsafe { jubbio_ink_create(handle, pid) };
            if native.is_null() {
                break;
            }
        }
        let fading = ink.iter().any(|chunk| {
            let remaining = TTL.saturating_sub(chunk.time.elapsed());
            !remaining.is_zero() && remaining <= Duration::from_millis(600)
        });
        // The native compositor also tracks movement of a shared window.
        let dirty = changed || fading || ink.front().is_some_and(|c| c.time.elapsed() >= TTL);
        if dirty {
            vertices.clear();
            for chunk in ink.iter() {
                let alpha = (chunk.opacity() * 255.).round() as u8;
                if alpha == 0 {
                    continue;
                }
                vertices.extend(chunk.points.iter().enumerate().map(|(i, p)| Vertex {
                    x: p[0],
                    y: p[1],
                    first: u8::from(i == 0),
                    alpha,
                }));
            }
        }
        unsafe {
            jubbio_ink_paint(native, vertices.as_ptr(), vertices.len(), i32::from(dirty));
        }
        // Coalesce concurrent writers to at most 50 composed frames/s.
        // A revocation still wakes and closes the native surface immediately.
        let guard = shared.0.lock().unwrap_or_else(|p| p.into_inner());
        let budget = Duration::from_millis(20).saturating_sub(paint_start.elapsed());
        let (guard, _) = shared
            .1
            .wait_timeout_while(guard, budget, |f| !f.closed)
            .unwrap_or_else(|p| p.into_inner());
        let delay = Duration::from_millis(if pid != 0 || fading { 24 } else { 90 })
            .saturating_sub(paint_start.elapsed());
        let _wait = shared
            .1
            .wait_timeout_while(guard, delay, |f| f.latest.is_none() && !f.closed);
    }
    if !native.is_null() {
        unsafe { jubbio_ink_close(native) };
    }
}
