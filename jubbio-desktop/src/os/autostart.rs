//! Start Jubbio at login. The OS store is the source of truth, so enabling twice is harmless.
#[cfg(windows)]
const RUN_KEY: &str = "HKCU\\Software\\Microsoft\\Windows\\CurrentVersion\\Run";

/// This process was started by the login entry (`--autostart`), so the window stays in the background.
pub fn started_at_login() -> bool {
    std::env::args_os().skip(1).any(|arg| arg == "--autostart")
}

pub fn enabled() -> bool {
    // A file in the sandbox's private `~/.config/autostart` is never read by the host session; the Background portal
    // owns the entry and cannot be asked, so the last choice made through it is remembered in a marker file.
    if crate::platform::flatpak() {
        return flatpak_marker().is_some_and(|path| path.exists());
    }
    #[cfg(windows)]
    {
        crate::platform::reg(&["query", RUN_KEY, "/v", "Jubbio"]).is_ok_and(|output| output.status.success())
    }
    #[cfg(target_os = "macos")]
    {
        macos_plist().is_some_and(|path| path.exists())
    }
    #[cfg(target_os = "linux")]
    {
        linux_desktop().is_some_and(|path| path.exists())
    }
    #[cfg(not(any(windows, target_os = "macos", target_os = "linux")))]
    {
        false
    }
}

/// A new installation starts at login until the person turns it off (the old desktop app's default). An installation
/// that was already in use, here or in the old app, keeps what it has.
pub fn enable_on_first_run() {
    if cfg!(debug_assertions) || packaged() || crate::platform::flatpak() {
        return;
    }
    let Some(marker) = crate::platform::prefs_dir().map(|dir| dir.join("auto-launch-initialized")) else { return };
    if marker.exists() {
        return;
    }
    let used_here = crate::platform::data_dir()
        .is_some_and(|dir| dir.join("accounts.json").exists() || dir.join("installation-id-v1").exists());
    let used_before = crate::legacy_session::electron_dir().is_some_and(|dir| dir.join(".auto-launch-initialized").exists());
    if !used_here && !used_before {
        set_enabled(true);
    }
    if let Some(parent) = marker.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let _ = std::fs::write(marker, "1");
}

/// Where the choice made through the Background portal is remembered.
fn flatpak_marker() -> Option<std::path::PathBuf> {
    crate::platform::prefs_dir().map(|dir| dir.join("flatpak-autostart"))
}

/// Login start inside a Flatpak is the Background portal's `RequestBackground` with `autostart`; the portal writes the
/// host's autostart entry for this app id (and asks the person the first time). `gdbus` ships with the runtime's GLib, so
/// no D-Bus client library is needed. The reply arrives later as a `Response` signal that is not waited for.
fn flatpak_set_enabled(enabled: bool) {
    let Some(marker) = flatpak_marker() else { return };
    let options = format!(
        "{{'autostart': <{enabled}>, 'commandline': <['Jubbio', '--autostart']>, 'dbus-activatable': <false>,          'reason': <'Start Jubbio when you log in'>}}"
    );
    let sent = std::process::Command::new("gdbus")
        .args([
            "call", "--session", "--dest", "org.freedesktop.portal.Desktop",
            "--object-path", "/org/freedesktop/portal/desktop",
            "--method", "org.freedesktop.portal.Background.RequestBackground", "", &options,
        ])
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status()
        .is_ok_and(|status| status.success());
    if !sent {
        return;
    }
    if enabled {
        if let Some(parent) = marker.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        let _ = std::fs::write(marker, "1");
    } else {
        let _ = std::fs::remove_file(marker);
    }
}

/// MSIX starts at login through its manifest, not the `Run` key.
pub(crate) fn packaged() -> bool {
    #[cfg(windows)]
    {
        use windows_sys::Win32::{Foundation::ERROR_INSUFFICIENT_BUFFER, Storage::Packaging::Appx::GetCurrentPackageFullName};
        let mut length = 0;
        unsafe { GetCurrentPackageFullName(&mut length, std::ptr::null_mut()) == ERROR_INSUFFICIENT_BUFFER }
    }
    #[cfg(not(windows))]
    {
        false
    }
}

pub fn set_enabled(enabled: bool) {
    if crate::platform::flatpak() {
        flatpak_set_enabled(enabled);
        return;
    }
    #[cfg(windows)]
    {
        if enabled {
            let Ok(exe) = std::env::current_exe() else { return };
            let value = format!("\"{}\" --autostart", exe.display());
            let _ = crate::platform::reg(&["add", RUN_KEY, "/v", "Jubbio", "/t", "REG_SZ", "/d", &value, "/f"]);
        } else {
            let _ = crate::platform::reg(&["delete", RUN_KEY, "/v", "Jubbio", "/f"]);
        }
    }
    #[cfg(target_os = "macos")]
    {
        let Some(path) = macos_plist() else { return };
        if enabled {
            let Ok(exe) = std::env::current_exe() else { return };
            if let Some(parent) = path.parent() {
                let _ = std::fs::create_dir_all(parent);
            }
            let plist = format!(
                "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<!DOCTYPE plist PUBLIC \"-//Apple//DTD PLIST 1.0//EN\" \"http://www.apple.com/DTDs/PropertyList-1.0.dtd\">\n<plist version=\"1.0\"><dict><key>Label</key><string>io.jubbio.Jubbio</string><key>ProgramArguments</key><array><string>{}</string><string>--autostart</string></array><key>RunAtLoad</key><true/></dict></plist>\n",
                exe.display()
            );
            let _ = std::fs::write(path, plist);
        } else {
            let _ = std::fs::remove_file(path);
        }
    }
    #[cfg(target_os = "linux")]
    {
        let Some(path) = linux_desktop() else { return };
        if enabled {
            let Ok(exe) = crate::platform::app_exe() else { return };
            if let Some(parent) = path.parent() {
                let _ = std::fs::create_dir_all(parent);
            }
            let desktop = format!(
                "[Desktop Entry]\nType=Application\nName=Jubbio\nExec=\"{}\" --autostart\nX-GNOME-Autostart-enabled=true\nTerminal=false\n",
                exe.display()
            );
            let _ = std::fs::write(path, desktop);
        } else {
            let _ = std::fs::remove_file(path);
        }
    }
    #[cfg(not(any(windows, target_os = "macos", target_os = "linux")))]
    {
        let _ = enabled;
    }
}

#[cfg(target_os = "macos")]
fn macos_plist() -> Option<std::path::PathBuf> {
    Some(crate::platform::home()?.join("Library/LaunchAgents/io.jubbio.Jubbio.plist"))
}

#[cfg(target_os = "linux")]
fn linux_desktop() -> Option<std::path::PathBuf> {
    Some(crate::platform::home()?.join(".config/autostart/jubbio.desktop"))
}
