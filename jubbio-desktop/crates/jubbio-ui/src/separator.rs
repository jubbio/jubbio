//! `Separator` (components/ui/separator.tsx): a 1px `bg-border` line, full width or full height.
use crate::theme::Theme;
use gpui::{div, prelude::*, px, App, IntoElement, Window};

#[derive(IntoElement)]
pub struct Separator {
    vertical: bool,
    color: Option<gpui::Rgba>,
}

impl Separator {
    /// `orientation="horizontal"`: `h-px w-full`.
    pub fn horizontal() -> Self {
        Self { vertical: false, color: None }
    }

    /// `orientation="vertical"`: `h-full w-px`.
    pub fn vertical() -> Self {
        Self { vertical: true, color: None }
    }

    pub fn color(mut self, color: gpui::Rgba) -> Self { self.color = Some(color); self }

    pub fn into_div(self) -> gpui::Div {
        let line = div().flex_none().bg(self.color.unwrap_or_else(Theme::border_default));
        if self.vertical {
            line.w(px(1.0)).h_full()
        } else {
            line.h(px(1.0)).w_full()
        }
    }
}

impl RenderOnce for Separator {
    fn render(self, _window: &mut Window, _cx: &mut App) -> impl IntoElement { self.into_div() }
}
