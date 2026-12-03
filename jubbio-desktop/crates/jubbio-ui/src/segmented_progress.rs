//! A progress bar made of small square segments (the update screen).
//!
//! ```ignore
//! SegmentedProgress::new(Some(0.456)) // fills that share of the segments
//! SegmentedProgress::new(None)        // a light sweeps across while the size is unknown
//! ```
use crate::theme::alpha;
use crate::update_card_design::{segment_opacity, PROGRESS_BLUE, SEGMENTS, SEGMENT_GAP, SEGMENT_H, SEGMENT_W, SWEEP_SECONDS};
use gpui::{canvas, fill, point, prelude::*, px, size, App, Bounds, Pixels, Rgba, Window};
use std::time::Instant;

thread_local! {
    /// Shared clock of the sweep, so it keeps moving across re-renders instead of restarting.
    static SWEEP_BASE: Instant = Instant::now();
}

#[derive(IntoElement)]
pub struct SegmentedProgress {
    progress: Option<f32>,
    segments: usize,
    color: Rgba,
}

impl SegmentedProgress {
    /// `Some(fraction)` fills that share of the segments; `None` runs the waiting sweep.
    pub fn new(progress: Option<f32>) -> Self {
        Self {
            progress,
            segments: SEGMENTS,
            color: gpui::rgb(PROGRESS_BLUE),
        }
    }

    pub fn segments(mut self, segments: usize) -> Self {
        self.segments = segments.max(1);
        self
    }

    pub fn color(mut self, color: impl Into<Rgba>) -> Self {
        self.color = color.into();
        self
    }
}

impl RenderOnce for SegmentedProgress {
    fn render(self, _: &mut Window, _: &mut App) -> impl IntoElement {
        let Self { progress, segments, color } = self;
        let width = segments as f32 * (SEGMENT_W + SEGMENT_GAP) - SEGMENT_GAP;
        canvas(
            |_, _, _| (),
            move |bounds: Bounds<Pixels>, _, window, _| {
                let phase = SWEEP_BASE.with(|base| base.elapsed().as_secs_f32() / SWEEP_SECONDS).fract();
                for i in 0..segments {
                    let opacity = segment_opacity(i, segments, progress, phase);
                    let x = bounds.left() + px(i as f32 * (SEGMENT_W + SEGMENT_GAP));
                    window.paint_quad(fill(
                        Bounds::new(point(x, bounds.top()), size(px(SEGMENT_W), px(SEGMENT_H))),
                        alpha(color, opacity),
                    ));
                }
                if progress.is_none() {
                    window.request_animation_frame();
                }
            },
        )
        .flex_none()
        .w(px(width))
        .h(px(SEGMENT_H))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sweep_lights_one_band_that_crosses_the_bar() {
        assert_eq!(segment_opacity(0, 32, None, 0.0), 0.13);
        let middle = 0.5;
        let lit = (0..32).max_by(|a, b| segment_opacity(*a, 32, None, middle).total_cmp(&segment_opacity(*b, 32, None, middle)));
        assert_eq!(lit, Some(16));
        assert_eq!(segment_opacity(31, 32, None, 1.0), 0.13);
    }
}
