//! The updater's window: a layered, borderless window that shows the frames `render.rs` draws (per-pixel alpha, so the card has
//! soft corners and a shadow). The update runs on a worker thread; the window only draws what the worker reports.
use crate::apply::{self, Phase, Reporter};
use crate::render::{self, Bar, View};
use crate::text::{self, Text};
use crate::Args;
use std::ptr::{null, null_mut};
use std::sync::atomic::{AtomicI32, AtomicIsize, Ordering};
use std::sync::{Mutex, OnceLock};
use std::time::Duration;
use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, SIZE, WPARAM};
use windows_sys::Win32::Graphics::Gdi::{
    CreateCompatibleDC, CreateDIBSection, DeleteDC, GetDC, ReleaseDC, SelectObject, BITMAPINFO, BITMAPINFOHEADER, BLENDFUNCTION, DIB_RGB_COLORS,
};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::HiDpi::{GetDpiForSystem, SetProcessDpiAwarenessContext, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, GetMessageW, GetSystemMetrics, LoadCursorW, LoadImageW, PostMessageW, PostQuitMessage,
    RegisterClassW, SetTimer, ShowWindow, TranslateMessage, UpdateLayeredWindow, IDC_ARROW, IMAGE_ICON, LR_DEFAULTCOLOR, MSG, SM_CXSCREEN, SM_CYSCREEN, SW_SHOW,
    ULW_ALPHA, WM_APP, WM_CLOSE, WM_CREATE, WM_DESTROY, WM_NCHITTEST, WM_TIMER, WNDCLASSW, WS_EX_APPWINDOW, WS_EX_LAYERED, WS_POPUP,
};

const QUIT: u32 = WM_APP + 1;

struct Shared {
    phase: Phase,
    /// Where the bar is going (`None`: the length is unknown, a block slides along instead).
    goal: Option<f32>,
    shown: f32,
    tick: u32,
}

struct Style {
    text: &'static Text,
    versions: String,
}

static SHARED: OnceLock<Mutex<Shared>> = OnceLock::new();
static STYLE: OnceLock<Style> = OnceLock::new();
/// 100 = 96 dpi.
static SCALE: AtomicI32 = AtomicI32::new(100);
static EXIT: AtomicI32 = AtomicI32::new(0);
/// The reused bitmap of the layered window: its device context, its pixels and its size.
static SURFACE_DC: AtomicIsize = AtomicIsize::new(0);
static SURFACE_BITS: AtomicIsize = AtomicIsize::new(0);
static SURFACE_SIZE: AtomicIsize = AtomicIsize::new(0);

fn shared() -> &'static Mutex<Shared> {
    SHARED.get_or_init(|| Mutex::new(Shared { phase: Phase::Waiting, goal: None, shown: 0.0, tick: 0 }))
}

fn scale() -> f32 {
    SCALE.load(Ordering::Relaxed) as f32 / 100.0
}

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain(std::iter::once(0)).collect()
}

struct WindowReporter;

impl Reporter for WindowReporter {
    fn phase(&self, phase: Phase) {
        if let Ok(mut state) = shared().lock() {
            state.phase = phase;
        }
    }

    fn progress(&self, fraction: Option<f32>) {
        if let Ok(mut state) = shared().lock() {
            state.goal = fraction.map(|value| value.clamp(0.0, 1.0));
        }
    }
}

struct Quiet;
impl Reporter for Quiet {
    fn phase(&self, _: Phase) {}
    fn progress(&self, _: Option<f32>) {}
}

pub fn run_silent(args: &Args) -> i32 {
    if apply::run(&args.job, &Quiet).is_ok() { 0 } else { 1 }
}

