//! The keyframes of year.module.css as poses. Lengths are pixels; `u` is one `cqw`.
use crate::voice::motion::cubic_bezier;
use gpui::Pose;

pub(super) type Curve = [f32; 4];
pub(super) const EASE: Curve = [0.25, 0.1, 0.25, 1.];
const IN_OUT: Curve = [0.42, 0., 0.58, 1.];
const OUT: Curve = [0., 0., 0.58, 1.];

pub(super) fn ease(c: Curve, t: f32) -> f32 {
    cubic_bezier(c[0], c[1], c[2], c[3], t)
}

/// The eased value of repeating keyframes; every segment has its own `ease-in-out`.
fn frames(at: f32, length: f32, stops: &[(f32, f32)]) -> f32 {
    let t = (at / length).rem_euclid(1.);
    let mut from = stops[0];
    for &to in &stops[1..] {
        if t <= to.0 {
            let share = ((t - from.0) / (to.0 - from.0).max(1e-6)).clamp(0., 1.);
            return from.1 + (to.1 - from.1) * ease(IN_OUT, share);
        }
        from = to;
    }
    from.1
}

/// What is left of an entrance after its delay: 1 at the start, 0 at the end; curves may overshoot.
fn left(t: f32, delay: f32, length: f32, curve: Curve) -> f32 {
    1. - ease(curve, ((t - delay) / length).clamp(0., 1.))
}

pub(super) fn enter(t: f32, delay: f32, u: f32) -> Pose {
    let r = left(t, delay, 0.56, [0.2, 0.82, 0.22, 1.]);
    Pose::default().opacity(1. - r).translate(0., 4. * u * r).scale(1. - 0.06 * r, 1. - 0.06 * r)
}

/// `flip`: `height` is the height of the text's own box, `perspective` that of a parent as high as it.
pub(super) fn flip(t: f32, delay: f32, length: f32, curve: Curve, height: f32, perspective: f32) -> Pose {
    let r = left(t, delay, length, curve);
    Pose::default().opacity(1. - r).translate(0., -0.3 * height).perspective(perspective).translate(0., 0.3 * height).rotate_x(-90. * r).translate(0., 0.2 * height * r)
}

pub(super) const DIGIT: (f32, Curve) = (0.65, [0.19, 0.93, 0.33, 1.2]);

/// `deal` of a card that rests at `tilt`. Its picture is already tilted.
pub(super) fn deal(t: f32, length: f32, curve: Curve, tilt: f32, u: f32) -> Pose {
    let r = left(t, 0., length, curve);
    if r == 0. {
        return Pose::default();
    }
    Pose::default()
        .rotate(tilt)
        .perspective(r / (100. * u))
        .rotate_y(-50. * r)
        .rotate(-14. * r)
        .scale(1. - 0.26 * r, 1. - 0.26 * r)
        .rotate(-tilt)
}

/// The turn of the rings: 14 seconds one way, then back.
pub(super) fn drift(at: f32) -> f32 {
    frames(at, 28., &[(0., -12.), (0.5, 18.), (1., -12.)])
}

/// An upright emblem in its tilted, hovering or beating state.
pub(super) fn hover(at: f32, tilt: f32, mirrored: bool, beats: bool, u: f32) -> Pose {
    let (rise, turn, size) = if beats {
        (0., 0., frames(at, 2., &[(0., 1.), (0.12, 1.08), (0.22, 1.), (0.31, 1.08), (0.42, 1.), (1., 1.)]))
    } else {
        let k = frames(at, 4.6, &[(0., 0.), (0.5, 1.), (1., 0.)]);
        (-2. * u * k, 6. * k, 1.)
    };
    Pose::default()
        .translate(0., rise)
        .rotate(tilt)
        .scale(if mirrored { -size } else { size }, size)
        .rotate(turn)
}

/// The height of the eyes.
pub(super) fn blink(at: f32) -> f32 {
    frames(at, 4.2, &[(0., 1.), (0.4, 1.), (0.43, 0.08), (0.46, 1.), (1., 1.)])
}

