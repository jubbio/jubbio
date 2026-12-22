//! The desktop client's self-update (`electron/main.cjs` → `setupAutoUpdater`, the splash's update states, `useElectronUpdater`,
//! the header's `ElectronUpdateButton`), without Electron: the feed is the `latest.yml` family electron-builder publishes
//! (`feed.rs`); the file it lists for Windows is the new `Jubbio.exe` itself. It is verified by its SHA-512 and handed to
//! `Jubbio-Updater.exe` (`../updater`), which swaps it in behind its own progress window and starts the new version.
//!
//! Checks run in the background. An available update found before the first READY
//! uses the startup installer. Once the account is live, downloads leave the
//! window usable and the header offers a restart.
//!
//! Automatic installation uses the Windows helper, macOS app bundle, or the running Linux AppImage.
pub mod feed;
#[cfg(any(unix, test))]
mod unix;
mod ui;

use crate::home::HomeView;
use gpui::{AppContext as _, Context};
use sha2::{Digest, Sha512};
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

const RECHECK: Duration = Duration::from_secs(6 * 60 * 60);
/// The most an installer without an announced size may be (1 GiB).
const MAX_INSTALLER_BYTES: u64 = 1 << 30;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Status {
    Idle,
    Checking,
    Available,
    NotAvailable,
    Downloading,
    Downloaded,
    Installing,
    Error(String),
}

/// What the update dialog follows: the updater itself, or a look at the feed that installs nothing
/// (development, MSIX) with the answer it got.
pub(crate) enum Asked {
    Live,
    Look(Status, Option<String>),
}

#[derive(Default)]
pub struct Progress {
    transferred: AtomicU64,
    total: AtomicU64,
}

pub struct Updater {
    pub status: Status,
    pub release: Option<feed::Release>,
    pub(crate) progress: Arc<Progress>,
    downloaded: Option<PathBuf>,
    /// The start-up update screen is up.
    pub gate: bool,
    started: bool,
    last_check: Option<Instant>,
    /// The dialog the tray's "check for updates" opens.
    pub(crate) dialog: Option<Asked>,
    task: Option<gpui::Task<()>>,
    ticker: Option<gpui::Task<()>>,
}

impl Default for Updater {
    fn default() -> Self {
        Self { status: Status::Idle, release: None, progress: Arc::default(), downloaded: None, gate: false, started: false, last_check: None, dialog: None, task: None, ticker: None }
    }
}

/// `!isDev`: a development build leaves the updater alone unless a feed is named.
fn enabled() -> bool {
    #[cfg(windows)]
    {
        use windows_sys::Win32::{
            Foundation::ERROR_INSUFFICIENT_BUFFER,
            Storage::Packaging::Appx::GetCurrentPackageFullName,
        };
        let mut length = 0;
        // The size query reports a package identity without needing to allocate the name.
        // MSIX installations receive updates through their package manager.
        if unsafe { GetCurrentPackageFullName(&mut length, std::ptr::null_mut()) }
            == ERROR_INSUFFICIENT_BUFFER
        {
            return false;
        }
    }
    // A Flatpak is updated by `flatpak update` / the software centre, never by the app itself.
    if crate::platform::flatpak() {
        return false;
    }
    !cfg!(debug_assertions) || std::env::var_os("JUBBIO_UPDATE_URL").is_some()
}

#[cfg(windows)]
const BUNDLED_UPDATER: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/bundled-updater.exe"));

/// Whether this installation downloads and applies updates itself (Windows through its updater, an app bundle on macOS,
/// an AppImage on Linux); any other install is only told the address.
fn self_updating() -> bool {
    #[cfg(unix)]
    { unix::can_apply() }
    #[cfg(windows)]
    {
        // Portable builds without a trusted helper use the existing manual download path.
        (!BUNDLED_UPDATER.is_empty() || cfg!(debug_assertions))
            && std::env::current_exe().is_ok_and(|exe| exe.with_file_name("Jubbio-Updater.exe").is_file())
    }
    #[cfg(not(any(windows, unix)))]
    { false }
}

