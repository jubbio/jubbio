use std::time::Duration;

// The vendored SDK waits this long for ICE on each join attempt.
const ICE_TIMEOUT: Duration = Duration::from_secs(15);

pub(super) fn budget(signal_timeout: Duration, join_retries: u32) -> Duration {
    // Do not cancel Room::connect while its configured retries are still running.
    (signal_timeout + ICE_TIMEOUT).saturating_mul(join_retries.saturating_add(1))
        + Duration::from_secs(5)
}

pub(super) fn retry_initial_auth(rejected: bool, already_retried: &mut bool) -> bool {
    if !rejected || *already_retried { return false; }
    *already_retried = true;
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn budget_includes_every_signal_and_ice_attempt() {
        assert_eq!(budget(Duration::from_secs(10), 3), Duration::from_secs(105));
        assert_eq!(budget(Duration::from_secs(10), 0), Duration::from_secs(30));
    }

    #[test]
    fn initial_auth_retry_is_bounded_and_not_used_for_transport_errors() {
        let mut tried = false;
        assert!(!retry_initial_auth(false, &mut tried));
        assert!(retry_initial_auth(true, &mut tried));
        assert!(!retry_initial_auth(true, &mut tried));
    }
}
