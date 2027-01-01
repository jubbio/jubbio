//! The in-game overlay (`electron/main.cjs` overlay, `overlay.html`, `OverlaySettings.tsx`): the settings page, the stored
//! positions of the widgets and the window that shows them over the game.
mod dark;
pub mod direct_messages;
pub mod mini;
pub mod mini_view;
pub mod page;
pub mod positions;
pub mod prefs;
pub mod view;
#[cfg(windows)]
mod win;
#[cfg(any(not(windows), test))]
mod battery;
#[cfg(target_os = "macos")]
mod mac;
#[cfg(target_os = "linux")]
mod x11;
pub mod runtime;

/// `(percent, charging)` of the battery, `None` when there is none.
pub fn battery() -> Option<(u8, bool)> {
    #[cfg(windows)]
    {
        win::battery()
    }
    #[cfg(not(windows))]
    {
        battery::read()
    }
}

/// The native handle of a window (Windows).
#[cfg(windows)]
pub fn win_hwnd(window: &gpui::Window) -> Option<usize> {
    win::hwnd_of(window).map(|hwnd| hwnd as usize)
}

/// Always on top and, while only looked at, click-through, on macOS and Linux (X11). Wayland has no way to ask a
/// window for either, so there the overlay stays an ordinary window.
#[cfg(not(windows))]
pub(crate) fn style_window(window: &gpui::Window, passive: bool) {
    use wry::raw_window_handle::{HasWindowHandle, RawWindowHandle};
    let Ok(handle) = HasWindowHandle::window_handle(window) else { return };
    match handle.as_raw() {
        #[cfg(target_os = "macos")]
        RawWindowHandle::AppKit(app) => mac::style(app.ns_view.as_ptr(), passive),
        #[cfg(target_os = "linux")]
        RawWindowHandle::Xcb(xcb) => x11::style(xcb.window.get(), passive),
        #[cfg(target_os = "linux")]
        RawWindowHandle::Xlib(xlib) => x11::style(xlib.window as u32, passive),
        _ => {
            let _ = passive;
        }
    }
}