fn fetch_release(base: &str, current: &str) -> Result<Option<feed::Release>, String> {
    use std::io::Read as _;

    let platform = feed::Platform::current();
    let url = feed::feed_url(base, platform);
    if !feed::is_secure(&url) {
        return Err("the update feed is not served over https".to_owned());
    }
    let client = reqwest::blocking::Client::builder()
        .connect_timeout(Duration::from_secs(10))
        .timeout(Duration::from_secs(20))
        .redirect(secure_redirects())
        .build()
        .map_err(|error| error.to_string())?;
    let response = client.get(&url).send().map_err(|error| error.to_string())?;
    if response.status() == reqwest::StatusCode::NOT_FOUND {
        return Ok(None);
    }
    if !response.status().is_success() {
        return Err(format!("HTTP {}", response.status().as_u16()));
    }
    const FEED_LIMIT: u64 = 1024 * 1024;
    let mut bytes = Vec::new();
    response.take(FEED_LIMIT + 1).read_to_end(&mut bytes).map_err(|error| error.to_string())?;
    if bytes.len() as u64 > FEED_LIMIT {
        return Err("the update feed is too large".to_owned());
    }
    let text = std::str::from_utf8(&bytes).map_err(|_| "the update feed is not text".to_owned())?;
    let Some(release) = feed::parse(text, platform) else { return Ok(None) };
    let tagged = feed::release_base(base, &release.version).ok_or("invalid GitHub release version")?;
    // The feed names the installer's checksum, so the feed itself is what must be trusted: with a public
    // key built in, it has to carry a valid signature made with the matching private key.
    if let Some(key) = feed::public_key() {
        let signature = client
            .get(feed::signature_url(&feed::feed_url(&tagged, platform)))
            .send()
            .and_then(|response| response.error_for_status())
            .map_err(|error| format!("the update feed's signature could not be read: {error}"))?;
        let mut encoded = String::new();
        signature.take(257).read_to_string(&mut encoded).map_err(|error| error.to_string())?;
        if encoded.len() > 256 { return Err("the update signature is too large".to_owned()); }
        feed::verify_signature(&bytes, &encoded, key).map_err(|error| format!("the update feed is not signed correctly: {error}"))?;
    } else if base.trim_end_matches('/') == feed::DEFAULT_BASE {
        return Err("the GitHub update signing key is missing from this build".to_owned());
    } else {
        eprintln!("updater: no update signing key is built in, the feed is not signature-checked");
    }
    Ok(feed::newer(current, &release.version).then_some(release))
}

/// Redirects are followed only to `https` (or this machine): a server cannot bounce an update download to plain http.
fn secure_redirects() -> reqwest::redirect::Policy {
    reqwest::redirect::Policy::custom(|attempt| {
        if attempt.previous().len() >= 5 {
            attempt.error("too many redirects")
        } else if feed::is_secure(attempt.url().as_str()) {
            attempt.follow()
        } else {
            attempt.error("redirect to an insecure address")
        }
    })
}

/// The folder an update is saved in: the user's own cache (not the shared temp folder, where another
/// account could swap the file between the check and the install), readable by this user only.
fn update_dir() -> PathBuf {
    let dir = crate::platform::cache_dir().unwrap_or_else(std::env::temp_dir).join("update");
    let _ = std::fs::create_dir_all(&dir);
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o700));
    }
    dir
}

/// Keep the verified file open without write/delete sharing until CreateProcess returns.
#[cfg(windows)]
fn open_helper(path: &std::path::Path, expected: &[u8]) -> std::io::Result<std::fs::File> {
    use std::io::{Error, ErrorKind, Read};
    use std::os::windows::fs::OpenOptionsExt;
    use windows_sys::Win32::Storage::FileSystem::FILE_SHARE_READ;

    let mut file = std::fs::OpenOptions::new().read(true).share_mode(FILE_SHARE_READ).open(path)?;
    let mismatch = || Error::new(ErrorKind::InvalidData, "Updater does not match this version of Jubbio");
    if expected.is_empty() || file.metadata()?.len() != expected.len() as u64 {
        return Err(mismatch());
    }
    let mut buffer = [0u8; 16384];
    for chunk in expected.chunks(buffer.len()) {
        let bytes = &mut buffer[..chunk.len()];
        file.read_exact(bytes)?;
        if bytes != chunk {
            return Err(mismatch());
        }
    }
    Ok(file)
}

