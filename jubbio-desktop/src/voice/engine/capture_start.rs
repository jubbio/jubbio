//! Reinitialize a failed ADM capture before retrying. A failed native start may
//! retain a thread handle; starting it again without StopRecording can return a
//! false success. Never retry when teardown fails.
pub(super) fn start_with_recovery<E: std::fmt::Display>(
    mut start: impl FnMut() -> Result<(), E>,
    mut stop: impl FnMut() -> Result<(), E>,
) -> Result<(), String> {
    match start() {
        Ok(()) => Ok(()),
        Err(first) => {
            stop().map_err(|error| format!("capture start: {first}; capture reset: {error}"))?;
            start().map_err(|error| format!("capture start: {first}; capture restart: {error}"))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::{Cell, RefCell};

    #[test]
    fn successful_start_does_not_reset_capture() {
        assert!(start_with_recovery(|| Ok::<_, &str>(()), || panic!("unexpected reset")).is_ok());
    }

    #[test]
    fn failed_start_is_reset_before_retrying_across_repeated_sessions() {
        for _ in 0..8 {
            let calls = RefCell::new(Vec::new());
            let stale = Cell::new(false);
            let attempt = Cell::new(0);
            let result = start_with_recovery(|| {
                calls.borrow_mut().push("start");
                assert!(!stale.get(), "a stale native thread would report false success");
                attempt.set(attempt.get() + 1);
                if attempt.get() == 1 { stale.set(true); Err("startup timeout") } else { Ok(()) }
            }, || {
                calls.borrow_mut().push("stop");
                stale.set(false);
                Ok::<_, &str>(())
            });
            assert_eq!(result, Ok(()));
            assert_eq!(*calls.borrow(), ["start", "stop", "start"]);
        }
    }

    #[test]
    fn failed_teardown_never_reuses_capture() {
        let attempts = Cell::new(0);
        let result = start_with_recovery(|| { attempts.set(attempts.get() + 1); Err("start failed") }, || Err("stop failed"));
        assert_eq!(attempts.get(), 1);
        assert!(result.unwrap_err().contains("capture reset: stop failed"));
    }

    #[test]
    fn persistent_failure_is_bounded_and_keeps_both_errors() {
        let attempts = Cell::new(0);
        let result = start_with_recovery(|| { attempts.set(attempts.get() + 1); Err("device unavailable") }, || Ok(()));
        assert_eq!(attempts.get(), 2);
        assert_eq!(result, Err("capture start: device unavailable; capture restart: device unavailable".into()));
    }
}
