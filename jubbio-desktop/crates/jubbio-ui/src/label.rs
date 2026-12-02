//! `Label` (components/ui/label.tsx): `flex items-center gap-2 text-sm leading-none font-medium`.
use crate::style::StyledExt;
use crate::theme::{text, Theme};
use gpui::{div, prelude::*, px, AnyElement, App, IntoElement, SharedString, Window};

#[derive(IntoElement)]
pub struct Label {
    text: SharedString,
    disabled: bool,
    children: Vec<AnyElement>,
}

impl Label {
    pub fn new(text: impl Into<SharedString>) -> Self {
        Self {
            text: text.into(),
            disabled: false,
            children: Vec::new(),
        }
    }

    /// `peer-disabled:opacity-50`: the control this label belongs to is disabled.
    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }
}

/// Children follow the text in the row (a required star, a hint, the control itself).
impl ParentElement for Label {
    fn extend(&mut self, elements: impl IntoIterator<Item = AnyElement>) {
        self.children.extend(elements);
    }
}

impl Label {
    pub fn into_div(self) -> gpui::Div {
        div()
            .flex()
            .items_center()
            .gap(px(8.0))
            .text_px(text::SM)
            .line_height(px(text::SM))
            .medium()
            .text_color(Theme::text_primary())
            .when(self.disabled, |label| label.opacity(0.5))
            .child(self.text)
            .children(self.children)
    }
}

impl RenderOnce for Label {
    fn render(self, _window: &mut Window, _cx: &mut App) -> impl IntoElement { self.into_div() }
}