/// Reuse the installed helper when it matches. In-place upgrades can leave an older helper
/// next to the app, so those installations still need the current version from the bundle.
#[cfg(windows)]
fn windows_updater(
    app: &std::path::Path,
    bundled: &[u8],
    cache: impl FnOnce() -> Option<PathBuf>,
) -> Result<(PathBuf, std::fs::File), String> {
    use std::io::Write as _;

    let installed = app.with_file_name("Jubbio-Updater.exe");
    if bundled.is_empty() {
        if !cfg!(debug_assertions) {
            return Err("No bundled Windows updater".into());
        }
        let file = std::fs::File::open(&installed).map_err(|error| error.to_string())?;
        return Ok((installed, file));
    }
    if let Ok(file) = open_helper(&installed, bundled) {
        return Ok((installed, file));
    }
    let dir = cache().ok_or("Jubbio cache directory not found")?
        .join("update").join(concat!("helper-", env!("CARGO_PKG_VERSION")));
    std::fs::create_dir_all(&dir).map_err(|error| error.to_string())?;
    let helper = dir.join("Jubbio-Updater.exe");
    if let Ok(file) = open_helper(&helper, bundled) {
        return Ok((helper, file));
    }

    let staging = helper.with_extension(format!("{:016x}.tmp", rand::random::<u64>()));
    let mut file = std::fs::OpenOptions::new().write(true).create_new(true).open(&staging)
        .map_err(|error| error.to_string())?;
    let written = file.write_all(bundled);
    drop(file);
    if let Err(error) = written.and_then(|_| std::fs::rename(&staging, &helper)) {
        let _ = std::fs::remove_file(&staging);
        // Another instance may already have installed the expected file.
        let file = open_helper(&helper, bundled).map_err(|_| error.to_string())?;
        return Ok((helper, file));
    }
    let file = open_helper(&helper, bundled).map_err(|error| error.to_string())?;
    Ok((helper, file))
}

/// Downloads the installer, counting what arrived, and checks its size and SHA-512 (base64, like the feed).
fn download(url: &str, destination: &PathBuf, expected_sum: &str, expected_size: u64, progress: &Progress) -> Result<(), String> {
    use std::io::{Read, Write};
    if !feed::is_secure(url) {
        return Err("the installer is not served over https".to_owned());
    }
    if let Some(folder) = destination.parent() {
        std::fs::create_dir_all(folder).map_err(|error| error.to_string())?;
    }
    let client = reqwest::blocking::Client::builder()
        .connect_timeout(Duration::from_secs(15))
        .timeout(Duration::from_secs(30 * 60))
        .redirect(secure_redirects())
        .build()
        .map_err(|error| error.to_string())?;
    let mut response = client.get(url).send().map_err(|error| error.to_string())?;
    if !response.status().is_success() {
        return Err(format!("HTTP {}", response.status().as_u16()));
    }
    progress.transferred.store(0, Ordering::Relaxed);
    progress.total.store(response.content_length().unwrap_or(expected_size), Ordering::Relaxed);
    // a file that is already there (an older download) is replaced, never written through
    let _ = std::fs::remove_file(destination);
    let mut file = std::fs::OpenOptions::new().write(true).create_new(true).open(destination).map_err(|error| error.to_string())?;
    let mut hasher = Sha512::new();
    let mut buffer = vec![0u8; 64 * 1024];
    let mut total = 0u64;
    loop {
        let read = response.read(&mut buffer).map_err(|error| error.to_string())?;
        if read == 0 {
            break;
        }
        total += read as u64;
        // the feed announced the size: a server that sends more is cut off (and an unannounced size is capped)
        if total > if expected_size != 0 { expected_size } else { MAX_INSTALLER_BYTES } {
            drop(file);
            let _ = std::fs::remove_file(destination);
            return Err("size mismatch: the installer is larger than the feed announced".to_owned());
        }
        file.write_all(&buffer[..read]).map_err(|error| error.to_string())?;
        hasher.update(&buffer[..read]);
        progress.transferred.store(total, Ordering::Relaxed);
    }
    file.flush().map_err(|error| error.to_string())?;
    drop(file);
    use base64::Engine as _;
    let sum = base64::engine::general_purpose::STANDARD.encode(hasher.finalize());
    if expected_size != 0 && total != expected_size {
        let _ = std::fs::remove_file(destination);
        return Err(format!("size mismatch ({total} of {expected_size} bytes)"));
    }
    if sum != expected_sum {
        let _ = std::fs::remove_file(destination);
        return Err("sha512 checksum mismatch".to_owned());
    }
    Ok(())
}