/// Draws the current state into the layered window.
unsafe fn present(hwnd: HWND) {
    let Some(style) = STYLE.get() else { return };
    let (phase, goal, shown, tick) = match shared().lock() {
        Ok(state) => (state.phase.clone(), state.goal, state.shown, state.tick),
        Err(_) => return,
    };
    let failed = matches!(phase, Phase::Failed(_));
    let view = View {
        title: if failed { style.text.failed } else { style.text.title },
        line: style.text.line(&phase),
        versions: &style.versions,
        failed,
        bar: match goal {
            Some(_) => Bar::Done(shown),
            None => Bar::Sliding(tick),
        },
    };
    let Some(pixmap) = render::frame(&view, scale()) else { return };
    let (w, h) = (pixmap.width() as i32, pixmap.height() as i32);

    let screen = GetDC(null_mut());
    let size_key = ((w as isize) << 16) | h as isize;
    if SURFACE_DC.load(Ordering::Relaxed) == 0 || SURFACE_SIZE.load(Ordering::Relaxed) != size_key {
        let old = SURFACE_DC.swap(0, Ordering::Relaxed);
        if old != 0 {
            DeleteDC(old as _);
        }
        let dc = CreateCompatibleDC(screen);
        let mut info: BITMAPINFO = std::mem::zeroed();
        info.bmiHeader = BITMAPINFOHEADER {
            biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: w,
            biHeight: -h, // top-down
            biPlanes: 1,
            biBitCount: 32,
            biCompression: 0,
            biSizeImage: 0,
            biXPelsPerMeter: 0,
            biYPelsPerMeter: 0,
            biClrUsed: 0,
            biClrImportant: 0,
        };
        let mut bits: *mut core::ffi::c_void = null_mut();
        let bitmap = CreateDIBSection(screen, &info, DIB_RGB_COLORS, &mut bits, null_mut(), 0);
        if bitmap.is_null() || bits.is_null() {
            DeleteDC(dc);
            ReleaseDC(null_mut(), screen);
            return;
        }
        SelectObject(dc, bitmap);
        SURFACE_DC.store(dc as isize, Ordering::Relaxed);
        SURFACE_BITS.store(bits as isize, Ordering::Relaxed);
        SURFACE_SIZE.store(size_key, Ordering::Relaxed);
    }
    let dc = SURFACE_DC.load(Ordering::Relaxed);
    let bits = SURFACE_BITS.load(Ordering::Relaxed) as *mut u8;
    // premultiplied RGBA → premultiplied BGRA
    let source = pixmap.data();
    let target = std::slice::from_raw_parts_mut(bits, source.len());
    for (to, from) in target.chunks_exact_mut(4).zip(source.chunks_exact(4)) {
        to[0] = from[2];
        to[1] = from[1];
        to[2] = from[0];
        to[3] = from[3];
    }
    let size = SIZE { cx: w, cy: h };
    let origin = POINT { x: 0, y: 0 };
    let blend = BLENDFUNCTION { BlendOp: 0, BlendFlags: 0, SourceConstantAlpha: 255, AlphaFormat: 1 };
    UpdateLayeredWindow(hwnd, screen, null(), &size, dc as _, &origin, 0, &blend, ULW_ALPHA);
    ReleaseDC(null_mut(), screen);
}

unsafe extern "system" fn procedure(hwnd: HWND, message: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    match message {
        WM_CREATE => {
            SetTimer(hwnd, 1, 16, None);
            0
        }
        WM_TIMER => {
            if let Ok(mut state) = shared().lock() {
                state.tick = state.tick.wrapping_add(1);
                if let Some(goal) = state.goal {
                    let gap = goal - state.shown;
                    // ease towards the goal, never stall just short of it
                    state.shown += if gap.abs() < 0.003 { gap } else { gap * 0.14 };
                }
            }
            present(hwnd);
            0
        }
        // the whole card drags the window
        WM_NCHITTEST => 2,
        // the update is not something to close half way
        WM_CLOSE => 0,
        QUIT => {
            DestroyWindow(hwnd);
            0
        }
        WM_DESTROY => {
            PostQuitMessage(0);
            0
        }
        _ => DefWindowProcW(hwnd, message, wparam, lparam),
    }
}

