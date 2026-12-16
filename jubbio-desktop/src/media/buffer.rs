//! Bounded look-ahead and a playback clock. No rendering or networking dependency.
use std::{
    collections::VecDeque,
    time::{Duration, Instant},
};
pub(super) const STARTUP: Duration = Duration::from_millis(250);
const AHEAD: Duration = Duration::from_millis(350);
const LEASE: Duration = Duration::from_millis(300);
const MAX_FRAMES: usize = 64;
const MAX_BYTES: usize = 8 * 1024 * 1024;
const LARGE_FRAME: usize = 256 * 1024;

enum Clock {
    Stopped,
    Running(Instant),
    Starved,
}

pub(super) struct Packet<T> {
    pub value: T,
    pub delay: Duration,
    pub bytes: usize,
}
pub(super) struct Buffer<T> {
    pub current: Packet<T>,
    queue: VecDeque<Packet<T>>,
    queued_time: Duration,
    pub(super) queued_bytes: usize,
    pub primed: bool,
    pub ended: bool,
    pub closed: bool,
    visible: Option<Instant>,
    clock: Clock,
}
impl<T> Buffer<T> {
    pub fn new(current: Packet<T>) -> Self {
        Self {
            current,
            queue: VecDeque::new(),
            queued_time: Duration::ZERO,
            queued_bytes: 0,
            primed: false,
            ended: false,
            closed: false,
            visible: None,
            clock: Clock::Stopped,
        }
    }
    // All frames are fitted to the dimensions of the poster. Reserve space
    // for the next frame *before* decoding it. Always allow one successor.
    fn full(&self) -> bool {
        if self.queue.is_empty() { return false; }
        self.queue.len() >= MAX_FRAMES
            || self.queued_bytes.saturating_add(self.current.bytes) > MAX_BYTES
            || (self.current.bytes >= LARGE_FRAME && self.queue.len() >= 3
                && self.queued_time >= Duration::from_millis(100))
    }
    pub fn can_decode(&self, now: Instant) -> bool {
        !self.closed
            && !self.ended
            && self.visible.is_some_and(|at| now.saturating_duration_since(at) < LEASE)
            && !self.full()
            && self.queued_time < AHEAD
    }
    pub fn push(&mut self, packet: Packet<T>) {
        self.queued_time += packet.delay;
        self.queued_bytes += packet.bytes;
        self.queue.push_back(packet);
        if self.current.delay + self.queued_time >= STARTUP
            || self.full()
        {
            self.primed = true;
        }
    }
    pub fn finish(&mut self) {
        self.ended = true;
        self.primed = true;
    }
    pub fn pause(&mut self) {
        self.visible = None;
        self.clock = Clock::Stopped;
    }
    /// Late paints consume elapsed frames from the bounded queue, uploading
    /// only the frame due now. Hidden time and download stalls do not accrue.
    pub fn paint(&mut self, now: Instant) -> Option<Duration> {
        if self
            .visible
            .is_none_or(|at| now.saturating_duration_since(at) >= self.current.delay + LEASE)
        {
            self.clock = Clock::Stopped;
        }
        self.visible = Some(now);
        if !self.primed {
            return Some(Duration::from_millis(40));
        }
        let mut deadline = match self.clock {
            Clock::Stopped => now + self.current.delay,
            Clock::Running(deadline) => deadline,
            Clock::Starved => now,
        };
        while now >= deadline {
            let Some(next) = self.queue.pop_front() else {
                self.clock = Clock::Starved;
                return (!self.ended).then_some(Duration::from_millis(40));
            };
            self.queued_time = self.queued_time.saturating_sub(next.delay);
            self.queued_bytes = self.queued_bytes.saturating_sub(next.bytes);
            deadline += next.delay;
            self.current = next;
        }
        self.clock = Clock::Running(deadline);
        (!self.ended || !self.queue.is_empty())
            .then(|| deadline.saturating_duration_since(now).max(Duration::from_millis(1)))
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    fn packet(v: u8, ms: u64) -> Packet<u8> {
        Packet {
            value: v,
            delay: Duration::from_millis(ms),
            bytes: 10,
        }
    }
    #[test]
    fn large_frames_start_without_waiting_for_a_queue_that_cannot_fit() {
        for (bytes, frames) in [(1_152_000, 3), (5_000_000, 1), (8_000_000, 1)] {
            let make = |v| Packet { bytes, ..packet(v, 67) };
            let mut buffer = Buffer::new(make(0));
            let now = Instant::now();
            buffer.paint(now);
            while buffer.can_decode(now) { buffer.push(make(1)); }
            assert_eq!(buffer.queue.len(), frames);
            assert!(buffer.primed);
            buffer.paint(now);
            buffer.paint(now + Duration::from_millis(68));
            assert_eq!(buffer.current.value, 1);
            assert!(buffer.can_decode(now + Duration::from_millis(68)));
        }
    }

    #[test]
    fn starts_from_a_time_buffer_before_end_of_file() {
        let mut b = Buffer::new(packet(0, 50));
        for n in 1..5 {
            b.push(packet(n, 50));
        }
        assert!(b.primed);
        assert!(!b.ended);
        let now = Instant::now();
        b.paint(now);
        b.paint(now + Duration::from_millis(51));
        assert_eq!(b.current.value, 1);
    }
    #[test]
    fn offscreen_does_not_keep_decoding() {
        let mut b = Buffer::new(packet(0, 250));
        b.push(packet(1, 250));
        let now = Instant::now();
        assert!(!b.can_decode(now));
        b.paint(now);
        assert!(b.can_decode(now));
        assert!(!b.can_decode(now + Duration::from_secs(1)));
    }
    #[test]
    fn variable_delays_follow_elapsed_time_at_different_refresh_rates() {
        let delays = [20, 40, 30, 110];
        let start = Instant::now();
        for hz in [24u64, 30, 60, 75, 90, 120, 144, 165, 240] {
            let mut b = Buffer::new(packet(0, delays[0]));
            let mut next = 1;
            b.paint(start);
            for tick in 0..=60 * hz {
                let elapsed = Duration::from_nanos(tick * 1_000_000_000 / hz);
                let now = start + elapsed;
                while b.can_decode(now) {
                    b.push(packet(next as u8, delays[next]));
                    next = (next + 1) % delays.len();
                }
                b.paint(now);
                let expected = match elapsed.as_millis() % 200 {
                    0..20 => 0,
                    20..60 => 1,
                    60..90 => 2,
                    _ => 3,
                };
                assert_eq!(b.current.value, expected, "{hz} Hz at {elapsed:?}");
                assert_eq!(b.queued_bytes, b.queue.len() * 10);
            }
        }
    }

    #[test]
    fn late_paint_keeps_the_original_deadline_and_discards_expired_frames() {
        let mut b = Buffer::new(packet(0, 40));
        for i in 1..=8 { b.push(packet(i, 40)); }
        let now = Instant::now();
        b.paint(now);
        assert_eq!(b.paint(now + Duration::from_millis(57)), Some(Duration::from_millis(23)));
        assert_eq!(b.current.value, 1);
        assert_eq!(b.paint(now + Duration::from_millis(170)), Some(Duration::from_millis(30)));
        assert_eq!(b.current.value, 4);
        assert_eq!(b.queued_time, Duration::from_millis(160));
        assert_eq!(b.queued_bytes, 40);
    }

    #[test]
    fn starvation_holds_last_frame_then_resumes() {
        let mut b = Buffer::new(packet(0, 250));
        b.primed = true;
        let now = Instant::now();
        b.paint(now);
        b.paint(now + Duration::from_millis(260));
        assert_eq!(b.current.value, 0);
        b.push(packet(1, 50));
        b.push(packet(2, 50));
        let resumed = now + Duration::from_millis(400);
        assert_eq!(b.paint(resumed), Some(Duration::from_millis(50)));
        assert_eq!(b.current.value, 1);
        b.paint(resumed + Duration::from_millis(50));
        assert_eq!(b.current.value, 2);
    }
    #[test]
    fn queue_is_bounded_even_for_very_fast_frames() {
        let mut b = Buffer::new(packet(0, 1));
        let now = Instant::now();
        b.paint(now);
        while b.can_decode(now) {
            b.push(packet(1, 1));
        }
        assert!(b.primed);
        assert!(b.queue.len() <= MAX_FRAMES);
    }
    #[test]
    fn short_animation_can_start_without_250ms() {
        let mut b = Buffer::new(packet(0, 20));
        b.push(packet(1, 20));
        b.finish();
        assert!(b.primed);
        let now = Instant::now();
        b.paint(now);
        b.paint(now + Duration::from_millis(21));
        assert_eq!(b.current.value, 1);
    }
    #[test]
    fn long_frame_delays_do_not_restart_the_clock() {
        let mut b = Buffer::new(packet(0, 1000));
        b.push(packet(1, 1000));
        let now = Instant::now();
        b.paint(now);
        b.paint(now + Duration::from_millis(1001));
        assert_eq!(b.current.value, 1);
    }
    #[test]
    fn returning_after_hidden_does_not_fast_forward() {
        let mut b = Buffer::new(packet(0, 100));
        b.push(packet(1, 100));
        b.push(packet(2, 100));
        let now = Instant::now();
        b.paint(now);
        let resumed = now + Duration::from_secs(30);
        b.paint(resumed);
        assert_eq!(b.current.value, 0);
        b.paint(resumed + Duration::from_millis(101));
        assert_eq!(b.current.value, 1);
    }
    #[test]
    fn hidden_initial_buffer_does_not_decode_until_visible() {
        let mut b = Buffer::new(packet(0, 50));
        let now = Instant::now();
        assert!(!b.primed);
        assert!(!b.can_decode(now));
        b.paint(now);
        assert!(b.can_decode(now));
        b.pause();
        assert!(!b.can_decode(now));
    }
    #[test]
    fn scrolling_freezes_decode_and_resumes_without_skipping() {
        let mut b = Buffer::new(packet(0, 250));
        b.push(packet(1, 250));
        let now = Instant::now();
        b.paint(now);
        b.pause();
        assert!(!b.can_decode(now));
        let resume = now + Duration::from_secs(10);
        b.paint(resume);
        assert_eq!(b.current.value, 0);
        assert!(b.can_decode(resume));
        b.paint(resume + Duration::from_millis(251));
        assert_eq!(b.current.value, 1);
    }
}