impl HomeView {
    /// Called every frame: the first call starts the start-up check, later ones the six-hourly check.
    pub(crate) fn updater_pump(&mut self, cx: &mut Context<Self>) {
        if !self.updater.started {
            self.updater.started = true;
            #[cfg(debug_assertions)]
            if let Ok(mode) = std::env::var("JUBBIO_UPDATE_PREVIEW") {
                self.updater_preview(&mode, cx);
                return;
            }
            if !enabled() {
                return;
            }
            self.updater_check(cx);
            return;
        }
        let due = self.updater.last_check.is_some_and(|at| at.elapsed() > RECHECK);
        if due && matches!(self.updater.status, Status::NotAvailable | Status::Idle | Status::Error(_)) && !self.updater.gate {
            self.updater_check(cx);
        }
    }

    /// Development only (`JUBBIO_UPDATE_PREVIEW`): plays the start-up update screen without a feed or a
    /// download. `error` shows the failure card ("Atla" opens the app); anything else runs checking (2 s) →
    /// a fake 214 MB download (8 s) → downloaded → installing (3 s), then the app opens. Nothing is fetched
    /// or installed.
    #[cfg(debug_assertions)]
    fn updater_preview(&mut self, mode: &str, cx: &mut Context<Self>) {
        self.updater.gate = true;
        self.updater.release = Some(feed::Release {
            version: "0.124.0".into(),
            file: String::new(),
            sha512: String::new(),
            size: 214 * 1_048_576,
        });
        if mode == "error" {
            self.updater.status = Status::Error("Önizleme: güncelleme sunucusuna ulaşılamadı.".into());
            cx.notify();
            return;
        }
        self.updater.status = Status::Checking;
        cx.notify();
        let progress = self.updater.progress.clone();
        self.updater.task = Some(cx.spawn(async move |this, cx| {
            let executor = cx.background_executor().clone();
            let pause = |ms| executor.timer(Duration::from_millis(ms));
            pause(2000).await;
            let total = 214 * 1_048_576u64;
            progress.transferred.store(0, Ordering::Relaxed);
            progress.total.store(total, Ordering::Relaxed);
            let _ = this.update(cx, |this, cx| {
                this.updater.status = Status::Downloading;
                cx.notify();
            });
            for step in 1..=80u64 {
                pause(100).await;
                progress.transferred.store(total * step / 80, Ordering::Relaxed);
                let _ = this.update(cx, |_, cx| cx.notify());
            }
            for (status, ms) in [(Status::Downloaded, 1000), (Status::Installing, 3000)] {
                let _ = this.update(cx, |this, cx| {
                    this.updater.status = status;
                    cx.notify();
                });
                pause(ms).await;
            }
            let _ = this.update(cx, |this, cx| {
                this.updater.status = Status::NotAvailable;
                this.updater.gate = false;
                cx.notify();
            });
        }));
    }

