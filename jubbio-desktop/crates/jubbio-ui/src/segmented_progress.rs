//! A progress bar made of small square segments (the update screen).
//!
//! ```ignore
//! SegmentedProgress::new(Some(0.456)) // fills that share of the segments
//! SegmentedProgress::new(None)        // a light sweeps across while the size is unknown
//! ```
use crate::theme::{alpha, tw};
use gpui::{canvas, fill, point, prelude::*, px, size, App, Bounds, Pixels, Rgba, Window};
use std::time::Instant;

const SEGMENT_W: f32 = 6.0;
const SEGMENT_H: f32 = 7.0;
const SEGMENT_GAP: f32 = 2.0;
/// One sweep of the waiting light across the bar.
const SWEEP_SECONDS: f32 = 1.6;
/// The lit width of the sweep, in segments either side of its centre.
const SWEEP_REACH: f32 = 4.0;
/// Opacity of an unlit segment.
const DIM: f32 = 0.13;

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
            segments: 32,
            color: tw::blue_400(),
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

/// Brightness (0..1) of segment `i` while the sweep is at `phase` (0..1).
fn sweep_glow(i: usize, segments: usize, phase: f32) -> f32 {
    // the light enters before the first segment and leaves past the last one
    let centre = -SWEEP_REACH + phase * (segments as f32 + SWEEP_REACH * 2.0);
    let glow = (1.0 - (i as f32 - centre).abs() / SWEEP_REACH).max(0.0);
    glow * glow
}

impl RenderOnce for SegmentedProgress {
    fn render(self, _: &mut Window, _: &mut App) -> impl IntoElement {
        let Self { progress, segments, color } = self;
        let width = segments as f32 * (SEGMENT_W + SEGMENT_GAP) - SEGMENT_GAP;
        canvas(
            |_, _, _| (),
            move |bounds: Bounds<Pixels>, _, window, _| {
                let phase = SWEEP_BASE.with(|base| base.elapsed().as_secs_f32() / SWEEP_SECONDS).fract();
                let filled = progress.map(|fraction| (fraction.clamp(0.0, 1.0) * segments as f32).floor() as usize);
                for i in 0..segments {
                    let opacity = match filled {
                        Some(filled) => if i < filled { 1.0 } else { DIM },
                        None => DIM + (1.0 - DIM) * sweep_glow(i, segments, phase),
                    };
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
        assert_eq!(sweep_glow(0, 32, 0.0), 0.0);
        let middle = 0.5;
        let lit = (0..32).max_by(|a, b| sweep_glow(*a, 32, middle).total_cmp(&sweep_glow(*b, 32, middle)));
        assert_eq!(lit, Some(16));
        assert_eq!(sweep_glow(31, 32, 1.0), 0.0);
    }
}