/// `--preview` / `--preview-fail`: the screens of an update with nothing touched, to look at the window.
fn simulate(report: &dyn Reporter, fail: bool) -> Result<(), String> {
    let wait = |ms: u64| std::thread::sleep(Duration::from_millis(ms));
    let ramp = |from: f32, to: f32, ms: u64| {
        let steps = 20;
        for step in 0..=steps {
            report.progress(Some(from + (to - from) * step as f32 / steps as f32));
            wait(ms / steps);
        }
    };
    report.phase(Phase::Waiting);
    report.progress(None);
    wait(2500);
    report.phase(Phase::Verifying);
    ramp(0.1, if fail { 0.25 } else { 0.4 }, 1500);
    if fail {
        report.phase(Phase::Failed("sha512".into()));
        return Err("sha512".into());
    }
    report.phase(Phase::Replacing);
    ramp(0.4, 0.85, 2200);
    report.phase(Phase::Starting);
    ramp(0.92, 0.97, 800);
    report.progress(Some(1.0));
    report.phase(Phase::Done);
    Ok(())
}

pub fn run(args: &Args) -> i32 {
    unsafe {
        SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        SCALE.store((GetDpiForSystem() as i32 * 100 / 96).max(100), Ordering::Relaxed);
        let instance = GetModuleHandleW(null());
        let icon = LoadImageW(instance, 1 as _, IMAGE_ICON, 32, 32, LR_DEFAULTCOLOR);
        let text = text::for_language(&args.lang);
        let versions = match (args.from.is_empty(), args.version.is_empty()) {
            (false, false) => format!("{} → {}", args.from, args.version),
            (true, false) => args.version.clone(),
            _ => String::new(),
        };
        let _ = STYLE.set(Style { text, versions });

        let class = wide("JubbioUpdater");
        let window_class = WNDCLASSW {
            style: 0,
            lpfnWndProc: Some(procedure),
            cbClsExtra: 0,
            cbWndExtra: 0,
            hInstance: instance,
            hIcon: icon as _,
            hCursor: LoadCursorW(null_mut(), IDC_ARROW),
            hbrBackground: null_mut(),
            lpszMenuName: null(),
            lpszClassName: class.as_ptr(),
        };
        RegisterClassW(&window_class);
        let (w, h) = ((render::WINDOW.0 * scale()).ceil() as i32, (render::WINDOW.1 * scale()).ceil() as i32);
        let x = (GetSystemMetrics(SM_CXSCREEN) - w) / 2;
        let y = (GetSystemMetrics(SM_CYSCREEN) - h) / 2;
        let title = wide("Jubbio");
        let hwnd = CreateWindowExW(WS_EX_APPWINDOW | WS_EX_LAYERED, class.as_ptr(), title.as_ptr(), WS_POPUP, x, y, w, h, null_mut(), null_mut(), instance, null());
        if hwnd.is_null() {
            // no window to show: still do the update
            return run_silent(args);
        }
        present(hwnd);
        ShowWindow(hwnd, SW_SHOW);

        let job = args.job.clone();
        let handle = hwnd as isize;
        let preview = args.preview;
        std::thread::spawn(move || {
            let result = match preview {
                Some(fail) => simulate(&WindowReporter, fail),
                None => apply::run(&job, &WindowReporter),
            };
            EXIT.store(if result.is_ok() { 0 } else { 1 }, Ordering::Relaxed);
            // the last state stays up long enough to be read
            std::thread::sleep(Duration::from_millis(if result.is_ok() { 700 } else { 3500 }));
            PostMessageW(handle as HWND, QUIT, 0, 0);
        });

        let mut message: MSG = std::mem::zeroed();
        while GetMessageW(&mut message, null_mut(), 0, 0) > 0 {
            TranslateMessage(&message);
            DispatchMessageW(&message);
        }
    }
    EXIT.load(Ordering::Relaxed)
}