    /// `check-for-updates`.
    pub(crate) fn updater_check(&mut self, cx: &mut Context<Self>) {
        if !enabled() || matches!(self.updater.status, Status::Checking | Status::Downloading | Status::Installing) {
            return;
        }
        let startup = self.updater.last_check.is_none() && self.updater.dialog.is_none();
        self.updater.status = Status::Checking;
        self.updater.last_check = Some(Instant::now());
        let (base, current) = (feed::base(), env!("CARGO_PKG_VERSION").to_owned());
        let work = cx.background_spawn(async move { fetch_release(&base, &current) });
        self.updater.task = Some(cx.spawn(async move |this, cx| {
            let result = work.await;
            let _ = this.update(cx, |this, cx| {
                match result {
                    Ok(None) => {
                        this.updater.status = Status::NotAvailable;
                        this.updater.gate = false;
                    }
                    Ok(Some(release)) => {
                        this.updater.release = Some(release);
                        this.updater.status = Status::Available;
                        if self_updating() {
                            // Only a real update may take over the startup screen.
                            this.updater.gate = startup && !this.realtime.snapshot_ready;
                            this.updater_download(cx);
                        } else {
                            // nothing installs by itself here: the header offers the address
                            this.updater.gate = false;
                        }
                    }
                    Err(message) => {
                        eprintln!("updater: the check failed: {message}");
                        this.updater.status = Status::Error(message);
                        this.updater.gate = false;
                    }
                }
                cx.notify();
            });
        }));
        cx.notify();
    }

    /// The tray's "check for updates": a dialog that follows the check. A build that cannot replace
    /// itself (development, MSIX) only looks the feed up and installs nothing.
    pub(crate) fn updater_check_by_user(&mut self, cx: &mut Context<Self>) {
        if enabled() {
            self.updater.dialog = Some(Asked::Live);
            if matches!(self.updater.status, Status::Idle | Status::NotAvailable | Status::Error(_)) {
                self.updater_check(cx);
            }
        } else {
            self.updater_check_only(cx);
        }
        cx.notify();
    }

    fn updater_check_only(&mut self, cx: &mut Context<Self>) {
        self.updater.dialog = Some(Asked::Look(Status::Checking, None));
        let (base, current) = (feed::base(), env!("CARGO_PKG_VERSION").to_owned());
        let work = cx.background_spawn(async move { fetch_release(&base, &current) });
        self.updater.task = Some(cx.spawn(async move |this, cx| {
            let result = work.await;
            let _ = this.update(cx, |this, cx| {
                // closed meanwhile: the answer has nowhere to go
                if this.updater.dialog.is_some() {
                    this.updater.dialog = Some(match result {
                        Ok(None) => Asked::Look(Status::NotAvailable, None),
                        Ok(Some(release)) => Asked::Look(Status::Available, Some(release.version)),
                        Err(message) => Asked::Look(Status::Error(message), None),
                    });
                    cx.notify();
                }
            });
        }));
    }

    /// `download-update` (the real one starts by itself after a check, like `autoDownload: true`).
    pub(crate) fn updater_download(&mut self, cx: &mut Context<Self>) {
        let Some(release) = self.updater.release.clone() else { return };
        if matches!(self.updater.status, Status::Downloading | Status::Installing | Status::Downloaded) {
            return;
        }
        let base = feed::base();
        let Some(url) = feed::release_url(&base, &release) else {
            self.updater.status = Status::Error("invalid GitHub release version".to_owned());
            cx.notify();
            return;
        };
        if !self_updating() {
            #[cfg(windows)]
            let url = if base == feed::DEFAULT_BASE {
                let package = format!("Jubbio-Windows-{}.zip", release.version);
                feed::file_url(&feed::release_base(&base, &release.version).unwrap_or(base), &package)
            } else { url };
            // The feed of Linux names only the AppImage, which is the wrong package for a deb or rpm installation.
            #[cfg(target_os = "linux")]
            let url = feed::release_page(&base, &release.version).unwrap_or(url);
            crate::platform::open_url(&url);
            return;
        }
        self.updater.status = Status::Downloading;
        let progress = self.updater.progress.clone();
        progress.transferred.store(0, Ordering::Relaxed);
        progress.total.store(release.size, Ordering::Relaxed);
        let destination = update_dir().join(feed::file_name(&release.file));
        let (sum, size) = (release.sha512.clone(), release.size);
        let path = destination.clone();
        let counted = progress.clone();
        let work = cx.background_spawn(async move { download(&url, &path, &sum, size, &counted) });
        // the screen follows the counting
        self.updater.ticker = Some(cx.spawn(async move |this, cx| loop {
            cx.background_executor().timer(Duration::from_millis(200)).await;
            let more = this.update(cx, |this, cx| {
                cx.notify();
                this.updater.status == Status::Downloading
            });
            if !more.unwrap_or(false) {
                break;
            }
        }));
        self.updater.task = Some(cx.spawn(async move |this, cx| {
            let result = work.await;
            let _ = this.update(cx, |this, cx| {
                match result {
                    Ok(()) => {
                        this.updater.downloaded = Some(destination);
                        this.updater.status = Status::Downloaded;
                        // at start-up the update goes in at once (after a moment, like the splash)
                        if this.updater.gate {
                            this.updater.task = Some(cx.spawn(async move |this, cx| {
                                cx.background_executor().timer(Duration::from_millis(1500)).await;
                                let _ = this.update(cx, |this, cx| this.updater_install(cx));
                            }));
                        }
                    }
                    Err(message) => {
                        eprintln!("updater: the download failed: {message}");
                        this.updater.status = Status::Error(message);
                    }
                }
                cx.notify();
            });
        }));
        cx.notify();
    }

