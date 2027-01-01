//! Application translation adapter for the shared settings layout.
pub use jubbio_ui::setting_panel::{aside_spacer, section_anchor, PanelBadge, PanelIcon, PanelLabels, PanelTab};
pub type SettingPanelLayout = jubbio_ui::setting_panel::SettingPanelLayout<crate::home::HomeView>;

pub(crate) const PREVIEW_INNER_RADIUS: f32 = 14.0;

/// Standard settings card, excluding its border, left navigation and body padding.
pub(crate) fn body_width(viewport: f32) -> f32 {
    let card = (viewport - 2.0 * 16.0).min(1280.0);
    (card - 2.0 - jubbio_ui::setting_panel::NAV_WIDTH - 2.0 * 24.0).max(1.0)
}

/// The same framed preview surface for account profiles and server information.
pub(crate) fn preview_card(body: impl gpui::IntoElement, palette: &crate::profile_theme::Palette) -> gpui::AnyElement {
    use crate::theme::Theme;
    use gpui::{div, prelude::*, px};
    div()
        .w_full()
        .rounded(px(16.0))
        .p(px(3.0))
        .shadow(vec![gpui::BoxShadow {
            color: gpui::hsla(0.0, 0.0, 0.0, 0.35),
            offset: gpui::point(px(0.0), px(8.0)),
            blur_radius: px(32.0),
            spread_radius: px(0.0),
        }])
        .map(|d| {
            if palette.themed {
                d.bg(gpui::linear_gradient(
                    180.0,
                    gpui::linear_color_stop(palette.top, 0.0),
                    gpui::linear_color_stop(palette.bottom, 1.0),
                ))
            } else {
                d.bg(Theme::border_default())
            }
        })
        .child(
            div()
                .w_full()
                .rounded(px(PREVIEW_INNER_RADIUS))
                .overflow_hidden()
                .bg(palette.raised)
                .when(palette.themed, |d| {
                    d.bg(gpui::linear_gradient(
                        180.0,
                        gpui::linear_color_stop(palette.top, 0.0),
                        gpui::linear_color_stop(palette.bottom, 1.0),
                    ))
                })
                .child(body),
        )
        .into_any_element()
}

pub fn labels() -> PanelLabels {
    PanelLabels {
        revert: crate::i18n::tr("settings.revert").into(),
        saving: crate::i18n::tr("settings.saving").into(),
        save_changes: crate::i18n::tr("settings.saveChanges").into(),
    }
}

pub fn panel_tabs(tabs: Vec<crate::server_settings::Tab>) -> Vec<PanelTab> {
    tabs.into_iter()
        .map(|tab| PanelTab {
            id: tab.id,
            label: tab.label,
            icon: PanelIcon::Svg(tab.icon, 18.0),
            group: tab.group,
            sub_items: tab.sub_items,
            hide_title: tab.hide_title,
            premium: tab.premium,
            badge: Default::default(),
        })
        .collect()
}
