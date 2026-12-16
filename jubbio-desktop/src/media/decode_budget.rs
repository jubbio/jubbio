//! Bound transient raster work independently of the cache. Small avatar
//! jobs stay parallel. A single oversized photo can still use the full
//! decoder limit, but cannot overlap other large decoded results.
use std::sync::{Condvar, Mutex};

const BUDGET: u64 = 12 * 1024 * 1024;
const SMALL: u64 = 256 * 1024;

#[derive(Default)]
struct Budget {
    used: Mutex<u64>,
    available: Condvar,
}

pub(super) struct Reservation {
    budget: &'static Budget,
    bytes: u64,
}

impl Budget {
    fn reserve(&'static self, bytes: u64) -> Option<Reservation> {
        if bytes <= SMALL { return None; }
        let bytes = bytes.min(BUDGET);
        let used = self.used.lock().unwrap_or_else(|e| e.into_inner());
        let mut used = self.available.wait_while(used, |used| *used + bytes > BUDGET)
            .unwrap_or_else(|e| e.into_inner());
        *used += bytes;
        Some(Reservation { budget: self, bytes })
    }
}

pub(super) fn reserve(bytes: u64) -> Option<Reservation> {
    static SHARED: std::sync::LazyLock<Budget> = std::sync::LazyLock::new(Budget::default);
    SHARED.reserve(bytes)
}

impl Drop for Reservation {
    fn drop(&mut self) {
        *self.budget.used.lock().unwrap_or_else(|e| e.into_inner()) -= self.bytes;
        self.budget.available.notify_all();
    }
}

#[test]
fn large_photo_waits_for_previous_batch_but_avatars_do_not() {
    static TEST: std::sync::LazyLock<Budget> = std::sync::LazyLock::new(Budget::default);
    let large = TEST.reserve(BUDGET * 4).unwrap();
    assert!(TEST.reserve(SMALL).is_none());
    let (tx, rx) = std::sync::mpsc::channel();
    let worker = std::thread::spawn(move || tx.send(TEST.reserve(BUDGET).unwrap()).unwrap());
    assert!(rx.recv_timeout(std::time::Duration::from_millis(30)).is_err());
    drop(large);
    drop(rx.recv_timeout(std::time::Duration::from_secs(5)).unwrap());
    worker.join().unwrap();
    assert_eq!(*TEST.used.lock().unwrap(), 0);
}
