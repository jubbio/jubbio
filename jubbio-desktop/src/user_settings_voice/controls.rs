//! The web's `VoiceSettingsControls.tsx`: the card, title, toggle row and level every voice section is made of.
use super::{trs, Theme};
use crate::theme::{alpha, inter, tabular};
use crate::ui::{Slider, Switch, SwitchSize};
use gpui::{div, prelude::*, px, relative, AnyElement, App, ClickEvent, Div, ElementId, FontWeight, Rgba, SharedString, Window};
use std::rc::Rc;

/// Rows of one card, divided by the faint line (`divide-y divide-border-subtle`).
pub(super) fn panel(rows: Vec<AnyElement>) -> Div {
    let mut panel = div()
        .w_full()
        .min_w_0()
        .flex()
        .flex_col()
        .rounded(px(16.))
        .border_1()
        .border_color(Theme::border_default())
        .bg(alpha(Theme::surface_overlay(), 0.4))
        .overflow_hidden();
    for (index, row) in rows.into_iter().enumerate() {
        panel = panel.when(index > 0, |d| d.child(line())).child(row);
    }
    panel
}

pub(super) fn line() -> Div {
    div().w_full().h(px(1.)).flex_none().bg(Theme::border_subtle())
}

pub(super) fn title(key: &'static str) -> Div {
    div()
        .text_size(px(14.))
        .line_height(px(20.))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(Theme::text_primary())
        .child(trs(key))
}

/// 12px helper text on its 18px line.
pub(super) fn note(key: &'static str) -> Div {
    div().text_size(px(12.)).line_height(px(18.)).text_color(Theme::text_tertiary()).child(trs(key))
}

/// Whether a row is the first and the last one of its card: its hover fill then follows the rounded corners.
pub(super) type Ends = (bool, bool);

