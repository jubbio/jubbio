//! One running Jubbio per login session. A second launch forwards its links and exits.

use crate::os::deep_link;

fn links(args: impl IntoIterator<Item = String>) -> Vec<String> {
    args.into_iter().filter(|arg| !arg.starts_with('-')).collect()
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

/// Every `flatpak run` of an app that is already running gets a sandbox of its own with its own process-number space, so
/// the pid in the lock file (checked with `kill -0`) means nothing there. The data folder is shared by all of them, so
/// an advisory lock on a file in it tells whether another instance lives; the lock goes away with the process.
#[cfg(unix)]
fn acquire_flatpak(args: &[String]) -> bool {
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
            for url in args {
                deep_link::queue_for_running_instance(url);
            }
            false
        }
        Err(TryLockError::Error(_)) => true,
    }
}

#[cfg(unix)]
fn acquire_unix(args: &[String]) -> bool {
    use std::io::Write;

    if crate::platform::flatpak() {
        return acquire_flatpak(args);
    }
    // the user's own folder, not the shared /tmp: another account could plant a link there (the file is
    // truncated and written below) or a pid that keeps this program from starting
    let Some(path) = crate::platform::prefs_dir().map(|dir| dir.join("single.lock")) else { return true };
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let alive = |pid: &str| {
        // only a plain process number is passed on (never an option such as "-9")
        pid.len() <= 10
            && pid.bytes().all(|byte| byte.is_ascii_digit())
            && pid.parse::<u32>().is_ok_and(|pid| pid > 1)
            && std::process::Command::new("kill")
                .args(["-0", pid])
                .output()
                .is_ok_and(|status| status.status.success())
    };
    if let Ok(pid) = std::fs::read_to_string(&path) {
        if alive(pid.trim()) {
            for url in args {
                deep_link::queue_for_running_instance(url);
            }
            #[cfg(target_os = "macos")]
            let _ = std::process::Command::new("osascript")
                .args(["-e", "tell application \"Jubbio\" to activate"])
                .output();
            #[cfg(all(unix, not(target_os = "macos")))]
            let _ = std::process::Command::new("wmctrl").args(["-a", "Jubbio"]).output();
            return false;
        }
        let _ = std::fs::remove_file(&path);
    }
    // never through a link: a symbolic link at the path is removed, not followed
    let _ = std::fs::remove_file(&path);
    match std::fs::OpenOptions::new().write(true).create_new(true).open(&path) {
        Ok(mut file) => {
            let _ = writeln!(file, "{}", std::process::id());
            true
        }
        Err(_) => true,
    }
}
