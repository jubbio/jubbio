//! Applying an update on macOS and Linux, the counterpart of `Jubbio-Updater.exe`: once the app has quit, a detached shell
//! script puts the downloaded package in place of the running one and starts it again; when a step fails it puts the old
//! one back and starts that. The feed's SHA-512 was already checked by the download.
//!
//! * macOS: the feed's `.zip` holds `Jubbio.app`; the app bundle that is running is replaced (the zip, not the dmg, is what
//!   electron-builder's own updater uses too).
//! * Linux: the feed's `.AppImage` replaces the AppImage file that is running (`$APPIMAGE`). A deb/rpm install or a bare
//!   binary cannot replace itself: there the update is offered as an address to open.
use std::ffi::OsStr;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Plan {
    /// `app`: the running `….app` bundle; `zip`: the downloaded archive.
    Bundle { app: PathBuf, zip: PathBuf },
    /// `target`: the running AppImage; `file`: the downloaded one.
    AppImage { target: PathBuf, file: PathBuf },
}

/// The `….app` bundle a macOS executable lives in.
fn bundle_of(exe: &Path) -> Option<PathBuf> {
    exe.ancestors().find(|path| path.extension() == Some(OsStr::new("app"))).map(Path::to_path_buf)
}

pub fn plan_mac(exe: &Path, zip: &Path) -> Result<Plan, String> {
    let app = bundle_of(exe).ok_or_else(|| "not running from an app bundle".to_owned())?;
    Ok(Plan::Bundle { app, zip: zip.to_path_buf() })
}

pub fn plan_linux(appimage: Option<&OsStr>, file: &Path) -> Result<Plan, String> {
    let target = appimage.filter(|path| !path.is_empty()).ok_or_else(|| "not running as an AppImage".to_owned())?;
    Ok(Plan::AppImage { target: PathBuf::from(target), file: file.to_path_buf() })
}

/// Whether this installation can replace itself.
#[cfg(unix)]
pub fn can_apply() -> bool {
    if cfg!(target_os = "macos") {
        std::env::current_exe().ok().and_then(|exe| bundle_of(&exe)).is_some()
    } else {
        std::env::var_os("APPIMAGE").is_some_and(|path| !path.is_empty())
    }
}

/// `path` as one single-quoted shell word.
fn quote(path: &Path) -> String {
    format!("'{}'", path.to_string_lossy().replace('\'', "'\\''"))
}

/// The script that waits for `pid` to end, replaces the app and starts it.
pub fn script(plan: &Plan, pid: u32) -> String {
    let wait = format!("while kill -0 {pid} 2>/dev/null; do sleep 0.3; done\n");
    match plan {
        Plan::Bundle { app, zip } => format!(
            "{wait}APP={app}\nZIP={zip}\nSTAGE=\"$(dirname \"$APP\")/.Jubbio-update.$$\"\nOLD=\"$APP.old\"\n\
             rm -rf \"$STAGE\" \"$OLD\"\nmkdir -p \"$STAGE\"\n\
             restore() {{ rm -rf \"$STAGE\"; if [ -e \"$OLD\" ] && [ ! -e \"$APP\" ]; then mv \"$OLD\" \"$APP\"; fi; open \"$APP\"; exit 1; }}\n\
             ditto -x -k \"$ZIP\" \"$STAGE\" || restore\n\
             NEW=\"$(find \"$STAGE\" -maxdepth 2 -name '*.app' -type d | head -n 1)\"\n\
             [ -n \"$NEW\" ] || restore\n\
             mv \"$APP\" \"$OLD\" || restore\n\
             mv \"$NEW\" \"$APP\" || restore\n\
             xattr -dr com.apple.quarantine \"$APP\" 2>/dev/null\n\
             rm -rf \"$STAGE\" \"$OLD\" \"$ZIP\"\nopen \"$APP\"\n",
            app = quote(app),
            zip = quote(zip),
        ),
        Plan::AppImage { target, file } => format!(
            "{wait}TARGET={target}\nSRC={file}\nNEW=\"$TARGET.new\"\nOLD=\"$TARGET.old\"\n\
             unset APPIMAGE APPDIR ARGV0 OWD\n\
             restore() {{ rm -f \"$NEW\"; if [ -e \"$OLD\" ] && [ ! -e \"$TARGET\" ]; then mv \"$OLD\" \"$TARGET\"; fi; nohup \"$TARGET\" >/dev/null 2>&1 & exit 1; }}\n\
             cp \"$SRC\" \"$NEW\" || restore\n\
             chmod +x \"$NEW\" || restore\n\
             mv \"$TARGET\" \"$OLD\" || restore\n\
             mv \"$NEW\" \"$TARGET\" || restore\n\
             rm -f \"$OLD\" \"$SRC\"\nnohup \"$TARGET\" >/dev/null 2>&1 &\n",
            target = quote(target),
            file = quote(file),
        ),
    }
}

/// Starts the script detached from this process (its own process group, no terminal), so it outlives the app.
#[cfg(unix)]
pub fn start(plan: &Plan, pid: u32) -> Result<(), String> {
    use std::os::unix::process::CommandExt;
    use std::process::{Command, Stdio};
    Command::new("sh")
        .arg("-c")
        .arg(script(plan, pid))
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .process_group(0)
        .spawn()
        .map(|_| ())
        .map_err(|error| error.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_bundle_is_found_from_the_executable() {
        let plan = plan_mac(Path::new("/Applications/Jubbio.app/Contents/MacOS/Jubbio"), Path::new("/tmp/Jubbio.zip")).unwrap();
        assert_eq!(plan, Plan::Bundle { app: "/Applications/Jubbio.app".into(), zip: "/tmp/Jubbio.zip".into() });
        assert!(plan_mac(Path::new("/usr/local/bin/jubbio"), Path::new("/tmp/Jubbio.zip")).is_err());
    }

    #[test]
    fn only_an_appimage_replaces_itself() {
        assert!(plan_linux(None, Path::new("/tmp/a")).is_err());
        assert!(plan_linux(Some(OsStr::new("")), Path::new("/tmp/a")).is_err());
        let plan = plan_linux(Some(OsStr::new("/home/me/Jubbio.AppImage")), Path::new("/tmp/new.AppImage")).unwrap();
        assert_eq!(plan, Plan::AppImage { target: "/home/me/Jubbio.AppImage".into(), file: "/tmp/new.AppImage".into() });
    }

    #[test]
    fn paths_with_quotes_and_spaces_stay_one_word() {
        assert_eq!(quote(Path::new("/Users/o'neil/My Apps/Jubbio.app")), "'/Users/o'\\''neil/My Apps/Jubbio.app'");
    }

    #[test]
    fn the_scripts_wait_replace_restore_and_start() {
        let mac = script(&Plan::Bundle { app: "/Applications/Jubbio.app".into(), zip: "/tmp/J.zip".into() }, 42);
        assert!(mac.starts_with("while kill -0 42"));
        for part in ["ditto -x -k", "mv \"$APP\" \"$OLD\"", "com.apple.quarantine", "restore()", "open \"$APP\""] {
            assert!(mac.contains(part), "{part}");
        }
        let linux = script(&Plan::AppImage { target: "/h/J.AppImage".into(), file: "/tmp/n.AppImage".into() }, 7);
        for part in ["chmod +x", "mv \"$NEW\" \"$TARGET\"", "restore()", "unset APPIMAGE", "nohup \"$TARGET\""] {
            assert!(linux.contains(part), "{part}");
        }
    }
}
