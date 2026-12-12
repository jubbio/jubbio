//! Keeps what the app writes to disk bounded: the downloaded pictures, and the temporary files a
//! killed process leaves behind. Only files with the app's own names are ever removed.
use std::{
    fs::{self, File},
    path::{Path, PathBuf},
    sync::atomic::{AtomicBool, AtomicU64, Ordering},
    time::{Duration, SystemTime},
};

/// Past this the pictures used longest ago are removed ...
const LIMIT: u64 = 512 * 1024 * 1024;
/// ... until this much is left, so a full cache is not swept after every picture.
const TARGET: u64 = 400 * 1024 * 1024;
/// A picture nobody has looked at for this long is removed whatever the size.
const UNUSED: Duration = Duration::from_secs(30 * 24 * 60 * 60);
/// A file's time of last use is rewritten at most this often.
const TOUCH: Duration = Duration::from_secs(24 * 60 * 60);
/// A long session sweeps again after writing this much.
const AGAIN: u64 = 64 * 1024 * 1024;
const DAY: Duration = Duration::from_secs(24 * 60 * 60);

static WRITTEN: AtomicU64 = AtomicU64::new(0);
static SWEEPING: AtomicBool = AtomicBool::new(false);

fn age(modified: SystemTime, now: SystemTime) -> Duration {
    now.duration_since(modified).unwrap_or_default()
}

/// Marks a cached picture as used now (the file's own modification time is the record).
pub(super) fn touch(path: &Path) {
    let now = SystemTime::now();
    let stale = fs::metadata(path)
        .and_then(|meta| meta.modified())
        .is_ok_and(|modified| age(modified, now) >= TOUCH);
    if stale {
        if let Ok(file) = File::options().write(true).open(path) {
            let _ = file.set_modified(now);
        }
    }
}

/// Counts a newly stored picture and sweeps in the background once enough has been added.
pub(super) fn stored(directory: &Path, bytes: u64) {
    if WRITTEN.fetch_add(bytes, Ordering::Relaxed) + bytes >= AGAIN {
        WRITTEN.store(0, Ordering::Relaxed);
        in_background(directory.to_path_buf());
    }
}

fn in_background(directory: PathBuf) {
    if SWEEPING.swap(true, Ordering::AcqRel) {
        return;
    }
    let spawned = std::thread::Builder::new().name("image-sweep".into()).spawn(move || {
        sweep(&directory, LIMIT, TARGET, SystemTime::now());
        SWEEPING.store(false, Ordering::Release);
    });
    if spawned.is_err() {
        SWEEPING.store(false, Ordering::Release);
    }
}

/// At start: the picture cache, and the leftovers next to it and in the temp folder.
pub(super) fn startup(pictures: Option<PathBuf>, cache: Option<PathBuf>, version: &'static str) {
    if let Some(directory) = pictures {
        in_background(directory);
    }
    let _ = std::thread::Builder::new().name("leftover-sweep".into()).spawn(move || {
        leftovers(cache.as_deref(), &std::env::temp_dir(), version, SystemTime::now());
    });
}

fn is_picture(name: &str) -> bool {
    name.len() == 32 && name.bytes().all(|byte| byte.is_ascii_hexdigit())
}

/// A download that never finished; the running process's own ones are still being written.
fn is_dead_part(name: &str) -> bool {
    name.strip_prefix("jubbio-image-")
        .and_then(|rest| rest.strip_suffix(".part"))
        .is_some_and(|rest| rest.split('-').next() != Some(std::process::id().to_string().as_str()))
}

fn sweep(directory: &Path, limit: u64, target: u64, now: SystemTime) {
    let Ok(entries) = fs::read_dir(directory) else { return };
    let mut kept = Vec::new();
    let mut total = 0u64;
    for entry in entries.flatten() {
        let name = entry.file_name();
        let Some(name) = name.to_str() else { continue };
        let Ok(meta) = entry.metadata() else { continue };
        if !meta.is_file() {
            continue;
        }
        if is_dead_part(name) {
            let _ = fs::remove_file(entry.path());
        } else if is_picture(name) {
            let used = meta.modified().unwrap_or(now);
            if age(used, now) >= UNUSED {
                let _ = fs::remove_file(entry.path());
            } else {
                total += meta.len();
                kept.push((used, meta.len(), entry.path()));
            }
        }
    }
    if total <= limit {
        return;
    }
    kept.sort_unstable_by_key(|(used, ..)| *used);
    for (_, bytes, path) in kept {
        if total <= target {
            break;
        }
        if fs::remove_file(path).is_ok() {
            total -= bytes;
        }
    }
}

