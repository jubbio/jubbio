//! Shared upload controls for emoji and sticker management.
use super::*;
use crate::{i18n::tr, theme::tw};
use gpui::{Div, FontWeight, Stateful};

pub(crate) const COLS: usize = 5;
pub(crate) const ROW_HEIGHT: f32 = 72.0;

pub(crate) fn grid(height: f32) -> Div {
    div()
        .relative()
        .w_full()
        .h(px(height))
        .overflow_hidden()
        .rounded(px(14.0))
        .border_1()
        .border_color(Theme::border_default())
        .bg(alpha(Theme::surface_raised(), 0.5))
}

pub(crate) fn cell(column: usize) -> Div {
    div()
        .flex_1()
        .min_w_0()
        .h_full()
        .relative()
        .when(column + 1 < COLS, |d| {
            d.border_r_1().border_color(Theme::border_default())
        })
}

pub(crate) fn action(id: String, remove: bool) -> Stateful<Div> {
    let base = Button::frame(SharedString::from(id))
        .size(px(24.0))
        .rounded(px(6.0))
        .flex()
        .items_center()
        .justify_center();
    if remove {
        base.bg(alpha(tw::red_500(), 0.8))
            .hover(|style| style.bg(tw::red_500()))
            .child(icon(
                "icons/solar-trash-bin-trash-bold-duotone.svg",
                12.0,
                Theme::text_primary(),
            ))
    } else {
        base.bg(Theme::surface_inset())
            .hover(|style| style.bg(Theme::interactive_active()))
            .child(icon("icons/solar-pen-bold-duotone.svg", 12.0, Theme::text_secondary()))
    }
}

pub(crate) fn add_slot(id: SharedString) -> Stateful<Div> {
    Button::frame(id.clone())
        .group(id.clone())
        .absolute()
        .inset_0()
        .flex()
        .items_center()
        .justify_center()
        .hover(|style| style.bg(alpha(Theme::surface_overlay(), 0.5)))
        .child(
            div()
                .text_color(Theme::text_tertiary())
                .group_hover(id, |style| style.text_color(Theme::text_muted()))
                .child(icon("icons/lucide-plus.svg", 20.0, Theme::text_tertiary())),
        )
}

pub(crate) fn input_field(label: &'static str, input: &Entity<TextInput>, colon: bool) -> Div {
    let delimiter = || div().text_size(px(14.0)).text_color(Theme::text_muted()).child(":");
    div()
        .min_w_0()
        .flex()
        .flex_col()
        .gap(px(6.0))
        .child(
            div()
                .text_size(px(12.0))
                .font(crate::theme::inter(FontWeight::MEDIUM))
                .text_color(Theme::text_secondary())
                .child(label),
        )
        .child(
            div()
                .h(px(36.0))
                .px(px(12.0))
                .flex()
                .items_center()
                .gap(px(4.0))
                .rounded(px(10.0))
                .border_1()
                .border_color(Theme::border_default())
                .bg(alpha(Theme::surface_overlay(), 0.5))
                .when(colon, |d| d.child(delimiter()))
                .child(div().flex_1().min_w_0().child(input.clone()))
                .when(colon, |d| d.child(delimiter())),
        )
}

pub(crate) struct UploadDialog {
    pub id: &'static str,
    pub title: &'static str,
    pub action: &'static str,
    pub busy: bool,
    pub valid: bool,
    pub close: fn(&mut HomeView, &mut Context<HomeView>),
    pub save: fn(&mut HomeView, &mut Context<HomeView>),
}

