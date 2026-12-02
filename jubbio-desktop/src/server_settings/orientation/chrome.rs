//! The shared look of the orientation editor (`onboarding.module.css`): pastel step cards, section headers with their
//! drawing, setup panels and blocks, rows, buttons. Everything here only builds elements.
use crate::theme::{alpha, Theme};
use crate::ui::icon;
use gpui::{div, prelude::*, px, AnyElement, FontWeight, Rgba, SharedString, Stateful};

/// `color-mix(in srgb, a t%, b)`.
pub(super) fn mix(a: Rgba, b: Rgba, t: f32) -> Rgba {
    Rgba { r: a.r * t + b.r * (1.0 - t), g: a.g * t + b.g * (1.0 - t), b: a.b * t + b.b * (1.0 - t), a: 1.0 }
}

/// A `.pastel` card: its own paper colour, ink and key colour; every text / surface token follows from them.
#[derive(Clone, Copy)]
pub(super) struct Tone {
    pub bg: Rgba,
    pub ink: Rgba,
    pub key: Rgba,
}

impl Tone {
    const fn new(bg: u32, ink: u32, key: u32) -> Self {
        Self { bg: rgb(bg), ink: rgb(ink), key: rgb(key) }
    }
    pub fn secondary(&self) -> Rgba {
        mix(self.ink, self.bg, 0.85)
    }
    pub fn tertiary(&self) -> Rgba {
        mix(self.ink, self.bg, 0.72)
    }
    pub fn muted(&self) -> Rgba {
        mix(self.ink, self.bg, 0.66)
    }
    pub fn inset(&self) -> Rgba {
        mix(self.key, self.bg, 0.15)
    }
    pub fn overlay(&self) -> Rgba {
        mix(self.key, self.bg, 0.10)
    }
    pub fn border(&self) -> Rgba {
        mix(self.key, self.bg, 0.24)
    }
}

const fn rgb(value: u32) -> Rgba {
    Rgba { r: ((value >> 16) & 255) as f32 / 255.0, g: ((value >> 8) & 255) as f32 / 255.0, b: (value & 255) as f32 / 255.0, a: 1.0 }
}

/// mint, lavender, peach, cream: the tone of step 1..4.
pub(super) const TONES: [Tone; 4] = [
    Tone::new(0xd0e3d8, 0x203a32, 0x41745f),
    Tone::new(0xdfd5ef, 0x322543, 0x7952a0),
    Tone::new(0xedc9ae, 0x4c3025, 0x93583e),
    Tone::new(0xf3eddc, 0x302d25, 0x766539),
];

/// The fixed blue palette of `.flowHeader` and `.stepFooter`.
pub(super) struct Blue;
impl Blue {
    pub const PRIMARY: Rgba = rgb(0xf0f3ff);
    pub const SECONDARY: Rgba = rgb(0xd1daf5);
    pub const MUTED: Rgba = rgb(0xa1b0d7);
    pub const RAISED: Rgba = rgb(0x25375b);
    pub const OVERLAY: Rgba = rgb(0x344b75);
    pub const INSET: Rgba = rgb(0x1e2e4e);
    pub const BORDER: Rgba = rgb(0x415476);
}

pub(super) const AMBER: Rgba = rgb(0xd9a441);
pub(super) const GREEN: Rgba = rgb(0x5fb98b);
pub(super) const RED: Rgba = rgb(0xe57373);


/// `.editorSection`: the rounded area one step lives in.
pub(super) fn editor_section() -> gpui::Div {
    div()
        .flex()
        .flex_col()
        .p(px(24.0))
        .rounded(px(24.0))
        .border_1()
        .border_color(Theme::border_subtle())
        .bg(mix(Theme::surface_overlay(), Theme::surface_raised(), 0.2))
}

/// `SectionHeader` of the editor: a pastel card with the step title and its drawing.
pub(super) fn section_header(step: usize, icon_path: &'static str, title: &str, desc: Option<&str>, art: AnyElement) -> AnyElement {
    let tone = TONES[(step.max(1) - 1).min(3)];
    div()
        .mb(px(20.0))
        .p(px(22.0))
        .flex()
        .items_center()
        .gap(px(24.0))
        .rounded(px(22.0))
        .border_1()
        .border_color(tone.border())
        .bg(tone.bg)
        .child(
            div()
                .flex_1()
                .min_w_0()
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(8.0))
                        .child(icon(icon_path, 20.0, tone.key))
                        .child(
                            div()
                                .text_size(px(20.0))
                                .line_height(px(26.0))
                                .font(crate::theme::inter(FontWeight::SEMIBOLD))
                                .text_color(tone.ink)
                                .child(SharedString::from(title.to_owned())),
                        ),
                )
                .children(desc.map(|desc| {
                    div()
                        .mt(px(9.0))
                        .max_w(px(560.0))
                        .text_size(px(14.0))
                        .line_height(px(22.0))
                        .text_color(tone.tertiary())
                        .child(SharedString::from(desc.to_owned()))
                })),
        )
        .child(div().flex_none().child(art))
        .into_any_element()
}

