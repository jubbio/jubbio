//! Web `motion.css` uses a compact portrait only inside `.fx-avatar-slot`.
//! Larger profile photos and voice tiles keep their full size.

// (overscan per edge, vertical offset, photo scale in a compact slot).
const FIT: [(f32, f32, f32); 10] = [
    (0.15, 0.0, 0.92),
    (0.14, 0.0, 0.92),
    (0.08, 0.0, 0.92),
    (0.09, 0.0, 0.92),
    (0.19, 0.0, 0.92),
    (0.25, -0.06, 0.84),
    (0.21, 0.0, 0.92),
    (0.12, 0.0, 0.92),
    (0.16, 0.08, 0.92),
    (0.13, 0.0, 0.92),
];

pub(super) fn portrait(effect: Option<usize>, size: f32) -> f32 {
    effect.and_then(|i| FIT.get(i)).map_or(size, |fit| size * fit.2)
}

pub(super) fn frame(effect: usize, size: f32, compact: bool) -> Option<(f32, f32, f32)> {
    let &(edge, lift, scale) = FIT.get(effect)?;
    // Each baked web canvas has six units of transparent padding per edge.
    let side = size * (1.0 + 2.0 * edge) * if compact { scale } else { 1.0 } * 1.12;
    let left = (size - side) * 0.5;
    Some((left, left + size * lift, side))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compact_frames_scale_with_the_picture_without_moving_the_slot() {
        for size in [16., 24., 32., 36., 40., 44.] {
            assert_eq!(portrait(None, size), size);
            for (effect, &(edge, lift, _)) in FIT.iter().enumerate() {
                let (x, y, side) = frame(effect, size, true).unwrap();
                let face = portrait(Some(effect), size);
                assert!((face - size * if effect == 5 { 0.84 } else { 0.92 }).abs() < 0.001);
                assert!((side / face - 1.12 * (1.0 + 2.0 * edge)).abs() < 0.001);
                assert!((2.0 * x + side - size).abs() < 0.001);
                assert!((y - x - size * lift).abs() < 0.001);
            }
        }
    }

    #[test]
    fn full_size_frames_keep_the_optical_lift_and_the_canvas_margin() {
        for size in [52., 64., 68., 76., 120., 160.] {
            let (x, y, side) = frame(5, size, false).unwrap();
            assert!((side / size - 1.68).abs() < 0.001);
            assert!(((y - x) / size + 0.06).abs() < 0.001);
            let (x, y, _) = frame(8, size, false).unwrap();
            assert!(((y - x) / size - 0.08).abs() < 0.001);
        }
        assert!(frame(FIT.len(), 40., false).is_none());
    }
}
