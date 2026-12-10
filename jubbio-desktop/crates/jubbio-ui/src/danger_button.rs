//! `DangerButton`: the full-width delete button of a danger zone, the web's developer-portal "delete application"
//! button (`variant="outline"` with a red tint: `h-10 w-full text-red-400 hover:text-red-300`, red raised edge and a
//! red gradient fill that gets stronger on hover).
//!
//! ```ignore
//! DangerButton::new("delete-channel", "Delete channel")
//!     .icon("icons/solar-trash-bin-trash-bold-duotone.svg")
//!     .on_click(cx.listener(|this, _, _, cx| this.confirm_delete(cx)))
//! ```
use crate::raised::raised_edge;
use crate::theme::{tw, Theme};
use crate::icon;
use gpui::{div, prelude::*, px, App, ClickEvent, ElementId, IntoElement, Rgba, SharedString, Window};
use std::rc::Rc;

fn red(alpha: f32) -> Rgba {
    Rgba { a: alpha, ..tw::red_500() }
}

#[derive(IntoElement)]
pub struct DangerButton {
    id: ElementId,
    label: SharedString,
    icon: Option<&'static str>,
    disabled: bool,
    on_click: Option<Rc<dyn Fn(&ClickEvent, &mut Window, &mut App)>>,
}

impl DangerButton {
    pub fn new(id: impl Into<ElementId>, label: impl Into<SharedString>) -> Self {
        Self { id: id.into(), label: label.into(), icon: None, disabled: false, on_click: None }
    }

    pub fn icon(mut self, path: &'static str) -> Self {
        self.icon = Some(path);
        self
    }

    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    pub fn on_click(mut self, handler: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static) -> Self {
        self.on_click = Some(Rc::new(handler));
        self
    }
}

impl RenderOnce for DangerButton {
    fn render(self, _window: &mut Window, _cx: &mut App) -> impl IntoElement {
        let group = SharedString::from(format!("{}-danger", self.id));
        let dark = Theme::is_dark();
        let (rest, hover) = if dark {
            (
                gpui::linear_gradient(180.0, gpui::linear_color_stop(red(0.14), 0.0), gpui::linear_color_stop(red(0.05), 1.0)),
                gpui::linear_gradient(180.0, gpui::linear_color_stop(red(0.22), 0.0), gpui::linear_color_stop(red(0.09), 1.0)),
            )
        } else {
            (
                gpui::linear_gradient(180.0, gpui::linear_color_stop(red(0.10), 0.0), gpui::linear_color_stop(red(0.10), 1.0)),
                gpui::linear_gradient(180.0, gpui::linear_color_stop(red(0.16), 0.0), gpui::linear_color_stop(red(0.16), 1.0)),
            )
        };
        let (ink, ink_hover) = if dark { (tw::red_400(), tw::red_300()) } else { (tw::red_600(), tw::red_700()) };
        let handler = self.on_click.filter(|_| !self.disabled);
        div()
            .id(self.id)
            .group(group.clone())
            .relative()
            .w_full()
            .h(px(40.0))
            .px(px(16.0))
            .flex()
            .items_center()
            .justify_center()
            .gap(px(8.0))
            .rounded(px(8.0))
            .bg(rest)
            .text_size(px(14.0))
            .font(crate::theme::inter(gpui::FontWeight::MEDIUM))
            .text_color(ink)
            .when(self.disabled, |d| d.opacity(0.5))
            .when(!self.disabled, |d| {
                crate::focus::tabbable(d).cursor_pointer().hover(move |s| s.bg(hover.clone()).text_color(ink_hover))
            })
            .children(self.icon.map(|path| icon(path, 16.0, ink).group_hover(group.clone(), move |s| s.text_color(ink_hover))))
            .child(self.label)
            .child(raised_edge(8.0).tint(tw::red_400()).hover_group(group))
            .when_some(handler, |d, handler| d.on_click(move |e, w, c| handler(e, w, c)))
    }
}

