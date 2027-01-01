//! Dialog reserves 16 px on either side plus the two one-pixel frame edges.
#[derive(Clone, Copy, Debug)]
pub(super) struct ProfileLayout {
    pub outer: f32,
    pub column: f32,
    pub stacked: bool,
}

impl ProfileLayout {
    pub(super) fn fit(viewport: f32) -> Self {
        let stacked = viewport < 768.;
        if stacked {
            let outer = (viewport - 32.).clamp(2., 480.);
            Self {
                outer,
                column: outer - 2.,
                stacked,
            }
        } else {
            Self {
                outer: 736.,
                column: 445.,
                stacked,
            }
        }
    }

    pub(super) fn accounts_height(rows: usize, loading: bool) -> f32 {
        let rows = if rows == 0 && loading { 3 } else { rows };
        // Header, list padding and 48 px account rows with two pixels between.
        if rows == 0 {
            172.
        } else {
            60. + rows.min(5) as f32 * 50.
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn profile_fits_the_dialog_with_a_single_scroll_column_below_md() {
        for viewport in [320., 360., 390., 540., 720., 767., 768., 1024., 1920.] {
            let layout = ProfileLayout::fit(viewport);
            assert!(layout.outer + 32. <= viewport);
            assert_eq!(layout.stacked, viewport < 768.);
            let sidebar = if layout.stacked { 0. } else { 289. };
            assert_eq!(layout.column + sidebar + 2., layout.outer);
            for pad in [0., 3.] {
                let banner = layout.column - 2. * pad;
                assert!(banner >= 280.);
                assert_eq!(banner + 2. * pad, layout.column);
            }
        }
    }

    #[test]
    fn account_panel_reserves_space_for_loading_empty_and_scrollable_lists() {
        assert_eq!(ProfileLayout::accounts_height(0, true), 210.);
        assert_eq!(ProfileLayout::accounts_height(0, false), 172.);
        assert_eq!(ProfileLayout::accounts_height(1, false), 110.);
        assert_eq!(ProfileLayout::accounts_height(3, false), 210.);
        assert_eq!(ProfileLayout::accounts_height(20, false), 310.);
    }
}
