use std::time::{Duration, Instant};
pub(super) const DURATION: Duration = Duration::from_millis(160);

pub(super) struct Zoom {
    pub from: f32,
    pub target: f32,
    started: Instant,
}
impl Default for Zoom {
    fn default() -> Self {
        Self {
            from: 1.0,
            target: 1.0,
            started: Instant::now(),
        }
    }
}
impl Zoom {
    pub fn value(&self) -> f32 {
        self.value_at(Instant::now())
    }
    fn value_at(&self, now: Instant) -> f32 {
        let delta =
            (now.saturating_duration_since(self.started).as_secs_f32() / DURATION.as_secs_f32()).clamp(0.0, 1.0);
        self.from + (self.target - self.from) * ease(delta)
    }
    pub fn is_animating(&self) -> bool {
        self.from != self.target && self.started.elapsed() < DURATION
    }
    pub fn set(&mut self, target: f32) {
        self.set_at(target, Instant::now());
    }
    fn set_at(&mut self, target: f32, now: Instant) {
        self.from = self.value_at(now);
        self.target = if target.is_finite() {
            target.clamp(1.0, 8.0)
        } else {
            1.0
        };
        self.started = now;
    }
}
pub(super) fn ease(delta: f32) -> f32 {
    1.0 - (1.0 - delta).powi(3)
}
pub(super) fn fitted_image(w: f32, h: f32, max_w: f32, max_h: f32) -> (f32, f32) {
    let scale = (max_w.max(1.0) / w.max(1.0)).min(max_h.max(1.0) / h.max(1.0)).min(1.0);
    ((w * scale).max(1.0), (h * scale).max(1.0))
}
/// Keep at least the original fitted image area covered when panning a magnified image.
pub(super) fn clamp_pan(pan: [f32; 2], w: f32, h: f32, factor: f32) -> [f32; 2] {
    let extra = (factor - 1.0).max(0.0) * 0.5;
    [pan[0].clamp(-w * extra, w * extra), pan[1].clamp(-h * extra, h * extra)]
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn small_images_do_not_get_a_viewport_sized_hitbox() {
        assert_eq!(fitted_image(240.0, 160.0, 1024.0, 600.0), (240.0, 160.0));
    }
    #[test]
    fn large_images_fit_without_distortion() {
        assert_eq!(fitted_image(2000.0, 1000.0, 1000.0, 600.0), (1000.0, 500.0));
    }
    #[test]
    fn zoom_is_bounded_and_retargeting_does_not_jump() {
        let mut z = Zoom::default();
        let now = z.started;
        z.set_at(99.0, now);
        assert_eq!(z.target, 8.0);
        assert_eq!(z.from, 1.0);
        z.set_at(0.1, now + Duration::from_millis(80));
        assert_eq!(z.target, 1.0);
        assert_eq!(z.from, 1.0 + 7.0 * ease(0.5));
    }
}
