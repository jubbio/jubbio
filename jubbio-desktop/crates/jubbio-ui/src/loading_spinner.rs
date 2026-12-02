//! `LoadingSpinner` (components/ui/LoadingSpinner.tsx): the full-page bootstrap loader, the Jubbio
//! logo over `bg-surface-base` with an optional pulsing message.

use crate::style::StyledExt;
use crate::theme::{text, Theme};
use gpui::{
    div, img, prelude::*, px, App, ElementId, IntoElement, SharedString,
    Window,
};
use std::time::Duration;

#[derive(IntoElement)]
pub struct LoadingSpinner {
    message: Option<SharedString>,
    logo_size: f32,
    children: Vec<gpui::AnyElement>,
}

/// Anything added as a child (a retry button, an error line) sits under the logo and message.
impl ParentElement for LoadingSpinner {
    fn extend(&mut self, elements: impl IntoIterator<Item = gpui::AnyElement>) {
        self.children.extend(elements);
    }
}

impl LoadingSpinner {
    pub fn new() -> Self {
        Self { message: None, logo_size: 56.0, children: Vec::new() }
    }

    pub fn message(mut self, message: impl Into<SharedString>) -> Self {
        self.message = Some(message.into());
        self
    }

    /// The logo is `w-12 sm:w-14 md:w-16` in the web; pass the size the window has room for.
    pub fn logo_size(mut self, size: f32) -> Self {
        self.logo_size = size;
        self
    }
}

impl Default for LoadingSpinner {
    fn default() -> Self {
        Self::new()
    }
}

impl RenderOnce for LoadingSpinner {
    fn render(self, _window: &mut Window, _cx: &mut App) -> impl IntoElement {
        let message = self.message.map(|message| {
            let id = ElementId::Name(SharedString::from(format!("loading-message-{message}")));
            gpui::paint_animation(
                id,
                div().text_px(text::SM).text_color(Theme::text_tertiary()).child(message),
                gpui::PaintAnimation::Pulse { duration: Duration::from_millis(1600), min_opacity: 0.5 },
            )
        });
        div()
            .size_full()
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .gap(px(16.0))
            .bg(Theme::surface_base())
            .child(img("icons/jubbio-logo.svg").size(px(self.logo_size)).flex_none())
            .children(message)
            .children(self.children)
    }
}
