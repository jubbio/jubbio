//! Shared wheel response for virtual lists and ordinary scroll containers.
use crate::{px, Pixels};

pub(super) const DEFAULT_TIME_CONSTANT: f32 = 0.04;
pub(super) const SCROLL_EPSILON: Pixels = Pixels(0.02);
pub(super) const MAX_STEP_SECONDS: f32 = 0.25;

/// Exact critically damped integration, independent of frame rate. Velocity is pixels/second.
pub(super) fn spring_scroll_step(remaining: Pixels, velocity: Pixels, elapsed: f32, time_constant: f32) -> (Pixels, Pixels) {
    let omega = 1.0 / time_constant;
    let decay = (-omega * elapsed).exp();
    let coefficient = remaining * omega - velocity;
    let next = (remaining + coefficient * elapsed) * decay;
    // A target can move closer during a scrollbar drag or viewport resize. Do not overshoot it.
    if remaining == px(0.) || remaining > px(0.) && next < px(0.) || remaining < px(0.) && next > px(0.) {
        (px(0.), px(0.))
    } else {
        (next, (velocity + coefficient * (omega * elapsed)) * decay)
    }
}
