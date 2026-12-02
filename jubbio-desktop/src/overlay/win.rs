//! The window styles the overlay needs from Windows: always on top, never takes the focus while it only shows information,
//! and lets every click through to the game underneath.
#![cfg(windows)]
use windows_sys::Win32::Foundation::HWND;
use windows_sys::Win32::UI::WindowsAndMessaging::{
    GetWindowLongPtrW, SetForegroundWindow, SetLayeredWindowAttributes, SetWindowLongPtrW, SetWindowPos, GWL_EXSTYLE, HWND_TOPMOST, LWA_ALPHA, SWP_NOACTIVATE,
    SWP_NOMOVE, SWP_NOSIZE, WS_EX_LAYERED, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TRANSPARENT,
};

pub fn hwnd_of(window: &gpui::Window) -> Option<HWND> {
    use wry::raw_window_handle::{HasWindowHandle, RawWindowHandle};
    match HasWindowHandle::window_handle(window).ok()?.as_raw() {
        RawWindowHandle::Win32(win) => Some(win.hwnd.get() as HWND),
        _ => None,
    }
}

/// `passive`: a window that is only looked at (no focus, clicks pass through). Otherwise it takes the focus and the mouse.
pub fn style(hwnd: HWND, passive: bool) {
    unsafe {
        let mut ex = GetWindowLongPtrW(hwnd, GWL_EXSTYLE) as u32;
        ex |= WS_EX_TOOLWINDOW | WS_EX_LAYERED;
        if passive {
            ex |= WS_EX_TRANSPARENT | WS_EX_NOACTIVATE;
        } else {
            ex &= !(WS_EX_TRANSPARENT | WS_EX_NOACTIVATE);
        }
        SetWindowLongPtrW(hwnd, GWL_EXSTYLE, ex as isize);
        // a layered window shows nothing until its alpha is set
        SetLayeredWindowAttributes(hwnd, 0, 255, LWA_ALPHA);
        SetWindowPos(hwnd, HWND_TOPMOST, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
        if !passive {
            SetForegroundWindow(hwnd);
        }
    }
}

/// `(percent, charging)` of the battery, `None` on a machine without one.
pub fn battery() -> Option<(u8, bool)> {
    use windows_sys::Win32::System::Power::{GetSystemPowerStatus, SYSTEM_POWER_STATUS};
    let mut status: SYSTEM_POWER_STATUS = unsafe { std::mem::zeroed() };
    if unsafe { GetSystemPowerStatus(&mut status) } == 0 {
        return None;
    }
    // 128 = no system battery, 255 = unknown
    if status.BatteryFlag & 128 != 0 || status.BatteryLifePercent > 100 {
        return None;
    }
    Some((status.BatteryLifePercent, status.ACLineStatus == 1))
}

/// The window that has the system focus (0 when none): the overlay asks it instead of trusting the activation events alone.
pub fn foreground() -> usize {
    unsafe { windows_sys::Win32::UI::WindowsAndMessaging::GetForegroundWindow() as usize }
}