/// `.setupPanel`
pub(super) fn setup_panel() -> gpui::Div {
    div()
        .flex()
        .flex_col()
        .rounded(px(18.0))
        .border_1()
        .border_color(Theme::border_default())
        .bg(Theme::surface_raised())
}

/// `.setupBlock` (the separator between blocks is drawn by `first` = false).
pub(super) fn setup_block(first: bool, activation: bool) -> gpui::Div {
    // a column, so that the rows inside fill the width of the block
    div()
        .flex()
        .flex_col()
        .when(activation, |d| d.px(px(22.0)).py(px(18.0)))
        .when(!activation, |d| d.p(px(22.0)))
        .when(!first, |d| d.border_t_1().border_color(Theme::border_subtle()))
}

/// `h3` + `p` of a block.
pub(super) fn block_heading(title: &str, desc: Option<&str>) -> gpui::Div {
    div()
        .min_w_0()
        .child(
            div()
                .text_size(px(14.0))
                .line_height(px(20.0))
                .font(crate::theme::inter(FontWeight::SEMIBOLD))
                .text_color(Theme::text_primary())
                .child(SharedString::from(title.to_owned())),
        )
        .children(desc.map(|desc| {
            div()
                .mt(px(4.0))
                .text_size(px(12.0))
                .line_height(px(19.5))
                .text_color(Theme::text_muted())
                .child(SharedString::from(desc.to_owned()))
        }))
}

/// `.setupChannelHeading`
pub(super) fn heading_row() -> gpui::Div {
    div().flex().items_center().justify_between().gap(px(16.0))
}

/// `.modeNote`
pub(super) fn mode_note(icon_path: &'static str, text: String, ok: bool) -> gpui::Div {
    let color = if ok { Theme::text_muted() } else { AMBER };
    div()
        .mt(px(17.0))
        .flex()
        .items_start()
        .gap(px(7.0))
        .text_size(px(11.0))
        .line_height(px(19.0))
        .text_color(color)
        .child(div().mt(px(2.0)).flex_none().child(icon(icon_path, 16.0, color)))
        .child(div().flex_1().min_w_0().child(SharedString::from(text)))
}

/// `.setupCount`
pub(super) fn count_chip(text: String) -> gpui::Div {
    div()
        .flex_none()
        .px(px(9.0))
        .py(px(5.0))
        .rounded(px(7.0))
        .bg(Theme::surface_inset())
        .text_size(px(11.0))
        .line_height(px(14.0))
        .font(crate::theme::inter(FontWeight::SEMIBOLD))
        .text_color(Theme::text_secondary())
        .child(SharedString::from(text))
}

/// `.addButton`
pub(super) fn add_button(id: impl Into<gpui::ElementId>, label: &str, disabled: bool) -> Stateful<gpui::Div> {
    div()
        .id(id)
        .w_full()
        .min_h(px(48.0))
        .px(px(16.0))
        .flex()
        .items_center()
        .justify_center()
        .gap(px(8.0))
        .rounded(px(14.0))
        .border_1()
        .border_color(Theme::border_default())
        .bg(Theme::surface_overlay())
        .text_size(px(14.0))
        .font(crate::theme::inter(FontWeight::SEMIBOLD))
        .text_color(Theme::text_secondary())
        .when(disabled, |d| d.opacity(0.4).cursor_not_allowed())
        .when(!disabled, |d| {
            d.cursor_pointer()
                .hover(|s| s.bg(Theme::surface_inset()).border_color(Theme::border_strong()).text_color(Theme::text_primary()))
        })
        .child(icon("icons/solar-add-circle-bold-duotone.svg", 20.0, Theme::text_secondary()))
        .child(SharedString::from(label.to_owned()))
}

