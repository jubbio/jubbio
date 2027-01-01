//! Window-coordinate placement shared by both self-profile triggers and their submenus.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Rect {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
}

pub(crate) fn dropdown(trigger: Rect, match_width: bool, content_height: f32, viewport: (f32, f32)) -> Rect {
    let (vw, vh) = viewport;
    let width = (if match_width { trigger.width } else { 320.0 }).min((vw - 16.0).max(1.0));
    let height = content_height.min(max_height(trigger, match_width, vh));
    let left = if match_width {
        trigger.x
    } else {
        trigger.x + trigger.width / 2.0 - width / 2.0
    };
    let x = left.clamp(8.0, (vw - width - 8.0).max(8.0));
    let above = trigger.y - height - 16.0;
    let y = if match_width || above >= 8.0 {
        above.max(8.0)
    } else {
        (trigger.y + trigger.height + 16.0).min(vh - height - 8.0).max(8.0)
    };
    Rect { x, y, width, height }
}

/// A sidebar menu stays above the entire floating panel, including its connected-voice HUD.
/// Long content scrolls in the available space instead of overlapping the panel.
pub(crate) fn max_height(trigger: Rect, match_width: bool, viewport_height: f32) -> f32 {
    let viewport_limit = (viewport_height - 96.0).max(1.0);
    if match_width {
        viewport_limit.min((trigger.y - 16.0 - 8.0).max(1.0))
    } else {
        viewport_limit
    }
}

/// Use the reading direction when both sides fit. Flip at the window edges.
pub(crate) fn submenu(parent: Rect, trigger_y: f32, content_height: f32, viewport: (f32, f32), rtl: bool) -> Rect {
    let (vw, vh) = viewport;
    let width = 288.0_f32.min((vw - 16.0).max(1.0));
    let height = content_height.min((vh - 16.0).max(1.0));
    let right = parent.x + parent.width + 8.0;
    let left = parent.x - width - 8.0;
    let x = (if (rtl && left >= 8.0) || right + width > vw - 8.0 {
        left
    } else {
        right
    })
    .clamp(8.0, (vw - width - 8.0).max(8.0));
    let y = trigger_y.clamp(8.0, (vh - height - 8.0).max(8.0));
    Rect { x, y, width, height }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn resizing_sidebar_keeps_both_horizontal_edges_aligned() {
        for width in [240.0, 320.0, 420.0] {
            let panel = Rect {
                x: 12.0,
                y: 700.0,
                width,
                height: 64.0,
            };
            let menu = dropdown(panel, true, 500.0, (1200.0, 800.0));
            assert_eq!(menu.x, panel.x);
            assert_eq!(menu.width, panel.width);
            assert_eq!(menu.x + menu.width, panel.x + panel.width);
        }
    }
    #[test]
    fn tall_sidebar_menu_scrolls_above_panel_without_covering_it() {
        let panel = Rect {
            x: 12.0,
            y: 400.0,
            width: 320.0,
            height: 160.0,
        };
        let menu = dropdown(panel, true, 1200.0, (1000.0, 600.0));
        assert_eq!(menu.height, 376.0);
        assert_eq!(menu.y, 8.0);
        assert_eq!(menu.y + menu.height + 16.0, panel.y);
        assert_eq!(menu.height, max_height(panel, true, 600.0));
    }
    #[test]
    fn connected_voice_hud_is_part_of_the_anchor_surface() {
        let panel = Rect {
            x: 12.0,
            y: 604.0,
            width: 320.0,
            height: 160.0,
        };
        let menu = dropdown(panel, true, 500.0, (1200.0, 800.0));
        assert_eq!(menu.y + menu.height, panel.y - 16.0);
        assert_eq!(menu.x, panel.x);
    }
    #[test]
    fn sidebar_width_and_top_gap_follow_the_actual_panel() {
        let trigger = Rect {
            x: 80.0,
            y: 700.0,
            width: 272.0,
            height: 64.0,
        };
        assert_eq!(
            dropdown(trigger, true, 500.0, (1200.0, 800.0)),
            Rect {
                x: 80.0,
                y: 184.0,
                width: 272.0,
                height: 500.0
            }
        );
    }
    #[test]
    fn narrow_window_keeps_header_menu_and_long_content_inside() {
        let trigger = Rect {
            x: 8.0,
            y: 400.0,
            width: 120.0,
            height: 36.0,
        };
        let menu = dropdown(trigger, false, 2000.0, (280.0, 480.0));
        assert_eq!(menu.width, 264.0);
        assert_eq!(menu.height, 384.0);
        assert!(menu.x >= 8.0 && menu.x + menu.width <= 272.0);
        assert!(menu.y >= 8.0 && menu.y + menu.height <= 472.0);
    }
    #[test]
    fn submenu_flips_left_and_shifts_up_at_window_edges() {
        let parent = Rect {
            x: 330.0,
            y: 100.0,
            width: 250.0,
            height: 400.0,
        };
        let sub = submenu(parent, 460.0, 260.0, (600.0, 500.0), false);
        assert_eq!(sub.x, 34.0);
        assert_eq!(sub.y, 232.0);
        assert!(sub.x + sub.width < parent.x);
    }
    #[test]
    fn arabic_submenu_prefers_left_and_flips_at_the_left_edge() {
        let mut parent = Rect {
            x: 430.,
            y: 40.,
            width: 300.,
            height: 220.,
        };
        let position = |rect, rtl| submenu(rect, 120., 260., (1200., 800.), rtl).x;
        assert_eq!(position(parent, true), 134.);
        assert_eq!(position(parent, false), 738.);
        parent.x = 12.;
        assert_eq!(position(parent, true), 320.);
    }
}
