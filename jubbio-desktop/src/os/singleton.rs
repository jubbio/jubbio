//! One running Jubbio per login session. A second launch forwards its links and exits.

use crate::os::deep_link;

fn links(args: impl IntoIterator<Item = String>) -> Vec<String> {
    args.into_iter().filter(|arg| !arg.starts_with('-')).collect()
}

pub fn autostart() -> bool {
    std::env::args_os().skip(1).any(|arg| arg == "--autostart")
}

/// Returns false when another instance owns the lock (the caller should exit).
pub fn acquire() -> bool {
    let args = links(std::env::args().skip(1));
    #[cfg(windows)]
    let primary = acquire_windows(&args);
    #[cfg(unix)]
    let primary = acquire_unix(&args);
    #[cfg(not(any(windows, unix)))]
    let primary = {
        let _ = &args;
        true
    };
    if primary {
        for url in args {
            deep_link::push(url);
        }
    }
    primary
}

#[cfg(windows)]
fn acquire_windows(args: &[String]) -> bool {
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::Foundation::{GetLastError, ERROR_ALREADY_EXISTS};
    use windows_sys::Win32::System::Threading::CreateMutexW;
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        FindWindowW, SetForegroundWindow, ShowWindow, SW_RESTORE,
    };

    let name: Vec<u16> = std::ffi::OsStr::new("Local\\Jubbio.SingleInstance")
        .encode_wide()
        .chain(Some(0))
        .collect();
    let handle = unsafe { CreateMutexW(std::ptr::null(), 1, name.as_ptr()) };
    if !handle.is_null() && unsafe { GetLastError() } != ERROR_ALREADY_EXISTS {
        return true;
    }
    // The handle is intentionally leaked: it must live as long as the process.
    for url in args {
        deep_link::queue_for_running_instance(url);
    }
    if args.is_empty() && autostart() { return false; }
    let class: Vec<u16> = "Zed::Window\0".encode_utf16().collect();
    let title: Vec<u16> = "Jubbio\0".encode_utf16().collect();
    unsafe {
        let hwnd = FindWindowW(class.as_ptr(), title.as_ptr());
        if !hwnd.is_null() {
            ShowWindow(hwnd, SW_RESTORE);
            SetForegroundWindow(hwnd);
        }
    }
    false
}

/// The OS releases the lock when the process exits. The preferences
/// directory is also shared between Flatpak PID namespaces.
#[cfg(unix)]
fn acquire_unix(args: &[String]) -> bool {
    use std::fs::TryLockError;
    static HELD: std::sync::OnceLock<std::fs::File> = std::sync::OnceLock::new();

    let Some(path) = crate::platform::prefs_dir().map(|dir| dir.join("single.flock")) else { return true };
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let Ok(file) = std::fs::OpenOptions::new().read(true).write(true).create(true).truncate(false).open(&path) else {
        return true;
    };
    match file.try_lock() {
        Ok(()) => {
            let _ = HELD.set(file);
            true
        }
        Err(TryLockError::WouldBlock) => {
            if args.is_empty() && !autostart() {
                deep_link::queue_for_running_instance("jubbio://focus");
            }
            for url in args {
                deep_link::queue_for_running_instance(url);
            }
            false
        }
        Err(TryLockError::Error(_)) => true,
    }
}
