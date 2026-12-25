//! Per-OS locations and shell integration. Windows keeps its existing `%APPDATA%` /
//! `%LOCALAPPDATA%` split; macOS and Linux use the platform's conventional directories.

use std::path::{Path, PathBuf};

pub fn home() -> Option<PathBuf> {
    #[cfg(windows)]
    let value = std::env::var_os("USERPROFILE").or_else(|| std::env::var_os("HOME"));
    #[cfg(not(windows))]
    let value = std::env::var_os("HOME");
    value
        .map(PathBuf::from)
        .filter(|path| !path.as_os_str().is_empty())
}

/// Whether this process runs inside a Flatpak sandbox (`FLATPAK_ID` is set by `flatpak run`; `/.flatpak-info` is
/// the sandbox's own description). There updates come from the Flatpak remote, the home directory is the app's private
/// `~/.var/app/<id>`, and `jubbio://`, auto start and the launcher entry are the exported files' job.
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
pub fn flatpak() -> bool {
    #[cfg(target_os = "linux")]
    {
        static INSIDE: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
        *INSIDE.get_or_init(|| {
            std::env::var_os("FLATPAK_ID").is_some_and(|id| !id.is_empty()) || Path::new("/.flatpak-info").exists()
        })
    }
    #[cfg(not(target_os = "linux"))]
    {
        false
    }
}

/// The path this program can be started from again, for what is registered with the system (auto start, `jubbio://`
/// links): on Linux the AppImage file when running from one, because the executable is then inside a temporary mount
/// that is gone once the program exits; otherwise the executable itself.
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
pub fn app_exe() -> std::io::Result<PathBuf> {
    let current = std::env::current_exe()?;
    Ok(app_exe_from(std::env::var_os("APPIMAGE").as_deref(), current))
}

#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
fn app_exe_from(appimage: Option<&std::ffi::OsStr>, current: PathBuf) -> PathBuf {
    match appimage.map(PathBuf::from) {
        Some(path) if cfg!(target_os = "linux") && path.is_absolute() => path,
        _ => current,
    }
}

#[cfg(test)]
mod app_exe_tests {
    use super::*;

    #[test]
    fn only_linux_trusts_the_appimage_variable() {
        let current = PathBuf::from(if cfg!(windows) { r"C:\Jubbio\Jubbio.exe" } else { "/tmp/.mount_x/usr/bin/Jubbio" });
        let image = if cfg!(windows) { r"C:\Apps\Jubbio.AppImage" } else { "/home/a/Jubbio.AppImage" };
        let chosen = app_exe_from(Some(std::ffi::OsStr::new(image)), current.clone());
        assert_eq!(chosen, if cfg!(target_os = "linux") { PathBuf::from(image) } else { current.clone() });
        assert_eq!(app_exe_from(None, current.clone()), current);
        // a relative or empty value is never used
        assert_eq!(app_exe_from(Some(std::ffi::OsStr::new("Jubbio.AppImage")), current.clone()), current);
        assert_eq!(app_exe_from(Some(std::ffi::OsStr::new("")), current.clone()), current);
    }
}

/// Account metadata and the installation id (`accounts.json`, `installation-id-v1`).
pub fn data_dir() -> Option<PathBuf> {
    #[cfg(windows)]
    {
        std::env::var_os("APPDATA").map(|base| PathBuf::from(base).join("Jubbio"))
    }
    #[cfg(target_os = "macos")]
    {
        Some(home()?.join("Library/Application Support/Jubbio"))
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        xdg("XDG_DATA_HOME", ".local/share").map(|base| base.join("Jubbio"))
    }
}

/// Small UI preferences; on Windows this stays in `%LOCALAPPDATA%` where the app already keeps them.
pub fn prefs_dir() -> Option<PathBuf> {
    #[cfg(windows)]
    {
        std::env::var_os("LOCALAPPDATA")
            .or_else(|| std::env::var_os("APPDATA"))
            .map(|base| PathBuf::from(base).join("Jubbio"))
    }
    #[cfg(not(windows))]
    {
        data_dir()
    }
}

pub fn cache_dir() -> Option<PathBuf> {
    #[cfg(windows)]
    {
        std::env::var_os("LOCALAPPDATA")
            .or_else(|| std::env::var_os("APPDATA"))
            .map(|base| PathBuf::from(base).join("Jubbio"))
    }
    #[cfg(target_os = "macos")]
    {
        Some(home()?.join("Library/Caches/Jubbio"))
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        xdg("XDG_CACHE_HOME", ".cache").map(|base| base.join("Jubbio"))
    }
}

