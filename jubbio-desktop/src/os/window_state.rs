//! Remembers the main window's size, position and maximized state between launches.

use gpui::{px, size, App, Bounds, Window, WindowBounds, Pixels};
use serde::{Deserialize, Serialize};
use std::sync::atomic::{AtomicBool, Ordering};

static QUIT: AtomicBool = AtomicBool::new(false);

#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
struct Saved {
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    #[serde(default)]
    maximized: bool,
    #[serde(default)]
    fullscreen: bool,
}

fn path() -> Option<std::path::PathBuf> {
    Some(crate::platform::prefs_dir()?.join("window.json"))
}

fn load() -> Option<Saved> {
    let text = std::fs::read_to_string(path()?).ok()?;
    let saved: Saved = serde_json::from_str(&text).ok()?;
    (saved.w >= 320.0 && saved.h >= 240.0).then_some(saved)
}

fn bounds(saved: Saved) -> Bounds<Pixels> {
    Bounds {
        origin: gpui::point(px(saved.x), px(saved.y)),
        size: size(px(saved.w), px(saved.h)),
    }
}

pub fn initial_bounds(cx: &mut App) -> WindowBounds {
    let Some(saved) = load() else {
        return WindowBounds::Windowed(Bounds::centered(None, size(px(1280.0), px(800.0)), cx));
    };
    // Never reopen into fullscreen: the window has no title bar there, so a window that was closed while fullscreen
    // (the voice room's fullscreen, for one) would come back with nothing to click. It opens maximized instead.
    if saved.fullscreen || saved.maximized {
        return WindowBounds::Maximized(bounds(saved));
    }
    let restored = bounds(saved);
    if cx.displays().iter().any(|display| display.bounds().intersects(&restored)) {
        WindowBounds::Windowed(restored)
    } else {
        // The saved monitor is gone: keep the size but let the platform choose a visible spot.
        WindowBounds::Windowed(Bounds::centered(None, size(px(saved.w), px(saved.h)), cx))
    }
}

pub fn save(window: &Window) {
    let (bounds, maximized, fullscreen) = match window.window_bounds() {
        WindowBounds::Windowed(bounds) => (bounds, false, false),
        WindowBounds::Maximized(bounds) => (bounds, true, false),
        // fullscreen is a temporary state of the voice room, not a layout to restore
        WindowBounds::Fullscreen(bounds) => (bounds, true, false),
    };
    let saved = Saved {
        x: f32::from(bounds.origin.x),
        y: f32::from(bounds.origin.y),
        w: f32::from(bounds.size.width),
        h: f32::from(bounds.size.height),
        maximized,
        fullscreen,
    };
    let Some(path) = path() else { return };
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    if let Ok(text) = serde_json::to_string(&saved) {
        let _ = std::fs::write(path, text);
    }
}

/// Sends the same close event as the native title bar so `on_window_should_close` runs.
#[cfg(windows)]
pub fn request_close(window: &Window) {
    use windows_sys::Win32::UI::WindowsAndMessaging::{PostMessageW, WM_CLOSE};
    use wry::raw_window_handle::{HasWindowHandle, RawWindowHandle};
    let Ok(handle) = HasWindowHandle::window_handle(window) else { return };
    if let RawWindowHandle::Win32(win) = handle.as_raw() {
        let _ = unsafe { PostMessageW(win.hwnd.get() as *mut _, WM_CLOSE, 0, 0) };
    }
}

/// The tray asks for a real quit; the close button only hides to the tray.
pub fn request_quit() {    QUIT.store(true, Ordering::SeqCst);
}

pub fn quitting() -> bool {
    QUIT.load(Ordering::SeqCst)
}
