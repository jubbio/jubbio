/// The web background spans three name widths, moving right by two per cycle.
/// Position is measured across the whole name, including any font fallback runs.
#[derive(Clone, Copy)]
pub(super) struct RoleGradient {
    pub first: u32,
    pub second: u32,
    pub phase: f32,
}

impl RoleGradient {
    pub fn sample(self, x: f32) -> u32 {
        let t = ((x - 2.0 * self.phase + 1.0).rem_euclid(2.0) - 1.0).abs();
        let channel = |shift: u32| {
            let a = ((self.first >> shift) & 255) as f32;
            let b = ((self.second >> shift) & 255) as f32;
            ((a + (b - a) * t).round() as u32) << shift
        };
        channel(16) | channel(8) | channel(0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn role_flow_moves_right_and_loops_without_a_jump() {
        let at = |phase| RoleGradient { first: 0xe91e63, second: 0xfd9a87, phase };
        assert_eq!(at(0.0).sample(0.0), 0xe91e63);
        assert_eq!(at(0.0).sample(1.0), 0xfd9a87);
        assert_eq!(at(0.0).sample(0.5), 0xf35c75);
        assert_eq!(at(0.25).sample(0.5), 0xe91e63);
        assert_eq!(at(0.5).sample(0.0), 0xfd9a87);
        for x in [0.0, 0.25, 0.5, 0.75, 1.0] {
            assert_eq!(at(0.0).sample(x), at(1.0).sample(x));
        }
    }
}
