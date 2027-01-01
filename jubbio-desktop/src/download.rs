//! Saving files. Attachments and media ask where to save, as the web's `downloadFileDirect` did in the desktop app,
//! and the file manager opens with the saved file selected once it is there. The account exports (`save_bytes`) go
//! straight to the Downloads folder.
use crate::http_log::LoggedSend as _;
use std::path::{Path, PathBuf};
use std::sync::{Arc, atomic::{AtomicU8, Ordering}};
use std::time::Duration;

/// The user's Downloads folder, or else their home folder. Never the shared temporary directory: backup codes and
/// account exports are saved here, and another user of the machine could read them there.
fn downloads_dir() -> Option<PathBuf> {
    let home = crate::platform::home()?;
    let plain = home.join("Downloads");
    if plain.is_dir() {
        return Some(plain);
    }
    #[cfg(unix)]
    if let Some(dir) = xdg_download_dir(&home).filter(|dir| dir.is_dir()) {
        return Some(dir);
    }
    home.is_dir().then_some(home)
}

/// `XDG_DOWNLOAD_DIR` from the environment or from `user-dirs.dirs` (localized folders such as `~/İndirilenler`).
#[cfg(unix)]
fn xdg_download_dir(home: &Path) -> Option<PathBuf> {
    let resolve = |value: &str| {
        let value = value.trim().trim_matches('"');
        let path = match value.strip_prefix("$HOME") {
            Some(rest) => home.join(rest.trim_start_matches('/')),
            None => PathBuf::from(value),
        };
        path.is_absolute().then_some(path)
    };
    if let Some(value) = std::env::var("XDG_DOWNLOAD_DIR").ok() {
        if let Some(path) = resolve(&value) {
            return Some(path);
        }
    }
    let config = std::env::var_os("XDG_CONFIG_HOME").map(PathBuf::from).filter(|dir| dir.is_absolute()).unwrap_or_else(|| home.join(".config"));
    let text = std::fs::read_to_string(config.join("user-dirs.dirs")).ok()?;
    text.lines().find_map(|line| resolve(line.trim().strip_prefix("XDG_DOWNLOAD_DIR=")?))
}

/// Do not let invisible formatting controls reorder or disguise a file's extension.
/// Keep the original attachment name for API references and media lookup.
pub(crate) fn display_name(name: &str) -> String {
    static HIDDEN: std::sync::LazyLock<regex::Regex> =
        std::sync::LazyLock::new(|| regex::Regex::new(r"[\p{Cc}\p{Cf}]").unwrap());
    HIDDEN.replace_all(name, "_").into_owned()
}

/// A file name that is safe on Windows: no separators or reserved characters, never empty.
fn clean_name(name: &str) -> String {
    let cleaned: String = display_name(name)
        .chars()
        .map(|c| if matches!(c, '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*') { '_' } else { c })
        .collect();
    let cleaned = cleaned.trim().trim_matches('.').trim().to_owned();
    // Windows device names (`CON`, `NUL`, `COM1` ..., with or without an extension) are not files
    let stem = cleaned.split('.').next().unwrap_or("").to_ascii_uppercase();
    let reserved = matches!(stem.as_str(), "CON" | "PRN" | "AUX" | "NUL" | "CONIN$" | "CONOUT$")
        || (stem.len() == 4 && (stem.starts_with("COM") || stem.starts_with("LPT")) && stem.as_bytes()[3].is_ascii_digit());
    if cleaned.is_empty() { "download".into() } else if reserved { format!("_{cleaned}") } else { cleaned }
}

/// The most a file saved without a dialog may be (2 GiB); `bytes()` holds the whole body in memory.
const MAX_SAVED_BYTES: u64 = 2 * 1024 * 1024 * 1024;

/// Creates `path` for writing; it must not exist yet and is never written through a link.
/// On Unix only the owner may read it (0600).
fn create_new(path: &Path) -> std::io::Result<std::fs::File> {
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    options.open(path)
}