/// Without an icon and with the small switch. The whole row toggles.
pub(super) fn toggle_row(
    id: &'static str,
    label: &'static str,
    description: Option<&'static str>,
    checked: bool,
    disabled: bool,
    ends: Ends,
    on_toggle: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> AnyElement {
    div()
        .id(id)
        .debug_selector(move || id.to_string())
        .w_full()
        .flex()
        .items_center()
        .gap(px(16.))
        .px(px(16.))
        .when(ends.0, |d| d.rounded_t(px(15.)))
        .when(ends.1, |d| d.rounded_b(px(15.)))
        .when(disabled, |d| d.opacity(0.5))
        .when(!disabled, |d| {
            jubbio_ui::focus::tabbable(d)
                .cursor_pointer()
                .hover(|s| s.bg(alpha(Theme::interactive_hover(), 0.5)))
                .on_click(on_toggle)
        })
        .child(
            div()
                .flex_1()
                .min_w_0()
                .py(px(14.))
                .flex()
                .flex_col()
                .gap(px(2.))
                .child(
                    div()
                        .text_size(px(13.))
                        .line_height(px(19.5))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(Theme::text_primary())
                        .child(trs(label)),
                )
                .children(description.map(note)),
        )
        .child(
            div().flex_none().child(
                Switch::new((ElementId::from(id), "switch"), checked).size(SwitchSize::Sm).disabled(disabled).pressed(false),
            ),
        )
        .into_any_element()
}

/// The size and colours of an [`accent_slider`].
#[derive(Clone, Copy)]
pub(crate) struct SliderLook {
    pub height: f32,
    pub track: f32,
    pub track_color: Rgba,
    pub thumb: f32,
    pub thumb_color: Rgba,
}

/// A slider with the accent range and a small solid thumb. The shared slider lies invisibly on top and keeps the
/// pointer handling; it is wider by the difference of the thumbs, so both thumbs travel the same way.
pub(crate) fn accent_slider(
    id: &'static str,
    value: f32,
    range: (f32, f32),
    step: f32,
    look: SliderLook,
    on_change: impl Fn(&f32, &mut Window, &mut App) + 'static,
) -> Div {
    const SHARED_THUMB: f32 = 16.;
    let bleed = px((look.thumb - SHARED_THUMB) / 2.);
    let fraction = ((value - range.0) / (range.1 - range.0).max(f32::EPSILON)).clamp(0., 1.);
    div()
        .relative()
        .w_full()
        .h(px(look.height))
        .flex()
        .items_center()
        .child(
            div()
                .w_full()
                .h(px(look.track))
                .rounded_full()
                .overflow_hidden()
                .bg(look.track_color)
                .child(div().h_full().w(relative(fraction)).rounded_full().bg(Theme::accent_primary())),
        )
        .child(
            div().absolute().top_0().left_0().right(px(look.thumb)).h_full().child(
                div().relative().h_full().w(relative(fraction)).child(
                    div()
                        .absolute()
                        .top(px((look.height - look.thumb) / 2.))
                        .right(px(-look.thumb))
                        .size(px(look.thumb))
                        .rounded_full()
                        .bg(look.thumb_color)
                        .shadow_md(),
                ),
            ),
        )
        .child(
            div()
                .absolute()
                .top(px((look.height - SHARED_THUMB) / 2.))
                .left(bleed)
                .right(bleed)
                .opacity(0.)
                .child(Slider::new(id, value).range(range.0, range.1).step(step).on_change(on_change)),
        )
}

/// A labelled value with its slider, and optionally a hint, the names of both ends and preset buttons.
pub(super) struct Level {
    pub id: &'static str,
    pub label: &'static str,
    pub hint: Option<&'static str>,
    pub value: f32,
    pub unit: &'static str,
    pub range: (f32, f32),
    pub step: f32,
    pub presets: &'static [f32],
    /// How close to a preset the slider jumps onto it.
    pub snap: f32,
    pub limits: Option<(&'static str, &'static str)>,
}

impl Level {
    /// A percentage from 0 to `max`.
    pub(super) fn percent(id: &'static str, label: &'static str, value: f32, max: f32) -> Self {
        Self { id, label, value, range: (0., max), hint: None, unit: "%", step: 1., presets: &[], snap: 0., limits: None }
    }

    pub(super) fn view(self, on_change: impl Fn(f32, &mut Window, &mut App) + 'static) -> AnyElement {
        let Self { id, label, hint, value, unit, range, step, presets, snap, limits } = self;
        let on_change = Rc::new(on_change);
        let slide = on_change.clone();
        let look = SliderLook {
            height: 24.,
            track: 6.,
            track_color: Theme::surface_inset(),
            thumb: 14.,
            thumb_color: Theme::text_primary(),
        };
        let mut level = div()
            .w_full()
            .min_w_0()
            .flex()
            .flex_col()
            .child(
                div()
                    .w_full()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap(px(8.))
                    .child(
                        div()
                            .min_w_0()
                            .text_size(px(13.))
                            .line_height(px(19.5))
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(Theme::text_secondary())
                            .child(trs(label)),
                    )
                    .child(
                        div()
                            .flex_none()
                            .text_size(px(12.))
                            .line_height(px(16.))
                            .font(tabular(inter(FontWeight::SEMIBOLD)))
                            .text_color(Theme::text_primary())
                            .child(SharedString::from(format!("{value:.0}{unit}"))),
                    ),
            )
            .children(hint.map(|key| note(key).mt(px(4.))))
            .child(div().w_full().mt(px(4.)).child(accent_slider(id, value, range, step, look, move |value: &f32, window, cx| {
                let near = presets.iter().copied().find(|preset| (value - preset).abs() <= snap);
                slide(near.unwrap_or(*value), window, cx);
            })))
            .children(limits.map(|(low, high)| {
                div()
                    .w_full()
                    .flex()
                    .justify_between()
                    .gap(px(8.))
                    .text_size(px(11.))
                    .line_height(px(16.5))
                    .text_color(Theme::text_tertiary())
                    .child(trs(low))
                    .child(trs(high))
            }));
        if !presets.is_empty() {
            level = level.child(div().w_full().mt(px(10.)).flex().flex_wrap().gap(px(6.)).children(presets.iter().copied().map(|preset| {
                let selected = (value - preset).abs() < 0.5;
                let pick = on_change.clone();
                jubbio_ui::focus::tabbable(div().id(SharedString::from(format!("{id}-{preset:.0}"))))
                    .h(px(28.))
                    .px(px(10.))
                    .flex()
                    .items_center()
                    .rounded(px(10.))
                    .border_1()
                    .border_color(if selected { Theme::accent_border() } else { Theme::border_subtle() })
                    .bg(if selected { Theme::accent_subtle() } else { alpha(Theme::surface_inset(), 0.5) })
                    .text_size(px(12.))
                    .font(tabular(inter(FontWeight::MEDIUM)))
                    .text_color(if selected { Theme::accent_primary_text() } else { Theme::text_secondary() })
                    .cursor_pointer()
                    .when(!selected, |d| d.hover(|s| s.bg(Theme::interactive_active())))
                    .child(if preset == 0. { trs("voice.instant") } else { SharedString::from(format!("{preset:.0}{unit}")) })
                    .on_click(move |_, window, cx| pick(preset, window, cx))
            })));
        }
        level.into_any_element()
    }
}
