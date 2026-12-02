//! Saves an attachment straight to disk, like the web's `downloadFileDirect`: the file goes to the
//! user's Downloads folder without a dialog, under its own name (a number is added when the name
//! is taken), and the file manager opens with the saved file selected once it is there.
use std::path::{Path, PathBuf};
use std::sync::{Arc, atomic::{AtomicU8, Ordering}};
use std::time::Duration;

fn downloads_dir() -> PathBuf {
    let dir = crate::platform::home().unwrap_or_default().join("Downloads");
    if dir.is_dir() { dir } else { std::env::temp_dir() }
}

/// A file name that is safe on Windows: no separators or reserved characters, never empty.
fn clean_name(name: &str) -> String {
    let cleaned: String = name
        .chars()
        .map(|c| if matches!(c, '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*') || c.is_control() { '_' } else { c })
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
fn create_new(path: &Path) -> std::io::Result<std::fs::File> {
    std::fs::OpenOptions::new().write(true).create_new(true).open(path)
}

/// The name a URL ends in (`.../clip.mp4?x=1` gives `clip.mp4`).
fn name_of_url(url: &str) -> String {
    let path = url.split(['?', '#']).next().unwrap_or(url);
    let last = path.rsplit('/').next().unwrap_or("");
    clean_name(last)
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

/// Downloads `url` in the background. `filename` is the attachment's own name when it is known.
pub fn start(url: &str, filename: Option<&str>) {
    let url = url.to_owned();
    let name = filename.filter(|n| !n.trim().is_empty()).map(clean_name).unwrap_or_else(|| name_of_url(&url));
    std::thread::spawn(move || {
        let result = (|| -> Result<PathBuf, String> {
            let response = reqwest::blocking::Client::new()
                .get(&url)
                .send()
                .and_then(|r| r.error_for_status())
                .map_err(|e| e.to_string())?;
            if response.content_length().is_some_and(|size| size > MAX_SAVED_BYTES) {
                return Err("the file is too large".to_owned());
            }
            let bytes = response.bytes().map_err(|e| e.to_string())?;
            if bytes.len() as u64 > MAX_SAVED_BYTES {
                return Err("the file is too large".to_owned());
            }
            let path = free_path(&downloads_dir(), &name);
            std::io::Write::write_all(&mut create_new(&path).map_err(|e| e.to_string())?, &bytes).map_err(|e| e.to_string())?;
            Ok(path)
        })();
        match result {
            Ok(path) => crate::platform::reveal(&path),
            Err(error) => crate::diagnostics::record(&format!("Download failed: {error}")),
        }
    });
}

/// Writes `bytes` into the Downloads folder under `name` (a number is added when it is taken).
pub(crate) fn save_bytes(name: &str, bytes: &[u8]) -> Result<PathBuf, String> {
    let path = free_path(&downloads_dir(), &clean_name(name));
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
        .get(url).send().and_then(|response| response.error_for_status())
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
        let selection = cx.prompt_for_new_path(&downloads_dir(), Some(&name));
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
