//! Text link with an underline (`Link` in auth_controls.slint).
use crate::theme::Theme;
use gpui::{
    div, prelude::*, px, App, ClickEvent, ElementId, Hsla, IntoElement, SharedString, Window,
};
use std::rc::Rc;

#[derive(IntoElement)]
pub struct Link {
    id: ElementId,
    text: SharedString,
    size: f32,
    color: Option<Hsla>,
    on_click: Option<Rc<dyn Fn(&ClickEvent, &mut Window, &mut App)>>,
}

impl Link {
    pub fn new(id: impl Into<ElementId>, text: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            text: text.into(),
            size: 14.0,
            color: None,
            on_click: None,
        }
    }

    pub fn size(mut self, size: f32) -> Self {
        self.size = size;
        self
    }

    pub fn color(mut self, color: impl Into<Hsla>) -> Self {
        self.color = Some(color.into());
        self
    }

    pub fn on_click(mut self, handler: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static) -> Self {
        self.on_click = Some(Rc::new(handler));
        self
    }
}

impl RenderOnce for Link {
    fn render(self, _window: &mut Window, _cx: &mut App) -> impl IntoElement {
        let color = self.color.unwrap_or_else(|| Theme::text_primary().into());
        let handler = self.on_click;
        div()
            .id(self.id)
            .flex_none()
            .h(px(20.0))
            .flex()
            .items_center()
            .text_size(px(self.size))
            .text_color(color)
            .underline()
            .cursor_pointer()
            .child(self.text)
            .when_some(handler, |d, handler| d.on_click(move |event, window, cx| handler(event, window, cx)))
    }
}
