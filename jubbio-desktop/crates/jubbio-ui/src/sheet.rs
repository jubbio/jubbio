//! `Sheet` (components/ui/sheet.tsx): a portal-style overlay with a side panel.
//!
//! `side` is `Right` / `Left` / `Top` / `Bottom`; the web's `w-3/4 max-w-sm` is a 384px default
//! width, overridable with [`Sheet::width`]. The bottom side doubles as the mobile drawer (the web's
//! `drawer.tsx` is the same bottom sheet with a drag handle).

use crate::style::StyledExt;
use crate::theme::{alpha, radius, text, tw, Theme};
use crate::{Button, ButtonSize, ButtonVariant};
use gpui::{
    deferred, div, prelude::*, px, AnyElement, App, ElementId, IntoElement, MouseButton,
    ParentElement, SharedString, Window,
};
use std::rc::Rc;

#[derive(Clone, Copy, PartialEq, Eq, Default)]
pub enum SheetSide {
    Right,
    Left,
    Top,
    #[default]
    Bottom,
}

type DismissHandler = Rc<dyn Fn(&mut Window, &mut App)>;

#[derive(IntoElement)]
pub struct Sheet {
    id: ElementId,
    side: SheetSide,
    width: f32,
    show_close: bool,
    on_dismiss: Option<DismissHandler>,
    children: Vec<AnyElement>,
}

impl Sheet {
    pub fn new(id: impl Into<ElementId>) -> Self {
        Self {
            id: id.into(),
            side: SheetSide::Right,
            width: 384.0,
            show_close: true,
            on_dismiss: None,
            children: Vec::new(),
        }
    }

    pub fn side(mut self, side: SheetSide) -> Self {
        self.side = side;
        self
    }

    pub fn width(mut self, width: f32) -> Self {
        self.width = width;
        self
    }

    pub fn show_close(mut self, show: bool) -> Self {
        self.show_close = show;
        self
    }

    /// A press on the scrim or the close button.
    pub fn on_dismiss(mut self, handler: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.on_dismiss = Some(Rc::new(handler));
        self
    }
}

impl ParentElement for Sheet {
    fn extend(&mut self, elements: impl IntoIterator<Item = AnyElement>) {
        self.children.extend(elements);
    }
}

impl RenderOnce for Sheet {
    fn render(self, _window: &mut Window, _cx: &mut App) -> impl IntoElement {
        let dismiss = self.on_dismiss.clone();
        let scrim_dismiss = dismiss.clone();
        let close_dismiss = dismiss.clone();
        let mut panel = div()
            .absolute()
            .flex()
            .flex_col()
            .gap(px(16.0))
            .bg(Theme::background())
            .shadow_lg()
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation());
        panel = match self.side {
            SheetSide::Right => panel
                .top_0()
                .right_0()
                .h_full()
                .w(px(self.width))
                .border_l_1()
                .border_color(Theme::border_default()),
            SheetSide::Left => panel
                .top_0()
                .left_0()
                .h_full()
                .w(px(self.width))
                .border_r_1()
                .border_color(Theme::border_default()),
            SheetSide::Top => panel
                .top_0()
                .left_0()
                .right_0()
                .max_h(px(480.0))
                .border_b_1()
                .border_color(Theme::border_default()),
            SheetSide::Bottom => panel
                .bottom_0()
                .left_0()
                .right_0()
                .max_h(px(480.0))
                .rounded_t(px(radius::LG))
                .border_t_1()
                .border_color(Theme::border_default()),
        };
        if self.show_close {
            let mut close = Button::icon_only(
                ElementId::Name(SharedString::from(format!("{}-close", self.id))),
                "icons/lucide-x.svg",
            )
            .size(ButtonSize::Icon)
            .variant(ButtonVariant::Ghost);
            if let Some(handler) = close_dismiss {
                close = close.on_click(move |_: &gpui::ClickEvent, window: &mut Window, cx: &mut App| {
                    handler(window, cx);
                });
            }
            panel = panel.child(div().absolute().top(px(16.0)).right(px(16.0)).child(close));
        }
        deferred(
            div()
                .absolute()
                .top_0()
                .left_0()
                .size_full()
                .occlude()
                .child(
                    div()
                        .absolute()
                        .top_0()
                        .left_0()
                        .size_full()
                        .bg(alpha(tw::black(), 0.5))
                        .when_some(scrim_dismiss, |scrim, handler| {
                            scrim.on_mouse_down(MouseButton::Left, move |_, window, cx| {
                                handler(window, cx)
                            })
                        }),
                )
                .child(panel.children(self.children)),
        )
        .with_priority(205)
    }
}

/// `SheetHeader`: `flex flex-col gap-1.5 p-4`.
pub fn sheet_header() -> gpui::Div {
    div().flex().flex_col().gap(px(6.0)).p(px(16.0))
}

/// `SheetFooter`: `mt-auto flex flex-col gap-2 p-4`.
pub fn sheet_footer() -> gpui::Div {
    div().mt_auto().flex().flex_col().gap(px(8.0)).p(px(16.0))
}

/// `SheetTitle`: `text-foreground font-semibold`.
pub fn sheet_title(title: impl Into<SharedString>) -> gpui::Div {
    div()
        .semibold()
        .text_color(Theme::foreground())
        .child(title.into())
}

/// `SheetDescription`: `text-muted-foreground text-sm`.
pub fn sheet_description(description: impl Into<SharedString>) -> gpui::Div {
    div()
        .text_px(text::SM)
        .text_color(Theme::text_muted())
        .child(description.into())
}

/// The mobile drawer's drag handle: `mx-auto my-4 h-2 w-[100px] rounded-full bg-muted`.
pub fn drawer_handle() -> gpui::Div {
    div()
        .mx_auto()
        .my(px(16.0))
        .h(px(8.0))
        .w(px(100.0))
        .rounded_full()
        .bg(Theme::text_muted())
}