/// The name a URL ends in (`.../clip.mp4?x=1` gives `clip.mp4`).
fn name_of_url(url: &str) -> String {
    let path = url.split(['?', '#']).next().unwrap_or(url);
    let last = path.rsplit('/').next().unwrap_or("");
    clean_name(last)
}

#[test]
fn file_names_show_the_real_extension_in_chat_and_save_dialogs() {
    for control in ['\u{202e}', '\u{2067}', '\u{061c}', '\u{200b}', '\u{feff}', '\n'] {
        let name = format!("özet{control}gif.pdf");
        assert_eq!(display_name(&name), "özet_gif.pdf");
        assert_eq!(clean_name(&name), "özet_gif.pdf");
        assert_eq!(name_of_url(&format!("https://example.org/{name}?v=2")), "özet_gif.pdf");
    }
    assert_eq!(clean_name("İstanbul 東京 صورة.png"), "İstanbul 東京 صورة.png");
    assert_eq!(clean_name("CON.txt"), "_CON.txt");
}

/// `name`, or `name (1).ext`, `name (2).ext` ... the first one that does not exist yet.
fn free_path(dir: &Path, name: &str) -> PathBuf {
    let first = dir.join(name);
    if !first.exists() {
        return first;
    }
    let (stem, ext) = match name.rsplit_once('.') {
        Some((stem, ext)) if !stem.is_empty() => (stem.to_owned(), format!(".{ext}")),
        _ => (name.to_owned(), String::new()),
    };
    (1..1000).map(|n| dir.join(format!("{stem} ({n}){ext}"))).find(|p| !p.exists()).unwrap_or(first)
}

static REQUESTS: std::sync::Mutex<Vec<(String, String)>> = std::sync::Mutex::new(Vec::new());

/// Asks for `url` to be saved; `filename` is the attachment's own name when it is known. The main window picks the
/// request up and shows the save dialog.
pub fn start(url: &str, filename: Option<&str>) {
    let request = (url.to_owned(), filename.unwrap_or_default().to_owned());
    REQUESTS.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).push(request);
}

pub(crate) fn take_requests() -> Vec<(String, String)> {
    std::mem::take(&mut *REQUESTS.lock().unwrap_or_else(|poisoned| poisoned.into_inner()))
}

/// Writes `bytes` into the Downloads folder under `name` (a number is added when it is taken).
pub(crate) fn save_bytes(name: &str, bytes: &[u8]) -> Result<PathBuf, String> {
    let dir = downloads_dir().ok_or_else(|| "no Downloads folder".to_owned())?;
    let path = free_path(&dir, &clean_name(name));
    std::io::Write::write_all(&mut create_new(&path).map_err(|error| error.to_string())?, bytes).map_err(|error| error.to_string())?;
    Ok(path)
}

const INDETERMINATE: u8 = u8::MAX;

pub(crate) fn save_attachment(
    url: &str,
    path: &Path,
    progress: &AtomicU8,
) -> Result<(), String> {
    use std::io::{Read, Write};
    let url = reqwest::Url::parse(url).map_err(|error| error.to_string())?;
    if !matches!(url.scheme(), "http" | "https") {
        return Err("Unsupported attachment URL".into());
    }
    let mut response = reqwest::blocking::Client::builder()
        .connect_timeout(Duration::from_secs(15))
        .timeout(Duration::from_secs(600))
        .build().map_err(|error| error.to_string())?
        .get(url).send_logged().and_then(|response| response.error_for_status())
        .map_err(|error| error.to_string())?;
    let total = response.content_length().filter(|size| *size > 0);
    if total.is_some_and(|size| size > MAX_SAVED_BYTES) {
        return Err("the file is too large".into());
    }
    let directory = path.parent().ok_or("Missing download directory")?;
    let partial = directory.join(format!(".jubbio-download-{:032x}.part", rand::random::<u128>()));
    let result = (|| -> std::io::Result<()> {
        let mut file = std::fs::OpenOptions::new().write(true).create_new(true).open(&partial)?;
        let mut buffer = [0u8; 64 * 1024];
        let mut received = 0u64;
        if total.is_some() { progress.store(0, Ordering::Relaxed); }
        loop {
            let bytes = response.read(&mut buffer)?;
            if bytes == 0 { break; }
            file.write_all(&buffer[..bytes])?;
            received = received.saturating_add(bytes as u64);
            if received > MAX_SAVED_BYTES {
                return Err(std::io::Error::other("the file is too large"));
            }
            if let Some(total) = total {
                progress.store((received.saturating_mul(100) / total).min(99) as u8, Ordering::Relaxed);
            }
        }
        file.flush()?;
        drop(file);
        std::fs::rename(&partial, path)?;
        progress.store(100, Ordering::Relaxed);
        Ok(())
    })();
    if result.is_err() { let _ = std::fs::remove_file(&partial); }
    result.map_err(|error| error.to_string())
}

