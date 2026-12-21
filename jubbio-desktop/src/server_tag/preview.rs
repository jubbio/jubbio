//! Motion and decoration for the server tag editor.
use super::api::Style;
use crate::theme::alpha;
use gpui::{point, px, rgb, size, Bounds, ContentMask, Pixels, Rgba, Window};
use std::time::{Duration, Instant};

const COLOR: Duration = Duration::from_millis(300);
const ICON: Duration = Duration::from_millis(200);
pub(super) const RADIUS: usize = 16;

pub(super) struct Motion {
    enabled: bool,
    from: Rgba,
    target: Rgba,
    color_start: Option<Instant>,
    icon: &'static str,
    icon_start: Option<Instant>,
}

#[derive(Clone, Copy)]
pub(super) struct Frame {
    pub tint: Rgba,
    pub reveal: f32,
    pub moving: bool,
}

fn progress(start: Option<Instant>, duration: Duration, now: Instant) -> f32 {
    let Some(start) = start else { return 1. };
    let t = now.saturating_duration_since(start).as_secs_f32() / duration.as_secs_f32();
    if t >= 1. {
        1.
    } else {
        crate::voice::motion::cubic_bezier(0.4, 0., 0.2, 1., t)
    }
}

impl Motion {
    pub(super) fn new(style: &Style, enabled: bool) -> Self {
        let target = rgb(style.tint());
        Self {
            enabled,
            from: target,
            target,
            color_start: None,
            icon: style.icon(),
            icon_start: None,
        }
    }

    pub(super) fn sample(&mut self, style: &Style, now: Instant) -> Frame {
        let target = rgb(style.tint());
        let mut color = progress(self.color_start, COLOR, now);
        if self.target != target {
            // A new swatch or a drag starts where the last transition currently is.
            self.from = self.from.blend(alpha(self.target, color));
            self.target = target;
            self.color_start = self.enabled.then_some(now);
            color = if self.enabled { 0. } else { 1. };
        }
        if self.icon != style.icon() {
            self.icon = style.icon();
            self.icon_start = self.enabled.then_some(now);
        }
        let reveal = progress(self.icon_start, ICON, now);
        Frame {
            tint: self.from.blend(alpha(self.target, color)),
            reveal,
            moving: color < 1. || reveal < 1.,
        }
    }
}

// GPUI clips children to rectangular content masks. For the rings, only the
// last 15 pixels need narrower masks. The rest fits in a single rectangle.
fn ring_masks(bounds: Bounds<Pixels>) -> impl Iterator<Item = Bounds<Pixels>> {
    let radius = RADIUS - 1;
    (0..=radius).map(move |i| {
        let dx = (radius as f32 - i as f32 - 0.5).max(0.);
        let inset = px(radius as f32 - ((radius * radius) as f32 - dx * dx).sqrt());
        let right = bounds.right() - px(i as f32);
        let left = if i == radius { bounds.left() } else { right - px(1.) };
        Bounds::new(
            point(left, bounds.top() + inset),
            size(right - left, bounds.size.height - inset * 2.),
        )
    })
}

pub(super) fn paint(bounds: Bounds<Pixels>, frame: Frame, scale: f32, window: &mut Window) {
    if frame.moving {
        window.request_animation_frame();
    }
    let tint = frame.tint;
    let gradient = gpui::linear_gradient(
        90.,
        gpui::linear_color_stop(alpha(tint, 0.), 0.22),
        gpui::linear_color_stop(alpha(tint, 0.18), 0.90),
    );
    window.paint_quad(gpui::fill(bounds, gradient).corner_radii(px((RADIUS - 1) as f32)));
    let width = bounds.size.width * 0.60;
    let mut dx = px(6.);
    while dx < width {
        let opacity = (1. - f32::from(dx) / f32::from(width)) * 0.22;
        let mut y = bounds.top() + px(7.);
        while y + px(2.) <= bounds.bottom() - px(5.) {
            let dot = Bounds::new(point(bounds.right() - dx, y), size(px(2.), px(2.)));
            window.paint_quad(gpui::fill(dot, alpha(tint, opacity)).corner_radii(px(1.)));
            y += px(14.);
        }
        dx += px(14.);
    }

    let center = point(bounds.right() - bounds.size.width * 0.14, bounds.center().y);
    for clip in ring_masks(bounds) {
        window.with_content_mask(Some(ContentMask { bounds: clip }), |window| {
            for (d, opacity) in [(192., 0.15), (144., 0.20), (96., 0.30)] {
                let radius = px(d * scale * 0.5);
                if center.x + radius <= clip.left() {
                    continue;
                }
                let ring = Bounds::centered_at(center, size(radius * 2., radius * 2.));
                let fill = if d == 96. { 0.10 } else { 0. };
                window.paint_quad(
                    gpui::fill(ring, alpha(tint, fill))
                        .corner_radii(radius)
                        .border_widths(px(1.))
                        .border_color(alpha(tint, opacity)),
                );
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn interrupts_color_smoothly_and_finishes_icon_first() {
        let t = Instant::now();
        let mut style = Style {
            color: "#ff0000".into(),
            badge: "fox".into(),
            tag: "FOX".into(),
        };
        let mut motion = Motion::new(&style, true);
        let mut reduced = Motion::new(&style, false);
        assert!(!motion.sample(&style, t).moving);
        style.color = "#0000ff".into();
        style.badge = "lotus".into();
        let start = motion.sample(&style, t);
        assert_eq!((start.reveal, start.tint), (0., rgb(0xff0000)));
        let half = t + Duration::from_millis(100);
        let mid = motion.sample(&style, half);
        assert!(mid.tint.r > 0. && mid.tint.b > 0. && mid.reveal > 0. && mid.reveal < 1.);
        style.color = "#00ff00".into();
        let next = motion.sample(&style, half);
        assert_eq!((next.tint, next.reveal), (mid.tint, mid.reveal));
        let icon_done = motion.sample(&style, t + ICON);
        assert!(icon_done.moving && icon_done.reveal == 1.);
        let end = motion.sample(&style, half + COLOR);
        assert!(!end.moving && end.tint == rgb(0x00ff00));
        let instant = reduced.sample(&style, t);
        assert!(!instant.moving && instant.reveal == 1. && instant.tint == end.tint);
    }

    #[test]
    fn ring_masks_follow_both_right_corners_without_gaps() {
        for width in [320., 524., 766.] {
            let bounds = Bounds::new(point(px(23.), px(14.)), size(px(width), px(112.)));
            let mut right = bounds.right();
            for clip in ring_masks(bounds) {
                assert_eq!(clip.right(), right);
                assert!((clip.center().y - bounds.center().y).abs() < px(0.001));
                let dx = (15. - f32::from(bounds.right() - clip.center().x)).max(0.);
                let dy = 15. - f32::from(clip.top() - bounds.top());
                assert!((dx.hypot(dy) - 15.).abs() < 0.001);
                right = clip.left();
            }
            assert_eq!(right, bounds.left());
        }
    }
}