/// Cropped pictures, clipboard and voice attachments older than a day, and the update helpers of
/// other versions.
fn leftovers(cache: Option<&Path>, temp: &Path, version: &str, now: SystemTime) {
    let old = |entry: &fs::DirEntry| {
        entry.metadata().and_then(|meta| meta.modified()).is_ok_and(|modified| age(modified, now) >= DAY)
    };
    let list = |directory: &Path| fs::read_dir(directory).into_iter().flatten().flatten();
    let named = |entry: &fs::DirEntry, prefix: &str| entry.file_name().to_string_lossy().starts_with(prefix);
    if let Some(cache) = cache {
        for entry in list(&cache.join("crops")) {
            if named(&entry, "crop-") && old(&entry) {
                let _ = fs::remove_file(entry.path());
            }
        }
        let current = format!("helper-{version}");
        for entry in list(&cache.join("update")) {
            if named(&entry, "helper-") && entry.file_name().to_string_lossy() != current.as_str() && old(&entry) {
                // a helper that is still running keeps its file; the next start takes it
                let _ = fs::remove_dir_all(entry.path());
            }
        }
    }
    for entry in list(temp) {
        if (named(&entry, "jubbio-clipboard-") || named(&entry, "jubbio-voice-")) && old(&entry) {
            let _ = fs::remove_dir_all(entry.path());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn folder(name: &str) -> PathBuf {
        let path = std::env::temp_dir().join(format!("jubbio-disk-test-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&path);
        fs::create_dir_all(&path).unwrap();
        path
    }

    fn file(directory: &Path, name: &str, bytes: usize, days_old: u32) -> PathBuf {
        let path = directory.join(name);
        fs::write(&path, vec![0u8; bytes]).unwrap();
        let file = File::options().write(true).open(&path).unwrap();
        file.set_modified(SystemTime::now() - DAY * days_old).unwrap();
        path
    }

    #[test]
    fn oldest_pictures_go_first_until_the_target() {
        let directory = folder("size");
        let oldest = file(&directory, &"a".repeat(32), 40, 3);
        let older = file(&directory, &"b".repeat(32), 40, 2);
        let newest = file(&directory, &"c".repeat(32), 40, 1);
        sweep(&directory, 120, 80, SystemTime::now());
        assert!(oldest.exists() && older.exists() && newest.exists(), "within the limit nothing goes");
        sweep(&directory, 100, 80, SystemTime::now());
        assert!(!oldest.exists() && older.exists() && newest.exists());
        fs::remove_dir_all(directory).unwrap();
    }

    #[test]
    fn unused_pictures_and_dead_downloads_go_but_nothing_foreign() {
        let directory = folder("age");
        let unused = file(&directory, &"d".repeat(32), 4, 31);
        let used = file(&directory, &"e".repeat(32), 4, 29);
        let dead = file(&directory, "jubbio-image-1-0.part", 4, 0);
        let running = file(&directory, &format!("jubbio-image-{}-0.part", std::process::id()), 4, 0);
        let foreign = file(&directory, "notes.txt", 4, 400);
        sweep(&directory, 1000, 500, SystemTime::now());
        assert!(!unused.exists() && !dead.exists());
        assert!(used.exists() && running.exists() && foreign.exists());
        fs::remove_dir_all(directory).unwrap();
    }

    #[test]
    fn a_picture_that_is_shown_again_counts_as_new() {
        let directory = folder("touch");
        let shown = file(&directory, &"f".repeat(32), 4, 29);
        touch(&shown);
        let modified = fs::metadata(&shown).unwrap().modified().unwrap();
        assert!(age(modified, SystemTime::now()) < TOUCH);
        fs::remove_dir_all(directory).unwrap();
    }

    #[test]
    fn leftovers_older_than_a_day_are_removed() {
        let root = folder("leftovers");
        let (cache, temp) = (root.join("cache"), root.join("temp"));
        for directory in [cache.join("crops"), cache.join("update/helper-1.0.0"), temp.join("jubbio-voice-1"), temp.join("other")] {
            fs::create_dir_all(directory).unwrap();
        }
        let old_crop = file(&cache.join("crops"), "crop-1.jpg", 4, 2);
        let new_crop = file(&cache.join("crops"), "crop-2.jpg", 4, 0);
        // the folders were just made: look at them from two days later
        leftovers(Some(&cache), &temp, "2.0.0", SystemTime::now() + DAY * 2);
        assert!(!old_crop.exists() && !new_crop.exists());
        assert!(!cache.join("update/helper-1.0.0").exists() && !temp.join("jubbio-voice-1").exists());
        assert!(temp.join("other").exists());
        fs::remove_dir_all(root).unwrap();
    }
}