pub(crate) struct ChatDownload {
    progress: Arc<AtomicU8>,
    active: bool,
}

impl crate::home::HomeView {
    pub(crate) fn chat_download_label(&self, url: &str) -> Option<String> {
        let download = self.message_ui.downloads.get(url)?;
        let progress = download.progress.load(Ordering::Relaxed);
        Some(if !download.active {
            crate::i18n::tr("chat.attachment.downloadStarted").to_owned()
        } else if progress == INDETERMINATE {
            crate::i18n::tr("chat.attachment.downloading").to_owned()
        } else {
            crate::i18n::format("app.downloading", &[("progress", &progress.to_string())])
        })
    }

    pub(crate) fn download_chat_attachment(&mut self, url: String, name: String, cx: &mut gpui::Context<Self>) {
        if self.message_ui.downloads.get(&url).is_some_and(|download| download.active) { return; }
        let name = if name.trim().is_empty() { name_of_url(&url) } else { clean_name(&name) };
        let selection = cx.prompt_for_new_path(&downloads_dir().unwrap_or_default(), Some(&name));
        let progress = Arc::new(AtomicU8::new(INDETERMINATE));
        self.message_ui.downloads.insert(url.clone(), ChatDownload { progress: progress.clone(), active: true });
        let generation = self.realtime.generation;
        cx.spawn(async move |this, cx| {
            let Ok(Ok(Some(path))) = selection.await else {
                let _ = this.update(cx, |this, cx| {
                    if this.realtime.generation == generation {
                        this.message_ui.downloads.remove(&url);
                        cx.notify();
                    }
                });
                return;
            };
            let worker_url = url.clone();
            let worker_progress = progress.clone();
            let worker_path = path.clone();
            let work = cx.background_executor().spawn(async move { save_attachment(&worker_url, &worker_path, &worker_progress) });
            let update_url = url.clone();
            let weak = this.clone();
            let ticker = cx.spawn(async move |cx| {
                let mut last = INDETERMINATE;
                loop {
                    cx.background_executor().timer(Duration::from_millis(100)).await;
                    let current = progress.load(Ordering::Relaxed);
                    if current == last { continue; }
                    last = current;
                    if !weak.update(cx, |this, cx| {
                        if this.realtime.generation != generation || !this.message_ui.downloads.contains_key(&update_url) {
                            return false;
                        }
                        cx.notify();
                        true
                    }).unwrap_or(false) { break; }
                }
            });
            let result = work.await;
            drop(ticker);
            let _ = this.update(cx, |this, cx| {
                if this.realtime.generation != generation { return; }
                if result.is_ok() {
                    if let Some(download) = this.message_ui.downloads.get_mut(&url) { download.active = false; }
                    crate::platform::reveal(&path);
                } else {
                    this.message_ui.downloads.remove(&url);
                    this.toast(crate::auth::ToastKind::Error, crate::i18n::tr("chat.downloadFile"),
                        crate::i18n::tr("common.error"), cx);
                }
                cx.notify();
            });
            if result.is_ok() {
                cx.background_executor().timer(Duration::from_secs(2)).await;
                let _ = this.update(cx, |this, cx| {
                    if this.realtime.generation == generation
                        && this.message_ui.downloads.get(&url).is_some_and(|download| !download.active)
                    {
                        this.message_ui.downloads.remove(&url);
                        cx.notify();
                    }
                });
            }
        }).detach();
        cx.notify();
    }
}