#[cfg(all(unix, not(target_os = "macos")))]
fn xdg(variable: &str, fallback: &str) -> Option<PathBuf> {
    let base = std::env::var_os(variable)
        .map(PathBuf::from)
        .filter(|path| path.is_absolute())
        .or_else(|| Some(home()?.join(fallback)))?;
    Some(base)
}

/// The full path of a program of the Windows folder (`reg.exe`, `rundll32.exe`, `explorer.exe`). A bare name
/// is looked up in the program's own folder and the current folder first, where a program of the same name
/// could be planted; the system folder comes from the system, not from an environment variable.
#[cfg(windows)]
pub fn system_program(file: &str) -> PathBuf {
    use std::os::windows::ffi::OsStringExt;
    use windows_sys::Win32::System::SystemInformation::GetSystemWindowsDirectoryW;
    let mut buffer = [0u16; 260];
    let length = unsafe { GetSystemWindowsDirectoryW(buffer.as_mut_ptr(), buffer.len() as u32) } as usize;
    let root = if length > 0 && length < buffer.len() {
        PathBuf::from(std::ffi::OsString::from_wide(&buffer[..length]))
    } else {
        PathBuf::from("C:\\Windows")
    };
    if file.eq_ignore_ascii_case("explorer.exe") { root.join(file) } else { root.join("System32").join(file) }
}

/// Runs `reg.exe` without a console window: the app is a window program, and a console program started from one opens a
/// console of its own for as long as it runs.
#[cfg(windows)]
pub fn reg(args: &[&str]) -> std::io::Result<std::process::Output> {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    std::process::Command::new(system_program("reg.exe"))
        .args(args)
        .creation_flags(CREATE_NO_WINDOW)
        .output()
}

#[cfg(windows)]
fn explorer_selection(path: &Path) -> Option<std::ffi::OsString> {
    use std::os::windows::ffi::OsStrExt;
    // Explorer parses /select, itself. Quote just the path, preserving UTF-16.
    if path.as_os_str().encode_wide().any(|c| c == b'"' as u16) { return None; }
    let mut arg = std::ffi::OsString::from("/select,\"");
    arg.push(path);
    arg.push("\"");
    Some(arg)
}

#[cfg(all(test, windows))]
#[test]
fn explorer_quotes_only_the_file_path() {
    let file = Path::new(r"C:\Users\John Smith\Downloads\a, b.zip");
    assert_eq!(explorer_selection(file).unwrap(), r#"/select,"C:\Users\John Smith\Downloads\a, b.zip""#);
    assert!(explorer_selection(Path::new("bad\"name")).is_none());
}

/// Opens the folder containing `path`, with the file selected where the file manager supports it.
pub fn reveal(path: &Path) {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        let Some(selection) = explorer_selection(path) else { return };
        let _ = std::process::Command::new(system_program("explorer.exe"))
            .raw_arg(selection)
            .spawn();
    }
    #[cfg(target_os = "macos")]
    {
        let _ = std::process::Command::new("open").arg("-R").arg(path).spawn();
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        let url = file_url(path);
        let shown = std::process::Command::new("dbus-send")
            .args([
                "--session",
                "--dest=org.freedesktop.FileManager1",
                "--type=method_call",
                "/org/freedesktop/FileManager1",
                "org.freedesktop.FileManager1.ShowItems",
                &format!("array:string:{url}"),
                "string:",
            ])
            .status()
            .is_ok_and(|status| status.success());
        if !shown {
            if let Some(parent) = path.parent() {
                let _ = std::process::Command::new("xdg-open").arg(parent).spawn();
            }
        }
    }
}

#[cfg(all(unix, not(target_os = "macos")))]
fn file_url(path: &Path) -> String {
    let absolute = if path.is_absolute() {
        path.to_path_buf()
    } else {
        std::env::current_dir().map(|dir| dir.join(path)).unwrap_or_else(|_| path.to_path_buf())
    };
    let mut url = String::from("file://");
    for byte in absolute.to_string_lossy().bytes() {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.' | b'~' | b'/') {
            url.push(byte as char);
        } else {
            url.push_str(&format!("%{byte:02X}"));
        }
    }
    url
}

