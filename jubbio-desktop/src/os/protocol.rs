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
    let Some(data) = std::env::var_os("XDG_DATA_HOME").map(std::path::PathBuf::from)
        .filter(|path| path.is_absolute())
        .or_else(|| crate::platform::home().map(|home| home.join(".local/share"))) else { return };
    let dir = data.join("applications");
    let packaged = std::env::var_os("XDG_DATA_DIRS").filter(|paths| !paths.is_empty())
        .unwrap_or_else(|| "/usr/local/share:/usr/share".into());
    let legacy = dir.join("jubbio.desktop");
    let handler = dir.join("jubbio-url-handler.desktop");
    let entry = |exe: &str| format!(
        "[Desktop Entry]\nType=Application\nName=Jubbio\nExec=\"{exe}\" %u\nTerminal=false\nMimeType=x-scheme-handler/jubbio;\n"
    );
    let installed = std::env::split_paths(&packaged)
        .any(|base| base.join("applications/jubbio.desktop").is_file());
    let mut changed = false;
    // Clean up only files that match our generated template exactly. Never
    // replace the user's launcher or shadow the packaged desktop entry.
    for (file, suffix) in [(&legacy, ""), (&handler, "NoDisplay=true\n")] {
        if file == &handler && !installed { continue; }
        if let Ok(old) = std::fs::read_to_string(file) {
            if let Some(path) = old.lines().find_map(|line| line.strip_prefix("Exec=\"")?.strip_suffix("\" %u")) {
                if old == entry(path) + suffix && (file == &handler || path == "/usr/bin/Jubbio" || std::path::Path::new(path) == exe) {
                    changed |= std::fs::remove_file(file).is_ok();
                }
            }
        }
    }
    if !installed {
        let path = exe.to_string_lossy();
        if !path.contains(['\n', '\r', '"']) {
            let escaped = path.replace('\\', "\\\\\\\\").replace('$', "\\\\$").replace('\u{60}', "\\\\\u{60}").replace('%', "%%");
            let desktop = entry(&escaped) + "NoDisplay=true\n";
            if std::fs::read_to_string(&handler).ok().as_ref() != Some(&desktop) {
                let _ = std::fs::create_dir_all(&dir);
                changed |= std::fs::write(&handler, desktop).is_ok();
            }
        }
    }
    if changed {
        let _ = Command::new("update-desktop-database").arg(dir).output();
    }
}
