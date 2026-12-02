//! Persist failures even when the app is launched without a terminal.

use std::backtrace::Backtrace;
use std::fs::OpenOptions;
use std::io::Write;
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

fn log_path() -> Option<PathBuf> {
    Some(crate::platform::prefs_dir()?.join("native-errors.log"))
}

pub fn record(message: &str) {
    let Some(path) = log_path() else { return };
    let Some(dir) = path.parent() else { return };
    if std::fs::create_dir_all(dir).is_err() {
        return;
    }
    // Keep the previous report while bounding disk usage. Logging is best effort:
    // failures here must never replace the original error with another panic.
    if std::fs::metadata(&path).is_ok_and(|m| m.len() > 1024 * 1024) {
        let _ = std::fs::rename(&path, path.with_extension("previous.log"));
    }
    if let Ok(mut file) = OpenOptions::new().create(true).append(true).open(path) {
        let timestamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs();
        let _ = writeln!(
            file,
            "\n[{timestamp}] Jubbio Native {}\n{message}",
            env!("CARGO_PKG_VERSION")
        );
    }
}

pub fn install() {
    let previous = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        record(&format!("{info}\n{}", Backtrace::force_capture()));
        previous(info);
    }));
}
