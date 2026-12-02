//! `Card` and its parts (components/ui/card.tsx), as plain `Div`s to chain on.
//!
//! ```ignore
//! card()
//!     .child(card_header().child(card_title("Members")).child(card_description("People in this server")))
//!     .child(card_content().child(list))
//!     .child(card_footer().child(Button::new("invite", "Invite")))
//! ```
use crate::style::StyledExt;
use crate::theme::{alpha, radius, text, Theme};
use gpui::{div, prelude::*, px, Div, SharedString};

/// `bg-surface-raised/50 text-text-primary flex flex-col gap-6 rounded-xl border border-border-default
/// py-6 shadow-sm`.
pub fn card() -> Div {
    div()
        .flex()
        .flex_col()
        .gap(px(24.0))
        .py(px(24.0))
        .radius(radius::XL)
        .border_1()
        .border_color(Theme::border_default())
        .bg(alpha(Theme::surface_raised(), 0.5))
        .text_color(Theme::text_primary())
        .shadow_sm()
}

/// `CardHeader`: `gap-1.5 px-6`, title above description.
pub fn card_header() -> Div {
    div().flex().flex_col().gap(px(6.0)).px(px(24.0))
}

/// `CardTitle`: `leading-none font-semibold`.
pub fn card_title(title: impl Into<SharedString>) -> Div {
    div()
        .text_px(text::BASE)
        .line_height(px(text::BASE))
        .semibold()
        .child(title.into())
}

/// `CardDescription`: `text-text-tertiary text-sm`.
pub fn card_description(description: impl Into<SharedString>) -> Div {
    div()
        .text_px(text::SM)
        .text_color(Theme::text_tertiary())
        .child(description.into())
}

/// `CardContent`: `px-6`.
pub fn card_content() -> Div {
    div().px(px(24.0))
}

/// `CardFooter`: `flex items-center px-6`.
pub fn card_footer() -> Div {
    div().flex().items_center().px(px(24.0))
}
