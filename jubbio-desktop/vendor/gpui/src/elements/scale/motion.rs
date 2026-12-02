use std::time::{Duration, Instant};

const DURATION: Duration = Duration::from_millis(120);
const PRESSED: f32 = 0.98;

pub(crate) struct Motion {
    pressed: bool,
    from: f32,
    target: f32,
    changed: Instant,
}

impl Default for Motion {
    fn default() -> Self {
        Self {
            pressed: false,
            from: 1.0,
            target: 1.0,
            changed: Instant::now(),
        }
    }
}

impl Motion {
    pub fn set_pressed(&mut self, pressed: bool, now: Instant) -> bool {
        if self.pressed == pressed {
            return false;
        }
        self.from = self.sample(now).0;
        self.pressed = pressed;
        self.target = if pressed { PRESSED } else { 1.0 };
        self.changed = now;
        true
    }

    pub fn sample(&mut self, now: Instant) -> (f32, bool) {
        if self.from == self.target {
            return (self.target, false);
        }
        let progress = (now.saturating_duration_since(self.changed).as_secs_f32() / DURATION.as_secs_f32()).min(1.0);
        if progress >= 1.0 {
            self.from = self.target;
            return (self.target, false);
        }
        let eased = 1.0 - (1.0 - progress).powi(3);
        (self.from + (self.target - self.from) * eased, progress < 1.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn idle_and_held_press_stop_requesting_frames() {
        let now = Instant::now();
        let mut motion = Motion::default();
        assert_eq!(motion.sample(now), (1.0, false));
        motion.set_pressed(true, now);
        assert_eq!(motion.sample(now + DURATION), (PRESSED, false));
        assert_eq!(motion.sample(now + DURATION * 100), (PRESSED, false));
    }
    #[test]
    fn quick_release_and_repress_continue_without_jumps() {
        let now = Instant::now();
        let mut motion = Motion::default();
        motion.set_pressed(true, now);
        let halfway = now + DURATION / 2;
        let before = motion.sample(halfway).0;
        motion.set_pressed(false, halfway);
        assert_eq!(motion.sample(halfway).0, before);
        let again = halfway + DURATION / 3;
        let before = motion.sample(again).0;
        motion.set_pressed(true, again);
        assert_eq!(motion.sample(again).0, before);
        motion.set_pressed(false, again + DURATION);
        assert_eq!(motion.sample(again + DURATION * 2), (1.0, false));
    }
}
