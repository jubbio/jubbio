//! The update itself, independent of any window: wait for the app to close, check the new file, put it in place (keeping the
//! old one until the new one is down), start it. A failure puts the old file back and starts that instead.
use base64::Engine as _;
use sha2::{Digest, Sha512};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::time::Duration;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Phase {
    /// The app is still closing.
    Waiting,
    Verifying,
    Replacing,
    Starting,
    Done,
    /// The update failed and the previous version is being started again.
    Failed(String),
}

pub trait Reporter {
    fn phase(&self, phase: Phase);
    /// `None` while the length of the step is unknown.
    fn progress(&self, fraction: Option<f32>);
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Job {
    /// The running app to wait for.
    pub pid: Option<u32>,
    /// The executable to replace (and start again).
    pub target: PathBuf,
    /// The downloaded replacement.
    pub source: PathBuf,
    /// Base64 SHA-512 of `source` (the feed's `sha512`).
    pub sha512: Option<String>,
    pub size: Option<u64>,
}

const CHUNK: usize = 256 * 1024;

fn with_suffix(path: &Path, suffix: &str) -> PathBuf {
    let mut name = path.file_name().map(|name| name.to_os_string()).unwrap_or_default();
    name.push(suffix);
    path.with_file_name(name)
}

/// The SHA-512 of a file as the feed writes it, reporting how far the reading is.
pub fn digest(path: &Path, mut on_progress: impl FnMut(f32)) -> std::io::Result<String> {
    let mut file = std::fs::File::open(path)?;
    let total = file.metadata()?.len().max(1);
    let mut hasher = Sha512::new();
    let mut buffer = vec![0u8; CHUNK];
    let mut read = 0u64;
    loop {
        let count = file.read(&mut buffer)?;
        if count == 0 {
            break;
        }
        hasher.update(&buffer[..count]);
        read += count as u64;
        on_progress(read as f32 / total as f32);
    }
    Ok(base64::engine::general_purpose::STANDARD.encode(hasher.finalize()))
}

#[cfg(windows)]
fn wait_for_exit(pid: u32, limit: Duration) {
    use windows_sys::Win32::Foundation::CloseHandle;
    use windows_sys::Win32::System::Threading::{OpenProcess, WaitForSingleObject};
    const SYNCHRONIZE: u32 = 0x0010_0000;
    unsafe {
        let handle = OpenProcess(SYNCHRONIZE, 0, pid);
        // no handle: the process is already gone (or is not ours to wait for)
        if handle.is_null() {
            return;
        }
        WaitForSingleObject(handle, limit.as_millis().min(u128::from(u32::MAX - 1)) as u32);
        CloseHandle(handle);
    }
}

#[cfg(not(windows))]
fn wait_for_exit(_pid: u32, limit: Duration) {
    // no portable wait: give the process a moment
    std::thread::sleep(limit.min(Duration::from_secs(2)));
}

/// A rename that survives the few moments an exit, an antivirus scan or an indexer still holds the file.
fn rename_with_retry(from: &Path, to: &Path) -> std::io::Result<()> {
    let mut last = None;
    for _ in 0..60 {
        match std::fs::rename(from, to) {
            Ok(()) => return Ok(()),
            Err(error) => {
                last = Some(error);
                std::thread::sleep(Duration::from_millis(250));
            }
        }
    }
    Err(last.unwrap_or_else(|| std::io::Error::other("rename failed")))
}

fn copy_with_progress(from: &Path, to: &Path, mut on_progress: impl FnMut(f32)) -> std::io::Result<()> {
    let mut input = std::fs::File::open(from)?;
    let total = input.metadata()?.len().max(1);
    let mut output = std::fs::OpenOptions::new().write(true).create_new(true).open(to)?;
    let mut buffer = vec![0u8; CHUNK];
    let mut written = 0u64;
    loop {
        let count = input.read(&mut buffer)?;
        if count == 0 {
            break;
        }
        output.write_all(&buffer[..count])?;
        written += count as u64;
        on_progress(written as f32 / total as f32);
    }
    output.sync_all()
}

/// Starts the program detached, so closing the updater never closes it.
pub fn start(target: &Path) -> std::io::Result<()> {
    let mut command = std::process::Command::new(target);
    if let Some(dir) = target.parent() {
        command.current_dir(dir);
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        // DETACHED_PROCESS | CREATE_NEW_PROCESS_GROUP
        command.creation_flags(0x0000_0008 | 0x0000_0200);
    }
    command.spawn().map(|_| ())
}

/// The steps; the error is what the window shows. After an error the previous version has been put back.
pub fn run(job: &Job, report: &dyn Reporter) -> Result<(), String> {
    report.phase(Phase::Waiting);
    report.progress(None);
    if let Some(pid) = job.pid {
        wait_for_exit(pid, Duration::from_secs(60));
    }

    let outcome = replace(job, report);
    match outcome {
        Ok(()) => {
            report.phase(Phase::Starting);
            report.progress(Some(0.97));
            if let Err(error) = start(&job.target) {
                if let Err(rollback_error) = rollback(job) {
                    let message = rollback_failure(job, error.to_string(), &rollback_error);
                    report.phase(Phase::Failed(message.clone()));
                    return Err(message);
                }
                return fail(job, report, format!("{error}"));
            }
            let _ = std::fs::remove_file(with_suffix(&job.target, ".old"));
            let _ = std::fs::remove_file(&job.source);
            report.progress(Some(1.0));
            report.phase(Phase::Done);
            Ok(())
        }
        Err(message) => fail(job, report, message),
    }
}

fn fail(job: &Job, report: &dyn Reporter, message: String) -> Result<(), String> {
    report.phase(Phase::Failed(message.clone()));
    // the user keeps an app: the version that was there starts again
    let _ = start(&job.target);
    Err(message)
}

fn rollback(job: &Job) -> std::io::Result<()> {
    let backup = with_suffix(&job.target, ".old");
    if backup.exists() {
        // rename replaces an existing target; only if that fails is the blocked new file removed first
        if rename_with_retry(&backup, &job.target).is_err() {
            let _ = std::fs::remove_file(&job.target);
            rename_with_retry(&backup, &job.target)?;
        }
    }
    Ok(())
}

fn rollback_failure(job: &Job, message: String, error: &std::io::Error) -> String {
    format!(
        "{message} — the previous version could not be put back ({error}). It is still on disk as {}; rename it to {} to get it back.",
        with_suffix(&job.target, ".old").display(),
        job.target.display()
    )
}

fn replace(job: &Job, report: &dyn Reporter) -> Result<(), String> {
    report.phase(Phase::Verifying);
    let meta = std::fs::metadata(&job.source).map_err(|error| format!("{}: {error}", job.source.display()))?;
    if let Some(size) = job.size.filter(|size| *size > 0) {
        if meta.len() != size {
            return Err(format!("size {} ≠ {size}", meta.len()));
        }
    }
    // Nothing is put in place that the feed did not describe: the checksum is required.
    let expected = job.sha512.as_deref().filter(|sum| !sum.is_empty()).ok_or_else(|| "sha512 is required".to_owned())?;

    report.phase(Phase::Replacing);
    report.progress(Some(0.4));
    let staging = with_suffix(&job.target, ".new");
    let backup = with_suffix(&job.target, ".old");
    let _ = std::fs::remove_file(&backup);
    // A staging file left by an earlier run (or planted) is removed, never written through.
    let _ = std::fs::remove_file(&staging);
    copy_with_progress(&job.source, &staging, |fraction| report.progress(Some(0.4 + fraction * 0.25))).map_err(|error| {
        let _ = std::fs::remove_file(&staging);
        error.to_string()
    })?;
    // The copy is what gets installed, so the copy is what is checked: the downloaded file could be
    // exchanged for another one between a check of the original and the copy.
    let actual = digest(&staging, |fraction| report.progress(Some(0.65 + fraction * 0.2))).map_err(|error| {
        let _ = std::fs::remove_file(&staging);
        error.to_string()
    })?;
    if actual != expected {
        let _ = std::fs::remove_file(&staging);
        return Err("sha512".into());
    }
    if job.target.exists() {
        if let Err(error) = rename_with_retry(&job.target, &backup) {
            let _ = std::fs::remove_file(&staging);
            return Err(error.to_string());
        }
    }
    if let Err(error) = rename_with_retry(&staging, &job.target) {
        let rolled_back = rollback(job);
        let _ = std::fs::remove_file(&staging);
        return Err(match rolled_back {
            Ok(()) => error.to_string(),
            Err(rollback_error) => rollback_failure(job, error.to_string(), &rollback_error),
        });
    }
    report.progress(Some(0.92));
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex;

    struct Log(Mutex<Vec<Phase>>);
    impl Reporter for Log {
        fn phase(&self, phase: Phase) {
            self.0.lock().unwrap().push(phase);
        }
        fn progress(&self, _: Option<f32>) {}
    }

    fn folder(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("jubbio-updater-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    /// A program that is safe to start: the updater test binary's own `--list`-less run would recurse, so a system tool does.
    fn harmless_exe() -> PathBuf {
        #[cfg(windows)]
        {
            PathBuf::from(std::env::var("SystemRoot").unwrap_or_else(|_| "C:\\Windows".into())).join("System32").join("whoami.exe")
        }
        #[cfg(not(windows))]
        {
            PathBuf::from("/bin/true")
        }
    }

    #[test]
    fn the_new_file_replaces_the_old_one_and_the_leftovers_are_removed() {
        let dir = folder("ok");
        let target = dir.join("app.exe");
        let source = dir.join("update.exe");
        std::fs::copy(harmless_exe(), &target).unwrap();
        let bytes = std::fs::read(harmless_exe()).unwrap();
        let mut newer = bytes.clone();
        newer.extend_from_slice(b"padding for a different digest");
        std::fs::write(&source, &newer).unwrap();
        let sum = digest(&source, |_| {}).unwrap();
        let log = Log(Mutex::new(Vec::new()));
        let job = Job { pid: None, target: target.clone(), source: source.clone(), sha512: Some(sum), size: Some(newer.len() as u64) };
        run(&job, &log).unwrap();
        assert_eq!(std::fs::read(&target).unwrap(), newer);
        assert!(!with_suffix(&target, ".old").exists());
        assert!(!source.exists());
        assert_eq!(log.0.lock().unwrap().last(), Some(&Phase::Done));
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn a_file_with_a_wrong_sum_leaves_the_app_as_it_was() {
        let dir = folder("sum");
        let target = dir.join("app.exe");
        let source = dir.join("update.exe");
        std::fs::copy(harmless_exe(), &target).unwrap();
        std::fs::write(&source, b"not the file the feed describes").unwrap();
        let before = std::fs::read(&target).unwrap();
        let log = Log(Mutex::new(Vec::new()));
        let job = Job { pid: None, target: target.clone(), source, sha512: Some("AAAA".into()), size: None };
        assert_eq!(run(&job, &log), Err("sha512".into()));
        assert_eq!(std::fs::read(&target).unwrap(), before);
        assert!(matches!(log.0.lock().unwrap().last(), Some(Phase::Failed(_))));
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn a_missing_download_is_an_error_not_a_panic() {
        let dir = folder("missing");
        let target = dir.join("app.exe");
        std::fs::copy(harmless_exe(), &target).unwrap();
        let log = Log(Mutex::new(Vec::new()));
        let job = Job { pid: None, target, source: dir.join("nope.exe"), sha512: None, size: None };
        assert!(run(&job, &log).is_err());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn the_digest_matches_the_feed_format() {
        let dir = folder("digest");
        let file = dir.join("a.bin");
        std::fs::write(&file, b"abc").unwrap();
        // SHA-512("abc"), base64
        assert_eq!(digest(&file, |_| {}).unwrap(), "3a81oZNherrMQXNJriBBMRLm+k6JqX6iCp7u5ktV05ohkpkqJ0/BqDa6PCOj/uu9RU1EI2Q86A4qmslPpUyknw==");
        let _ = std::fs::remove_dir_all(dir);
    }
}
