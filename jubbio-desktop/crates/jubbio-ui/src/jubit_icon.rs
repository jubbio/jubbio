//! `JubitIcon` (components/ui/jubit-icon.tsx): the inline Jubit coin, 24px by default.

use gpui::{img, prelude::*, px, IntoElement, ObjectFit};

#[derive(IntoElement)]
pub struct JubitIcon {
    size: f32,
}

impl JubitIcon {
    pub fn new() -> Self {
        Self { size: 24.0 }
    }

    pub fn size(mut self, size: f32) -> Self {
        self.size = size;
        self
    }
}

impl Default for JubitIcon {
    fn default() -> Self {
        Self::new()
    }
}

impl RenderOnce for JubitIcon {
    fn render(self, _window: &mut gpui::Window, _cx: &mut gpui::App) -> impl IntoElement {
        img("tasks/jubit-coin.png")
            .size(px(self.size))
            .flex_none()
            .object_fit(ObjectFit::Contain)
    }
}
