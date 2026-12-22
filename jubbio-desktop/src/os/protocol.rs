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

/// Marks an entry this program wrote, so that it can be told from one the person made.
#[cfg(target_os = "linux")]
const GENERATED: &str = "X-Jubbio-Generated=true";

#[cfg(target_os = "linux")]
fn linux() {
    let Ok(exe) = crate::platform::app_exe() else { return };
    let Some(data) = std::env::var_os("XDG_DATA_HOME").map(std::path::PathBuf::from).filter(|dir| dir.is_absolute())
        .or_else(|| crate::platform::home().map(|home| home.join(".local/share"))) else { return };
    let system = std::env::var("XDG_DATA_DIRS").ok().filter(|dirs| !dirs.is_empty())
        .unwrap_or_else(|| "/usr/local/share:/usr/share".to_owned());
    let packaged = system.split(':').any(|dir| std::path::Path::new(dir).join("applications/jubbio.desktop").is_file());
    if write_entry(&data, &exe, packaged) {
        let _ = Command::new("update-desktop-database").arg(data.join("applications")).output();
    }
}

/// The deb and rpm packages install a complete `jubbio.desktop`, and an entry of the same name in the home folder would
/// hide it. There only the copy that older versions wrote is removed; an AppImage or a bare binary gets an entry of its
/// own. Returns whether anything changed.
#[cfg(target_os = "linux")]
fn write_entry(data: &std::path::Path, exe: &std::path::Path, packaged: bool) -> bool {
    let entry = data.join("applications/jubbio.desktop");
    let present = std::fs::read_to_string(&entry).ok();
    if packaged {
        return present.is_some_and(|text| generated(&text)) && std::fs::remove_file(&entry).is_ok();
    }
    let icon = data.join("icons/hicolor/256x256/apps/jubbio.png");
    if !icon.exists() {
        if let Some(parent) = icon.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        let _ = std::fs::write(&icon, include_bytes!("../../packaging/linux/jubbio.png"));
    }
    let text = include_str!("../../packaging/linux/jubbio.desktop")
        .replace("Exec=Jubbio %U", &format!("Exec=\"{}\" %U", exe.display()));
    let text = format!("{}\n{GENERATED}\n", text.trim_end());
    if present.as_deref() == Some(text.as_str()) {
        return false;
    }
    let _ = std::fs::create_dir_all(data.join("applications"));
    std::fs::write(entry, text).is_ok()
}

/// Written by this version, or the six lines of 4.3.2 and older.
#[cfg(target_os = "linux")]
fn generated(text: &str) -> bool {
    text.lines().any(|line| line == GENERATED)
        || (text.starts_with("[Desktop Entry]\nType=Application\nName=Jubbio\nExec=\"")
            && text.ends_with("\" %u\nTerminal=false\nMimeType=x-scheme-handler/jubbio;\n")
            && text.lines().count() == 6)
}

#[cfg(all(test, target_os = "linux"))]
mod tests {
    use super::*;
    use std::path::Path;

    #[test]
    fn the_packaged_entry_is_never_hidden() {
        let data = std::env::temp_dir().join(format!("jubbio-protocol-{}", std::process::id()));
        let entry = data.join("applications/jubbio.desktop");
        let exe = Path::new("/opt/my apps/Jubbio.AppImage");
        std::fs::create_dir_all(entry.parent().unwrap()).unwrap();

        // the copy of 4.3.2 goes away, an entry the person wrote stays
        std::fs::write(&entry, "[Desktop Entry]\nType=Application\nName=Jubbio\nExec=\"/usr/bin/Jubbio\" %u\nTerminal=false\nMimeType=x-scheme-handler/jubbio;\n").unwrap();
        assert!(write_entry(&data, exe, true));
        assert!(!entry.exists());
        std::fs::write(&entry, "[Desktop Entry]\nType=Application\nName=Jubbio\nExec=mine\n").unwrap();
        assert!(!write_entry(&data, exe, true));
        assert!(entry.exists());

        // without a package the entry is complete, and written once
        assert!(write_entry(&data, exe, false));
        let text = std::fs::read_to_string(&entry).unwrap();
        for line in ["Exec=\"/opt/my apps/Jubbio.AppImage\" %U", "Icon=jubbio", "Categories=Network;InstantMessaging;Chat;",
            "MimeType=x-scheme-handler/jubbio;", "StartupWMClass=Jubbio"] {
            assert!(text.lines().any(|found| found == line), "{line}");
        }
        assert!(data.join("icons/hicolor/256x256/apps/jubbio.png").exists());
        assert!(!write_entry(&data, exe, false));
        assert!(write_entry(&data, exe, true), "a package installed later wins");
        let _ = std::fs::remove_dir_all(data);
    }
}
