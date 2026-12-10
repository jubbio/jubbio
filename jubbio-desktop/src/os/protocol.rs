//! Registers the `jubbio://` handler so invite/template links reach this app.

#[cfg(target_os = "linux")]
use std::process::Command;

pub fn register() {
    // The Flatpak exports its own desktop file (MimeType=x-scheme-handler/jubbio); a copy written under the sandbox's
    // private home would never be seen by the host and would name an executable that does not exist there.
    if crate::platform::flatpak() {
        return;
    }
    #[cfg(windows)]
    windows();
    #[cfg(target_os = "linux")]
    linux();
    // macOS needs CFBundleURLTypes in the bundle Info.plist; there is no bundle target in this repo.
}

#[cfg(windows)]
fn windows() {
    let Ok(exe) = std::env::current_exe() else { return };
    let exe = exe.display().to_string();
    let base = "HKCU\\Software\\Classes\\jubbio";
    let icon = format!("\"{exe}\",0");
    let command = format!("\"{exe}\" \"%1\"");
    for (key, name, value) in [
        (base, "", "URL:Jubbio Protocol"),
        (base, "URL Protocol", ""),
        (&format!("{base}\\DefaultIcon"), "", &icon),
        (&format!("{base}\\shell\\open\\command"), "", &command),
    ] {
        let mut args = vec!["add", key, "/f"];
        if name.is_empty() {
            args.extend(["/ve", "/d", value]);
        } else {
            args.extend(["/v", name, "/d", value]);
        }
        let _ = crate::platform::reg(&args);
    }
}

#[cfg(target_os = "linux")]
fn linux() {
    let Ok(exe) = crate::platform::app_exe() else { return };
    let Some(dir) = crate::platform::home().map(|home| home.join(".local/share/applications")) else {
        return;
    };
    let _ = std::fs::create_dir_all(&dir);
    let desktop = format!(
        "[Desktop Entry]\nType=Application\nName=Jubbio\nExec=\"{}\" %u\nTerminal=false\nMimeType=x-scheme-handler/jubbio;\n",
        exe.display()
    );
    if std::fs::write(dir.join("jubbio.desktop"), desktop).is_ok() {
        let _ = Command::new("update-desktop-database").arg(dir).output();
    }
}