pub(super) fn shine(at: f32) -> Pose {
    let k = frames(at, 2.75, &[(0., 0.), (0.5, 1.), (1., 0.)]);
    Pose::default().scale(1. - 0.4 * k, 1. - 0.4 * k).rotate(18. * k)
}

pub(super) fn sunrise(t: f32, u: f32) -> Pose {
    let r = left(t, 0., 1., [0.16, 0.82, 0.28, 1.]);
    Pose::default().opacity(1. - 0.7 * r).translate(0., 11. * u * r)
}

pub(super) fn reveal(t: f32, delay: f32, length: f32, sky: bool) -> Pose {
    Pose::default().opacity(1. - left(t, delay, length, if sky { OUT } else { EASE }))
}

pub(super) fn grow(t: f32, delay: f32) -> Pose {
    Pose::default().scale(1., (1. - left(t, delay, 0.72, [0.22, 0.77, 0.26, 1.])).max(0.))
}

/// `zoom-in-95 fade-in-0` of the dialog.
pub(super) fn open(t: f32) -> Pose {
    let r = left(t, 0., 0.2, EASE);
    Pose::default().opacity(1. - r).scale(1. - 0.05 * r, 1. - 0.05 * r)
}

fn hovered(hover: super::BannerHover, from: f32, t: f32, length: f32, curve: Curve) -> f32 {
    let to = f32::from(u8::from(hover.on));
    // A transition that turns around midway takes as long back as it had come.
    let length = length * (to - from).abs().min(1.);
    if length == 0. {
        return to;
    }
    from + (to - from) * ease(curve, (t / length).clamp(0., 1.))
}

/// How far the banner's emblem is in its hovered look, `t` seconds after the pointer came or left.
pub(super) fn stamp(hover: super::BannerHover, t: f32) -> f32 {
    hovered(hover, hover.from.0, t, 0.5, [0.34, 1.6, 0.51, 1.])
}

/// The same for the banner's rings.
pub(super) fn contours(hover: super::BannerHover, t: f32) -> f32 {
    hovered(hover, hover.from.1, t, 1.1, [0.22, 0.75, 0.1, 1.])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_banner_turns_around_from_where_it_is() {
        use std::time::Duration;
        let start = std::time::Instant::now();
        let mut hover = crate::account_suggestions::year::BannerHover::default();
        hover.turn(true, start);
        assert_eq!((stamp(hover, 0.), stamp(hover, 0.5), contours(hover, 1.1)), (0., 1., 1.));
        let halfway = contours(hover, 0.2);
        assert!(halfway > 0. && halfway < 1.);
        hover.turn(false, start + Duration::from_millis(200));
        assert!((contours(hover, 0.) - halfway).abs() < 0.001);
        assert_eq!((stamp(hover, 2.), contours(hover, 2.)), (0., 0.));
    }

    #[test]
    fn keyframes_match_the_stylesheet_at_their_stops() {
        let near = |a: f32, b: f32| assert!((a - b).abs() < 0.001, "{a} != {b}");
        for (at, angle) in [(0., -12.), (7., 3.), (14., 18.), (21., 3.), (28., -12.)] {
            near(drift(at), angle);
        }
        for (at, eyes) in [(0., 1.), (4.2 * 0.43, 0.08), (4.2 * 0.5, 1.)] {
            near(blink(at), eyes);
        }
        // Every entrance rests exactly where the layout put it.
        for pose in [
            enter(5., 0.18, 5.),
            deal(5., 0.8, EASE, -7., 5.),
            flip(5., 0.48, DIGIT.0, DIGIT.1, 40., 0.),
            sunrise(5., 5.),
            grow(5., 0.5),
            open(5.),
            shine(0.),
        ] {
            assert_eq!(pose, Pose::default());
        }
        assert_eq!(enter(0., 0.08, 5.).opacity, 0.);
    }
}