impl UploadDialog {
    pub fn render(self, preview: AnyElement, fields: Div, cx: &mut Context<HomeView>) -> AnyElement {
        let Self {
            id,
            title,
            action,
            busy,
            valid,
            close,
            save,
        } = self;
        let view = cx.entity();
        let footer_button = |id: &'static str, label: SharedString, primary: bool, disabled: bool| {
            let base = div()
                .id(id)
                .flex_1()
                .h(px(36.0))
                .flex()
                .items_center()
                .justify_center()
                .gap(px(6.0))
                .rounded(px(10.0))
                .text_size(px(14.0))
                .child(label);
            let base = if primary {
                base.bg(Theme::accent_primary())
                    .text_color(tw::black())
                    .font(crate::theme::inter(FontWeight::SEMIBOLD))
                    .hover(|style| style.bg(alpha(Theme::accent_primary(), 0.9)))
            } else {
                base.bg(alpha(Theme::surface_overlay(), 0.5))
                    .text_color(Theme::text_secondary())
                    .font(crate::theme::inter(FontWeight::MEDIUM))
                    .hover(|style| style.bg(alpha(Theme::surface_inset(), 0.5)))
            };
            if disabled {
                base.opacity(0.5).cursor_not_allowed()
            } else {
                base.cursor_pointer()
            }
        };
        Dialog::new(id)
            .plain()
            .show_close(false)
            .max_width(384.0)
            .on_dismiss(move |_, cx| {
                if !busy {
                    view.update(cx, |this, cx| close(this, cx));
                }
            })
            .child(
                div()
                    .px(px(16.0))
                    .py(px(12.0))
                    .border_b_1()
                    .border_color(Theme::border_default())
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(
                        div()
                            .text_size(px(16.0))
                            .font(crate::theme::inter(FontWeight::SEMIBOLD))
                            .text_color(Theme::text_primary())
                            .child(title),
                    )
                    .child(
                        div()
                            .id("upload-close")
                            .p(px(4.0))
                            .rounded(px(10.0))
                            .child(icon("icons/lucide-x.svg", 16.0, Theme::text_tertiary()))
                            .when(!busy, |d| {
                                d.cursor_pointer()
                                    .hover(|s| s.bg(Theme::surface_overlay()))
                                    .on_click(cx.listener(move |this, _, _, cx| close(this, cx)))
                            }),
                    ),
            )
            .child(
                div()
                    .p(px(16.0))
                    .flex()
                    .flex_col()
                    .gap(px(16.0))
                    .child(
                        div().flex().justify_center().child(
                            div()
                                .p(px(16.0))
                                .rounded(px(14.0))
                                .border_1()
                                .border_color(Theme::border_default())
                                .bg(alpha(Theme::surface_overlay(), 0.5))
                                .child(preview),
                        ),
                    )
                    .child(fields),
            )
            .child(
                div()
                    .px(px(16.0))
                    .py(px(12.0))
                    .border_t_1()
                    .border_color(Theme::border_default())
                    .flex()
                    .gap(px(8.0))
                    .child(
                        footer_button("upload-cancel", tr("common.cancel").into(), false, busy).when(!busy, |d| {
                            d.on_click(cx.listener(move |this, _, _, cx| close(this, cx)))
                        }),
                    )
                    .child(
                        footer_button(
                            "upload-save",
                            if busy { tr("common.loading") } else { action }.into(),
                            true,
                            busy || !valid,
                        )
                        .when(!busy && valid, |d| {
                            d.on_click(cx.listener(move |this, _, _, cx| save(this, cx)))
                        }),
                    ),
            )
            .into_any_element()
    }
}

pub(crate) fn header(
    title: &'static str,
    hint: &'static str,
    accent: Option<&'static str>,
    count: usize,
    max: usize,
) -> AnyElement {
    let (tile_bg, tile_border, tile_icon, ink) = if let Some(glyph) = accent {
        (
            Theme::accent_subtle(),
            Theme::accent_border(),
            glyph,
            Theme::accent_primary_text(),
        )
    } else {
        (
            alpha(tw::blue_500(), 0.1),
            alpha(tw::blue_500(), 0.2),
            "icons/solar-gallery-bold-duotone.svg",
            tw::blue_400(),
        )
    };
    div()
        .px(px(4.0))
        .flex()
        .items_center()
        .justify_between()
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(10.0))
                .child(
                    div()
                        .size(px(32.0))
                        .rounded(px(10.0))
                        .border_1()
                        .border_color(tile_border)
                        .bg(tile_bg)
                        .flex()
                        .items_center()
                        .justify_center()
                        .child(icon(tile_icon, 16.0, ink)),
                )
                .child(
                    div()
                        .child(
                            div()
                                .text_size(px(14.0))
                                .line_height(px(20.0))
                                .font(crate::theme::inter(FontWeight::SEMIBOLD))
                                .text_color(Theme::text_primary())
                                .child(title),
                        )
                        .child(
                            div()
                                .text_size(px(12.0))
                                .line_height(px(16.0))
                                .text_color(Theme::text_muted())
                                .child(hint),
                        ),
                ),
        )
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(6.0))
                .text_size(px(14.0))
                .child(
                    div()
                        .font(crate::theme::inter(FontWeight::SEMIBOLD))
                        .text_color(Theme::text_primary())
                        .child(count.to_string()),
                )
                .child(div().text_color(Theme::text_muted()).child(format!("/ {max}"))),
        )
        .into_any_element()
}
