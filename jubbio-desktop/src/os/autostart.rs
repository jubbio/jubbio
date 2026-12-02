//! Start Jubbio at login. The OS store is the source of truth, so enabling twice is harmless.
#[cfg(windows)]
const RUN_KEY: &str = "HKCU\\Software\\Microsoft\\Windows\\CurrentVersion\\Run";

pub fn enabled() -> bool {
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

pub fn set_enabled(enabled: bool) {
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
