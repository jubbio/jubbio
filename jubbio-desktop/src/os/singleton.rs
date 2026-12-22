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
    let primary = acquire_unix(&args, crate::os::autostart::started_at_login());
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
    if crate::os::autostart::started_at_login() {
        return false;
    }
    unsafe {
        let hwnd = FindWindowW(class.as_ptr(), title.as_ptr());
        if !hwnd.is_null() {
            ShowWindow(hwnd, SW_RESTORE);
            SetForegroundWindow(hwnd);
        }
    }
    false
}

/// An advisory lock on a file in the data folder tells whether another instance lives. The system releases it when the
/// process ends, however it ends, so nothing stale can keep the next start from working (a process number in a file can
/// belong to an unrelated program after a reboot). It also works between Flatpak sandboxes, which share the data folder
/// but not the process numbers.
#[cfg(unix)]
fn acquire_unix(args: &[String], autostart: bool) -> bool {
    use std::fs::TryLockError;
    static HELD: std::sync::OnceLock<std::fs::File> = std::sync::OnceLock::new();

    let Some(dir) = crate::platform::prefs_dir() else { return true };
    let _ = std::fs::create_dir_all(&dir);
    match lock(&dir) {
        Ok(file) => {
            let _ = HELD.set(file);
            // the process number file of 4.3.2 and older
            let _ = std::fs::remove_file(dir.join("single.lock"));
            true
        }
        Err(TryLockError::WouldBlock) => {
            for url in args {
                deep_link::queue_for_running_instance(url);
            }
            if args.is_empty() && !autostart {
                // Without a link nothing would tell the person that the app is already running.
                deep_link::queue_for_running_instance("jubbio://focus");
            }
            #[cfg(target_os = "macos")]
            if !autostart {
                let _ = std::process::Command::new("osascript")
                    .args(["-e", "tell application \"Jubbio\" to activate"])
                    .output();
            }
            false
        }
        Err(TryLockError::Error(_)) => true,
    }
}

#[cfg(unix)]
fn lock(dir: &std::path::Path) -> Result<std::fs::File, std::fs::TryLockError> {
    let file = std::fs::OpenOptions::new().read(true).write(true).create(true).truncate(false)
        .open(dir.join("single.flock")).map_err(std::fs::TryLockError::Error)?;
    file.try_lock()?;
    Ok(file)
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;

    #[test]
    fn only_a_living_instance_keeps_the_lock() {
        let dir = std::env::temp_dir().join(format!("jubbio-singleton-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        // what a start of 4.3.2 leaves behind: a process number that is in use again
        std::fs::write(dir.join("single.lock"), std::process::id().to_string()).unwrap();
        let first = lock(&dir).expect("a leftover process number does not count");
        assert!(matches!(lock(&dir), Err(std::fs::TryLockError::WouldBlock)));
        drop(first);
        assert!(lock(&dir).is_ok(), "the file stays, the lock does not");
        let _ = std::fs::remove_dir_all(dir);
    }
}