    /// `install-update`: starts the installer silently and leaves, so it can replace the files.
    pub(crate) fn updater_install(&mut self, cx: &mut Context<Self>) {
        let Some(path) = self.updater.downloaded.clone().filter(|_| self.updater.status == Status::Downloaded) else { return };
        self.updater.status = Status::Installing;
        cx.notify();
        #[cfg(windows)]
        {
            if let Err(error) = self.updater_hand_over(&path) {
                self.updater.status = Status::Error(error);
                cx.notify();
                return;
            }
        }
        #[cfg(not(windows))]
        {
            if let Err(error) = self.updater_hand_over_unix(&path) {
                eprintln!("updater: {error}");
                self.updater.status = Status::Error(error);
                if let Some(url) = self.updater.release.as_ref().and_then(|release| feed::release_url(&feed::base(), release)) {
                    crate::platform::open_url(&url);
                }
                cx.notify();
                return;
            }
        }
        cx.spawn(async move |_, cx| {
            cx.background_executor().timer(Duration::from_millis(500)).await;
            let _ = cx.update(|cx| cx.quit());
        })
        .detach();
    }

    /// macOS and Linux: a detached script replaces the app once this process has ended (`unix.rs`).
    #[cfg(not(windows))]
    fn updater_hand_over_unix(&self, downloaded: &std::path::Path) -> Result<(), String> {
        let plan = if cfg!(target_os = "macos") {
            let me = std::env::current_exe().map_err(|error| error.to_string())?;
            unix::plan_mac(&me, downloaded)?
        } else {
            unix::plan_linux(std::env::var_os("APPIMAGE").as_deref(), downloaded)?
        };
        unix::start(&plan, std::process::id())
    }

    /// Starts the Windows updater: it waits for this process to end, checks the downloaded file against
    /// the feed's SHA-512, swaps it for `Jubbio.exe` behind its own progress window and starts the new version.
    #[cfg(windows)]
    fn updater_hand_over(&self, downloaded: &std::path::Path) -> Result<(), String> {
        use std::os::windows::process::CommandExt;
        let me = std::env::current_exe().map_err(|error| error.to_string())?;
        let (updater, _helper_lock) = windows_updater(&me, BUNDLED_UPDATER, crate::platform::cache_dir)?;
        let mut command = std::process::Command::new(&updater);
        command
            .arg("--pid")
            .arg(std::process::id().to_string())
            .arg("--target")
            .arg(&me)
            .arg("--source")
            .arg(downloaded)
            .arg("--from")
            .arg(env!("CARGO_PKG_VERSION"))
            .arg("--lang")
            .arg(crate::i18n::language());
        if let Some(release) = &self.updater.release {
            command.arg("--version").arg(&release.version).arg("--sha512").arg(&release.sha512).arg("--size").arg(release.size.to_string());
        }
        // DETACHED_PROCESS: it outlives this process and has no console of ours
        command.creation_flags(0x0000_0008).spawn().map(|_| ()).map_err(|error| error.to_string())
    }