/// Production endpoints are part of the build. TLS alone does not identify a Jubbio server.
/// Development builds can still point the client at a local or staging service.
pub fn env_endpoint(name: &str, default: &str) -> String {
    resolve_endpoint(default, cfg!(debug_assertions), || std::env::var(name).ok())
}

fn resolve_endpoint(default: &str, development: bool, read: impl FnOnce() -> Option<String>) -> String {
    if development {
        if let Some(value) = read() {
            let value = value.trim();
            if !value.is_empty() {
                return value.to_owned();
            }
        }
    }
    default.to_owned()
}

/// Whether `url` is a web address that may be handed to the shell: `http(s)://host`, with no
/// whitespace or control characters. `rundll32 url.dll,FileProtocolHandler`, `open` and `xdg-open`
/// start programs for `file:`, UNC and custom-protocol targets, so nothing else is passed on.
pub fn is_web_url(url: &str) -> bool {
    let url = url.trim();
    // the literal text is what the shell receives, so it must itself be `scheme://host…` (the URL parser
    // would also accept `https:///host` and `https:\\host`)
    let literal = url.split_once("://").is_some_and(|(_, rest)| !rest.starts_with('/') && !rest.starts_with('\\'));
    literal
        && !url.chars().any(|c| c.is_control() || c == ' ')
        && reqwest::Url::parse(url)
            .is_ok_and(|parsed| matches!(parsed.scheme(), "http" | "https") && parsed.host_str().is_some_and(|host| !host.is_empty()))
}

/// Opens a URL in the user's browser (used where an embedded view cannot be positioned).
pub fn open_url(url: &str) {
    if !is_web_url(url) {
        crate::diagnostics::record("Blocked a link that is not a web address");
        return;
    }
    #[cfg(windows)]
    {
        // `rundll32` avoids `cmd` metacharacters (`&`, `^`) in query strings.
        let _ = std::process::Command::new(system_program("rundll32.exe"))
            .args(["url.dll,FileProtocolHandler", url])
            .spawn();
    }
    #[cfg(target_os = "macos")]
    {
        let _ = std::process::Command::new("open").arg(url).spawn();
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        let _ = std::process::Command::new("xdg-open").arg(url).spawn();
    }
}

#[cfg(all(test, unix, not(target_os = "macos")))]
mod tests {
    use super::file_url;

    #[test]
    fn file_url_escapes_spaces_but_not_separators() {
        assert_eq!(
            file_url(std::path::Path::new("/tmp/a file/ç.txt")),
            "file:///tmp/a%20file/%C3%A7.txt"
        );
    }
}

#[cfg(test)]
mod url_tests {
    use super::{is_web_url, resolve_endpoint};

    #[test]
    fn production_endpoints_never_consult_the_environment() {
        for default in [
            "https://gateway.jubbio.com",
            "wss://realtime.jubbio.com/",
            "wss://livekit.jubbio.com",
            "https://jubbio.com",
        ] {
            assert_eq!(resolve_endpoint(default, false, || panic!("read an override")), default);
        }
    }

    #[test]
    fn development_endpoints_keep_local_and_staging_overrides() {
        let default = "https://gateway.jubbio.com";
        for url in ["http://127.0.0.1:8080", "ws://localhost:7880", "https://staging.example.test"] {
            assert_eq!(resolve_endpoint(default, true, || Some(format!(" {url} "))), url);
        }
        assert_eq!(resolve_endpoint(default, true, || Some("  ".into())), default);
        assert_eq!(resolve_endpoint(default, true, || None), default);
    }

    #[test]
    fn only_web_addresses_reach_the_shell() {
        assert!(is_web_url("https://jubbio.com/a?b=1&c=2"));
        assert!(is_web_url("http://example.com"));
        for bad in [
            "file:///C:/Windows/System32/calc.exe",
            "C:\\Windows\\System32\\calc.exe",
            "\\\\evil\\share\\a.exe",
            "ms-msdt:/id PCWDiagnostic",
            "javascript:alert(1)",
            "https:///nohost",
            "https://a b.com",
            "https://a.com/\n--flag",
            "calc.exe",
            "",
        ] {
            assert!(!is_web_url(bad), "{bad}");
        }
    }
}

#[cfg(all(test, windows))]
mod system_program_tests {
    #[test]
    fn the_windows_tools_are_found_by_full_path() {
        for name in ["reg.exe", "rundll32.exe", "explorer.exe"] {
            let path = super::system_program(name);
            assert!(path.is_absolute() && path.exists(), "{}", path.display());
        }
    }
}
