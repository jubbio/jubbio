use crate::theme::{inter, Theme};
use gpui::{div, img, prelude::*, px, Div, FontWeight};

pub fn jubbio_wordmark() -> Div {
    wordmark(28.0, 25.0, 4.0)
}

pub(crate) fn compact_jubbio_wordmark() -> Div {
    wordmark(18.0, 18.0, 2.0)
}

fn wordmark(logo_size: f32, text_size: f32, inset: f32) -> Div {
    div()
        .flex_none()
        .flex()
        .items_center()
        .child(img("icons/jubbio-logo.svg").size(px(logo_size)).flex_none())
        .child(
            div()
                .ml(px(-inset))
                .pt(px(inset))
                .text_size(px(text_size))
                .font(inter(FontWeight::SEMIBOLD))
                .text_color(Theme::text_primary())
                .child("ubbio"),
        )
}
