use std::time::{Duration, Instant};

const SLIDE: Duration = Duration::from_secs(7);

/// Playback uses only foreground time. A press pauses progress immediately,
/// while a short tap or horizontal swipe moves exactly one scene.
pub(super) struct Timeline {
    pub index: usize,
    pub paused: bool,
    started: Option<Instant>,
    elapsed: Duration,
    press: Option<(f32, Instant)>,
}

impl Timeline {
    pub fn new(animate: bool) -> Self {
        Self {
            index: 0,
            paused: !animate,
            started: None,
            elapsed: Duration::ZERO,
            press: None,
        }
    }

    pub fn step(&mut self, delta: i32, count: usize) {
        let next = self
            .index
            .saturating_add_signed(delta as isize)
            .min(count.saturating_sub(1));
        if next != self.index {
            self.index = next;
            self.elapsed = Duration::ZERO;
            self.started = None;
            self.press = None;
        }
    }

    /// Keeps the time played so far and stops counting.
    fn settle(&mut self, now: Instant) {
        if let Some(last) = self.started.take() {
            self.elapsed = (self.elapsed + now.saturating_duration_since(last)).min(SLIDE);
        }
    }

    pub fn pause(&mut self, now: Instant) {
        self.settle(now);
        self.paused = !self.paused;
    }

    pub fn held(&self) -> bool {
        self.press.is_some()
    }

    pub fn press(&mut self, x: f32, now: Instant) {
        self.settle(now);
        self.press = Some((x, now));
    }

    pub fn release(&mut self, x: f32, center: f32, now: Instant, rtl: bool, outside: bool) -> i32 {
        let Some((down, at)) = self.press.take() else { return 0 };
        let dir = if rtl { -1 } else { 1 };
        if (down - x).abs() >= 42.0 {
            if x < down {
                dir
            } else {
                -dir
            }
        } else if !outside && now.saturating_duration_since(at) < Duration::from_millis(300) {
            if x < center {
                -dir
            } else {
                dir
            }
        } else {
            0
        }
    }

    pub fn tick(&mut self, now: Instant, active: bool, count: usize) -> bool {
        if !active {
            self.press = None;
        }
        if !active || self.paused || self.press.is_some() || self.index + 1 >= count {
            self.settle(now);
            return false;
        }
        if let Some(last) = self.started.replace(now) {
            self.elapsed += now.saturating_duration_since(last);
            if self.elapsed >= SLIDE {
                self.step(1, count);
                self.started = Some(now);
            }
        }
        self.index + 1 < count
    }

    /// Time played as of the last tick, and the time left of the slide.
    pub fn played(&self) -> (Duration, Duration) {
        (self.elapsed, SLIDE.saturating_sub(self.elapsed))
    }

    pub const LENGTH: f32 = SLIDE.as_secs_f32();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pauses_on_blur_and_hold_and_stops_on_the_last_scene() {
        let mut t = Timeline::new(true);
        let start = Instant::now();
        let at = |s| start + Duration::from_secs(s);
        assert!(t.tick(start, true, 3));
        assert!(t.tick(at(3), true, 3));
        assert!(!t.tick(at(4), false, 3));
        assert!(t.tick(at(15), true, 3));
        assert_eq!(t.index, 0);
        assert_eq!(t.played(), (Duration::from_secs(4), Duration::from_secs(3)));
        t.press(10., at(16));
        assert!(!t.tick(at(23), true, 3));
        assert_eq!(t.release(10., 100., at(25), false, false), 0);
        t.tick(at(25), true, 3);
        assert!(t.tick(at(29), true, 3));
        assert_eq!(t.index, 1);
        assert!(!t.tick(at(36), true, 3));
        assert_eq!(t.index, 2);
        t.step(1, 3);
        assert_eq!(t.index, 2);
    }

    #[test]
    fn reduced_motion_stays_manual_and_rtl_reverses_swipes_and_taps() {
        let mut t = Timeline::new(false);
        let now = Instant::now();
        assert!(!t.tick(now, true, 2));
        for rtl in [true, false] {
            let forward = if rtl { -1 } else { 1 };
            t.press(140., now);
            assert_eq!(t.release(140., 100., now, rtl, false), forward);
            t.press(60., now);
            assert_eq!(t.release(60., 100., now, rtl, false), -forward);
            t.press(200., now);
            assert_eq!(t.release(150., 100., now, rtl, true), forward);
            t.press(200., now);
            assert_eq!(t.release(200., 100., now, rtl, true), 0);
            t.press(100., now);
            assert_eq!(t.release(142., 100., now, rtl, false), -forward);
        }
        t.pause(now);
        assert!(t.tick(now, true, 2));
        t.step(-1, 2);
        assert_eq!(t.index, 0);
    }
}
