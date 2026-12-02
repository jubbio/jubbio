//! `Kbd` (components/shared/Kbd.tsx): a shortcut such as `Ctrl+K`, one key cap per part.
//!
//! Cap: `min-w-[24px] h-[24px] px-[7px] rounded bg-surface-base border border-border-strong text-xs
//! font-semibold text-text-primary`, `shadow-[0_1px_0_1px_rgba(0,0,0,0.2)]`; the `+` between caps is
//! `text-text-secondary text-xs font-bold mx-px`.
use crate::style::{hard_shadow, StyledExt};
use crate::theme::{radius, text, Theme};
use gpui::{div, prelude::*, px, App, IntoElement, SharedString, Window};

#[derive(IntoElement)]
pub struct Kbd {
    keys: SharedString,
}

impl Kbd {
    /// `keys` like `"Ctrl+Shift+M"`.
    pub fn new(keys: impl Into<SharedString>) -> Self {
        Self { keys: keys.into() }
    }
}

impl RenderOnce for Kbd {
    fn render(self, _window: &mut Window, _cx: &mut App) -> impl IntoElement {
        let parts: Vec<SharedString> = self.keys.split('+').map(|part| part.trim().to_owned().into()).collect();
        let last = parts.len().saturating_sub(1);
        let mut row = div().flex_none().flex().items_center().gap(px(3.0));
        for (index, part) in parts.into_iter().enumerate() {
            row = row.child(
                div()
                    .min_w(px(24.0))
                    .h(px(24.0))
                    .px(px(7.0))
                    .flex()
                    .items_center()
                    .justify_center()
                    .radius(radius::BASE)
                    .bg(Theme::surface_base())
                    .border_1()
                    .border_color(Theme::border_strong())
                    .shadow(vec![hard_shadow(1.0, 1.0, gpui::hsla(0.0, 0.0, 0.0, 0.2))])
                    .text_px(text::XS)
                    .line_height(px(text::XS))
                    .semibold()
                    .text_color(Theme::text_primary())
                    .child(part),
            );
            if index < last {
                row = row.child(
                    div()
                        .mx(px(1.0))
                        .text_px(text::XS)
                        .bold()
                        .text_color(Theme::text_secondary())
                        .child("+"),
                );
            }
        }
        row
    }
}
