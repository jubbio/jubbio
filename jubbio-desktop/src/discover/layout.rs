pub(super) const GRID_GAP: f32 = 16.0;
pub(super) const MAX_CONTENT_W: f32 = 1152.0;
const MIN_CARD_WIDTH: f32 = 260.0;

pub(crate) fn content_column_width(window_width: f32, vertical: bool) -> f32 {
    (window_width - if vertical { 72.0 } else { 0.0 } - 2.0).clamp(0.0, MAX_CONTENT_W)
}

fn content_width(window_width: f32, vertical: bool) -> f32 {
    (content_column_width(window_width, vertical) - 32.0).max(0.0)
}
pub(super) fn card_width(window_width: f32, vertical: bool) -> f32 {
    let count = columns(window_width, vertical) as f32;
    ((content_width(window_width, vertical) - GRID_GAP * (count - 1.0)) / count - 2.0).max(1.0)
}
pub(super) fn columns(window_width: f32, vertical: bool) -> usize {
    let content = content_width(window_width, vertical);
    (((content.max(0.0) + GRID_GAP) / (MIN_CARD_WIDTH + GRID_GAP)).floor() as usize).clamp(1, 4)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn breaks_before_cards_become_narrower_than_260_pixels() {
        assert_eq!(columns(1122.0, false), 4);
        assert_eq!(columns(1121.0, false), 3);
        assert_eq!(columns(846.0, false), 3);
        assert_eq!(columns(845.0, false), 2);
        assert_eq!(columns(570.0, false), 2);
        assert_eq!(columns(569.0, false), 1);
    }
    #[test]
    fn rail_is_removed_from_available_width() {
        for width in [400.0, 570.0, 846.0, 1122.0, 1800.0] {
            assert_eq!(columns(width + 72.0, true), columns(width, false));
        }
    }
    #[test]
    fn extreme_widths_have_one_to_four_columns() {
        assert_eq!(columns(0.0, true), 1);
        assert_eq!(columns(10000.0, false), 4);
    }
}