/// `secondaryButton`: `h-9 px-3 rounded-lg bg-surface-inset/40`.
pub(super) fn secondary_button(id: impl Into<gpui::ElementId>, icon_path: Option<&'static str>, label: &str, disabled: bool) -> Stateful<gpui::Div> {
    div()
        .id(id)
        .h(px(36.0))
        .px(px(12.0))
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .gap(px(6.0))
        .rounded(px(8.0))
        .bg(alpha(Theme::surface_inset(), 0.4))
        .text_size(px(14.0))
        .font(crate::theme::inter(FontWeight::MEDIUM))
        .text_color(Theme::text_secondary())
        .when(disabled, |d| d.opacity(0.4).cursor_not_allowed())
        .when(!disabled, |d| d.cursor_pointer().hover(|s| s.bg(Theme::interactive_muted())))
        .children(icon_path.map(|path| icon(path, 16.0, Theme::text_secondary())))
        .child(SharedString::from(label.to_owned()))
}

/// `primaryButton` + `.nextButton`: the accent button of a step.
pub(super) fn primary_button(id: impl Into<gpui::ElementId>, label: &str, icon_left: Option<&'static str>, icon_right: Option<&'static str>, disabled: bool) -> Stateful<gpui::Div> {
    div()
        .id(id)
        .min_h(px(40.0))
        .px(px(17.0))
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .gap(px(6.0))
        .rounded(px(12.0))
        .border_1()
        .border_color(gpui::rgba(0x00000000))
        .bg(Theme::accent_primary())
        .text_size(px(14.0))
        .font(crate::theme::inter(FontWeight::SEMIBOLD))
        .text_color(Theme::on_accent_button())
        .when(disabled, |d| d.opacity(0.4).cursor_not_allowed())
        .when(!disabled, |d| d.cursor_pointer().hover(|s| s.bg(Theme::accent_primary_hover())))
        .children(icon_left.map(|path| icon(path, 16.0, Theme::on_accent_button())))
        .child(SharedString::from(label.to_owned()))
        .children(icon_right.map(|path| icon(path, 16.0, Theme::on_accent_button())))
}

/// `.questionEdit`
pub(super) fn edit_button(id: impl Into<gpui::ElementId>, label: &str, icon_path: Option<&'static str>) -> Stateful<gpui::Div> {
    div()
        .id(id)
        .min_h(px(36.0))
        .px(px(12.0))
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .gap(px(7.0))
        .rounded(px(10.0))
        .bg(Theme::surface_overlay())
        .text_size(px(12.0))
        .text_color(Theme::text_secondary())
        .cursor_pointer()
        .hover(|s| s.bg(Theme::interactive_hover()).text_color(Theme::text_primary()))
        .children(icon_path.map(|path| icon(path, 16.0, Theme::text_secondary())))
        .child(SharedString::from(label.to_owned()))
}

/// `iconButton`: the red trash button of a row.
pub(super) fn trash_button(id: impl Into<gpui::ElementId>) -> Stateful<gpui::Div> {
    div()
        .id(id)
        .size(px(36.0))
        .flex_none()
        .flex()
        .items_center()
        .justify_center()
        .rounded(px(8.0))
        .cursor_pointer()
        .hover(|s| s.bg(alpha(crate::theme::tw::red_500(), 0.1)))
        .child(icon("icons/solar-trash-bin-trash-bold-duotone.svg", 16.0, Theme::text_tertiary()))
}

/// `.questionRow`: a bordered row of a task / resource list (`leading` is the 44px image or icon tile).
pub(super) fn row(id: impl Into<gpui::ElementId>) -> Stateful<gpui::Div> {
    div()
        .id(id)
        .px(px(16.0))
        .py(px(14.0))
        .flex()
        .items_center()
        .gap(px(12.0))
        .rounded(px(14.0))
        .border_1()
        .border_color(Theme::border_default())
        .bg(Theme::surface_overlay())
        .hover(|s| s.border_color(Theme::border_strong()))
}

/// `.rowIcon`
pub(super) fn row_icon(path: &'static str) -> gpui::Div {
    div()
        .size(px(44.0))
        .flex_none()
        .flex()
        .items_center()
        .justify_center()
        .rounded(px(10.0))
        .bg(Theme::surface_inset())
        .child(icon(path, 20.0, Theme::text_secondary()))
}

/// `AddButton`'s group: the rows, then the button.
pub(super) fn stack(gap: f32) -> gpui::Div {
    div().flex().flex_col().gap(px(gap))
}
