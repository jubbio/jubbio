//! `Avatar` (components/ui/avatar.tsx): `size-8 shrink-0 rounded-full`, the picture covering it, and
//! `AvatarFallback` (`bg-muted`, centred) while there is none.
//!
//! ```ignore
//! Avatar::new().size(40.0).image(picture).fallback("JB")
//! ```
use crate::theme::Theme;
use gpui::{div, img, prelude::*, px, AnyElement, App, ImageSource, IntoElement, ObjectFit, SharedString, Window};

#[derive(IntoElement)]
pub struct Avatar {
    size: f32,
    image: Option<ImageSource>,
    fallback: Option<SharedString>,
    radius: Option<f32>,
    content: Option<AnyElement>,
    background: Option<gpui::Rgba>,
}

impl Avatar {
    pub fn new() -> Self {
        Self {
            size: 32.0,
            image: None,
            fallback: None,
            radius: None,
            content: None,
            background: None,
        }
    }

    /// The side in px (`size-8` = 32 when not set).
    pub fn size(mut self, size: f32) -> Self {
        self.size = size;
        self
    }

    /// `AvatarImage`: a decoded picture, an asset path or a URL.
    pub fn image(mut self, source: impl Into<ImageSource>) -> Self {
        self.image = Some(source.into());
        self
    }

    /// Like [`Avatar::image`] for a picture that may not be there yet.
    pub fn image_opt(mut self, source: Option<impl Into<ImageSource>>) -> Self {
        self.image = source.map(Into::into);
        self
    }

    /// `AvatarFallback`: shown while there is no picture (initials).
    pub fn fallback(mut self, text: impl Into<SharedString>) -> Self {
        self.fallback = Some(text.into());
        self
    }

    pub fn radius(mut self, radius: f32) -> Self { self.radius = Some(radius); self }
    pub fn fallback_background(mut self, color: gpui::Rgba) -> Self { self.background = Some(color); self }

    /// A host-provided image element, e.g. a progressively decoded GIF. The host retains playback
    /// control and applies the same radius to the image; the kit owns the avatar frame.
    pub fn content(mut self, content: impl IntoElement) -> Self { self.content = Some(content.into_any_element()); self }
}

impl Default for Avatar {
    fn default() -> Self {
        Self::new()
    }
}

impl Avatar {
    pub fn into_div(self) -> gpui::Div {
        let radius = self.radius.unwrap_or(self.size / 2.0);
        let frame = div().relative().flex().flex_none().size(px(self.size)).rounded(px(radius));
        if let Some(content) = self.content { return frame.child(content); }
        match self.image {
            Some(source) => frame.child(
                img(source)
                    .size_full()
                    .rounded(px(radius))
                    .object_fit(ObjectFit::Cover),
            ),
            None => frame.child(
                div()
                    .size_full()
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded(px(radius))
                    .bg(self.background.unwrap_or_else(Theme::muted))
                    .children(self.fallback),
            ),
        }
    }
}

impl RenderOnce for Avatar {
    fn render(self, _window: &mut Window, _cx: &mut App) -> impl IntoElement { self.into_div() }
}
