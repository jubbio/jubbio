//! The Windows ADM can lose its playback thread without losing the room,
//! subscription or microphone. Never call the ADM from its own log callback.
use std::{sync::LazyLock, time::Duration};
use tokio::{sync::watch, time::Instant};

// A new room subscribes at the current version. No stale failure from a
// previous call is delivered. No timer runs during normal playback.
static FAILURES: LazyLock<watch::Sender<()>> = LazyLock::new(|| watch::channel(()).0);

#[cfg(any(windows, test))]
fn is_output_failure(message: &str) -> bool {
    message.contains("Playout error:")
        || message.contains("rendering thread has ended pre-maturely")
        || message.contains("rendering did not start up properly")
        || message.contains("failed to create the playout thread")
        || message.contains("failed to initialize COM in render thread")
}

#[cfg(windows)]
pub(super) fn on_rtc_message(message: &str) {
    if is_output_failure(message) {
        // Signal even if the bounded diagnostic log is full.
        let _ = FAILURES.send(());
    }
}

pub(super) struct Recovery {
    failures: watch::Receiver<()>,
    due: Option<Instant>,
    retry: u8,
    missing: bool,
}

impl Recovery {
    pub(super) fn new() -> Self {
        Self { failures: FAILURES.subscribe(), due: None, retry: 0, missing: false }
    }

    // A failed device selection can leave the ADM stopped without a render
    // thread to report an error. Sample on the existing two-second stats tick.
    // Give a new subscription time to start, and never infer a fault from silence.
    pub(super) fn observe_playout(&mut self, missing: bool) {
        if self.due.is_none() && self.missing && missing {
            self.due = Some(Instant::now());
        }
        self.missing = missing;
    }

    // Keep the deadline on the session, not the select! future. An unrelated
    // command, a stats tick or a burst of identical errors cannot reset it.
    pub(super) async fn ready(&mut self) {
        let due = match self.due {
            Some(due) => due,
            None => {
                self.failures.changed().await.expect("process lifetime sender");
                // Let the failing callback return and the WASAPI thread exit.
                *self.due.insert(Instant::now() + Duration::from_millis(150))
            }
        };
        tokio::time::sleep_until(due).await;
        // A failure during the upcoming restart must still trigger recovery.
        self.failures.mark_unchanged();
    }

    pub(super) fn complete(&mut self, success: bool) {
        self.missing = false;
        if success {
            self.due = None;
            self.retry = 0;
        } else {
            // A replacement device may take seconds to become available.
            let delay = Duration::from_millis(500 << self.retry);
            self.retry = (self.retry + 1).min(5);
            self.due = Some(Instant::now() + delay);
        }
    }
}

#[cfg(windows)]
pub(super) fn reopen(audio: &livekit::prelude::PlatformAudio, saved: &str) -> Result<(), String> {
    use livekit::prelude::PlayoutDeviceId;
    // Re-resolve the current endpoint on every attempt. Match the normal
    // device policy if a saved headset has been unplugged.
    let id = if saved == crate::voice::prefs::DEFAULT
        || !audio.playout_devices().any(|device| device.id.as_str() == saved)
    {
        crate::voice::devices::system_default(false)?
    } else {
        saved.to_owned()
    };
    audio.restart_playout(&PlayoutDeviceId::from_unchecked_guid(&id))
        .map_err(|error| error.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_playback_failure_requests_restart() {
        assert!(is_output_failure("(audio_device_core_win.cc:2945): Playout error: rendering thread has ended pre-maturely"));
        assert!(!is_output_failure("Recording error: capturing thread has ended pre-maturely"));
        assert!(!is_output_failure("Jubbio: voice output will not duck other streams"));
    }

    #[tokio::test]
    async fn missing_playout_needs_two_consecutive_checks_and_respects_backoff() {
        let mut recovery = Recovery::new();
        for missing in [false, true, false, true] {
            recovery.observe_playout(missing);
            assert!(recovery.due.is_none());
        }
        recovery.observe_playout(true);
        recovery.ready().await;
        recovery.complete(false);
        let retry = recovery.due.unwrap();
        recovery.observe_playout(true);
        recovery.observe_playout(true);
        assert_eq!(recovery.due, Some(retry));
        recovery.complete(true);
        recovery.observe_playout(true);
        assert!(recovery.due.is_none());
    }

    #[tokio::test]
    async fn burst_is_coalesced_and_a_retry_survives_other_events() {
        let (tx, failures) = watch::channel(());
        let mut recovery = Recovery { failures, ..Recovery::new() };
        tx.send(()).unwrap();
        let _ = tokio::time::timeout(Duration::from_millis(5), recovery.ready()).await;
        assert!(recovery.due.is_some());
        tx.send(()).unwrap();
        recovery.due = Some(Instant::now());
        recovery.ready().await;
        assert!(!recovery.failures.has_changed().unwrap());
        for _ in 0..12 {
            let before = Instant::now();
            recovery.complete(false);
            let delay = recovery.due.unwrap() - before;
            assert!(delay >= Duration::from_millis(500) && delay < Duration::from_secs(17));
        }
        tx.send(()).unwrap();
        recovery.complete(true);
        assert!(recovery.failures.has_changed().unwrap());
        assert!(recovery.due.is_none());
        assert_eq!(recovery.retry, 0);
        assert!(!tx.subscribe().has_changed().unwrap());
    }
}
