//! Easing shared by the voice animations (CSS `cubic-bezier(x1, y1, x2, y2)`).

/// The value of the CSS timing function `cubic-bezier(x1, y1, x2, y2)` at time `t` (0..1): the curve's x is solved for `t`
/// by Newton's method with a bisection fallback, then y is returned.
pub fn cubic_bezier(x1: f32, y1: f32, x2: f32, y2: f32, t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    let sample = |u: f32, a: f32, b: f32| 3.0 * (1.0 - u).powi(2) * u * a + 3.0 * (1.0 - u) * u * u * b + u.powi(3);
    let slope = |u: f32, a: f32, b: f32| 3.0 * (1.0 - u).powi(2) * a + 6.0 * (1.0 - u) * u * (b - a) + 3.0 * u * u * (1.0 - b);
    let mut u = t;
    for _ in 0..8 {
        let error = sample(u, x1, x2) - t;
        if error.abs() < 1e-5 {
            return sample(u, y1, y2);
        }
        let derivative = slope(u, x1, x2);
        if derivative.abs() < 1e-6 {
            break;
        }
        u -= error / derivative;
    }
    let (mut low, mut high) = (0.0_f32, 1.0_f32);
    u = t;
    for _ in 0..24 {
        let value = sample(u, x1, x2);
        if (value - t).abs() < 1e-5 {
            break;
        }
        if value < t { low = u } else { high = u }
        u = (low + high) / 2.0;
    }
    sample(u, y1, y2)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_curves_start_and_end_where_css_says() {
        for (a, b, c, d) in [(0.22, 1.0, 0.36, 1.0), (0.34, 1.56, 0.64, 1.0)] {
            assert!(cubic_bezier(a, b, c, d, 0.0).abs() < 1e-3);
            assert!((cubic_bezier(a, b, c, d, 1.0) - 1.0).abs() < 1e-3);
        }
        // the spring overshoots before it settles
        assert!(cubic_bezier(0.34, 1.56, 0.64, 1.0, 0.6) > 1.0);
        // the easing of the tiles is fast at the start
        assert!(cubic_bezier(0.22, 1.0, 0.36, 1.0, 0.2) > 0.5);
    }
}
