use crate::{
    i18n::tr,
    theme::{alpha, mix, Theme},
    ui::{action_icons, icon},
};
use gpui::{div, prelude::*, px, Div, FontWeight, Stateful};

pub(super) fn membership_button(joined: bool, busy: bool, preview_leave: bool) -> Stateful<Div> {
    let leaving = joined && preview_leave;
    let (bg, border, ink) = if leaving {
        (
            Theme::status_error_subtle(),
            alpha(Theme::status_error(), 0.2),
            mix(Theme::status_error(), Theme::text_primary(), 0.35),
        )
    } else if joined {
        (
            alpha(Theme::accent_primary(), 0.1),
            alpha(Theme::accent_primary(), 0.2),
            Theme::accent_primary_text(),
        )
    } else {
        (
            alpha(Theme::surface_inset(), 0.5),
            alpha(Theme::text_primary(), 0.12),
            Theme::text_secondary(),
        )
    };
    // Lay out every translation in the same grid cell. Even joining under a
    // stationary pointer must leave the title, hit area and menu in place.
    let labels = [
        (!joined, "icons/solar-user-plus-bold-duotone.svg", "conversation.join"),
        (joined && !leaving, action_icons::CHECK, "conversation.joined"),
        (leaving, "icons/solar-logout-2-bold-duotone.svg", "conversation.leave"),
    ];
    div()
        .id("thread-membership")
        .debug_selector(|| "thread-membership".to_owned())
        .flex_none()
        .grid()
        .grid_cols(1)
        .grid_rows(1)
        .items_center()
        .justify_center()
        .h(px(28.))
        .px(px(10.))
        .rounded_full()
        .border_1()
        .border_color(border)
        .bg(bg)
        .text_size(px(11.))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(ink)
        .when(busy, |el| el.opacity(0.6))
        .when(!busy, |el| el.cursor_pointer())
        .when(!busy && !joined, |el| {
            el.hover(|style| {
                style
                    .border_color(alpha(Theme::accent_primary(), 0.2))
                    .bg(alpha(Theme::accent_primary(), 0.1))
                    .text_color(Theme::accent_primary_text())
            })
        })
        .children(labels.into_iter().map(|(visible, glyph, key)| {
            div()
                .row_start(1)
                .col_start(1)
                .flex()
                .items_center()
                .justify_center()
                .gap(px(6.))
                .whitespace_nowrap()
                .when(!visible, |el| el.opacity(0.))
                .when(visible, |el| el.debug_selector(move || format!("thread-label-{key}")))
                .child(icon(glyph, 14., ink))
                .child(tr(key))
        }))
}