    /// Header button / "Şimdi Güncelle": what the next step is.
    pub(crate) fn updater_click(&mut self, cx: &mut Context<Self>) {
        match self.updater.status {
            Status::Downloaded => self.updater_install(cx),
            Status::Available => self.updater_download(cx),
            Status::Error(_) => {
                self.updater.status = Status::Idle;
                self.updater_check(cx);
            }
            _ => {}
        }
    }

    /// "Atla": the start-up screen lets the app open.
    pub(crate) fn updater_skip(&mut self, cx: &mut Context<Self>) {
        self.updater.gate = false;
        cx.notify();
    }

    /// The gateway announced a client version: look again.
    pub(crate) fn updater_client_version_event(&mut self, kind: &str, cx: &mut Context<Self>) -> bool {
        if kind != "client_version_updated" {
            return false;
        }
        if !self.updater.gate && matches!(self.updater.status, Status::NotAvailable | Status::Idle | Status::Error(_)) {
            self.updater_check(cx);
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(windows)]
    #[test]
    fn windows_helper_is_verified_before_reuse_and_locked_until_launch() {
        let root = std::env::temp_dir().join(format!("jubbio-helper-test-{:016x}", rand::random::<u64>()));
        std::fs::create_dir(&root).unwrap();
        let installed = root.join("Jubbio-Updater.exe");
        let app = root.join("Jubbio.exe");
        let expected = vec![7u8; 16385];
        std::fs::write(&installed, &expected).unwrap();
        let (path, guard) = windows_updater(&app, &expected, || panic!("unexpected cache write")).unwrap();
        assert_eq!(path, installed);
        assert!(std::fs::OpenOptions::new().write(true).open(&installed).is_err());
        drop(guard);

        let mut old = expected.clone();
        *old.last_mut().unwrap() ^= 1;
        std::fs::write(&installed, &old).unwrap();
        assert!(open_helper(&installed, &expected).is_err());
        let (cached, guard) = windows_updater(&app, &expected, || Some(root.clone())).unwrap();
        assert_ne!(cached, installed);
        assert_eq!(std::fs::read(&cached).unwrap(), expected);
        assert_eq!(std::fs::read(&installed).unwrap(), old);
        drop(guard);
        std::fs::write(&cached, b"partial").unwrap();
        let (repaired, guard) = windows_updater(&app, &expected, || Some(root.clone())).unwrap();
        assert_eq!(repaired, cached);
        assert_eq!(std::fs::read(&repaired).unwrap(), expected);
        drop(guard);
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn a_download_is_checked_against_the_feeds_sum_and_size() {
        use base64::Engine as _;
        use std::io::Write;
        use std::net::TcpListener;
        let body = b"installer bytes".to_vec();
        let sum = base64::engine::general_purpose::STANDARD.encode(Sha512::digest(&body));
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = listener.local_addr().unwrap();
        let served = body.clone();
        std::thread::spawn(move || {
            for stream in listener.incoming().take(3) {
                let mut stream = stream.unwrap();
                let mut request = [0u8; 1024];
                let _ = std::io::Read::read(&mut stream, &mut request);
                let _ = write!(stream, "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", served.len());
                let _ = stream.write_all(&served);
            }
        });
        let url = format!("http://{address}/Jubbio-Setup.exe");
        let target = std::env::temp_dir().join(format!("jubbio-updater-test-{}.exe", std::process::id()));
        let progress = Progress::default();
        assert!(download(&url, &target, &sum, body.len() as u64, &progress).is_ok());
        assert_eq!(progress.transferred.load(Ordering::Relaxed), body.len() as u64);
        assert_eq!(std::fs::read(&target).unwrap(), body);
        // a wrong sum removes the file and fails
        assert!(download(&url, &target, "wrong", 0, &progress).unwrap_err().contains("sha512"));
        assert!(!target.exists());
        // a wrong size fails too
        assert!(download(&url, &target, &sum, 3, &progress).unwrap_err().contains("size"));
        let _ = std::fs::remove_file(&target);
    }
}
