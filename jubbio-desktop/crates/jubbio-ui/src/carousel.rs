//! `Carousel` (components/ui/carousel.tsx): a horizontal strip with the web's round arrow controls.
//!
//! Embla is replaced by GPUI's native horizontal scroll; the arrows ease by one item. Each child is
//! one slide (`basis-full` in the web), so `item_width` is the caller's content width.

use crate::style::shadow_xs;
use crate::theme::Theme;
use crate::icon;
use gpui::{
    div, prelude::*, px, AnyElement, App, ClickEvent, ElementId, IntoElement, ParentElement,
    ScrollHandle, SharedString, Window,
};
use std::{cell::Cell, rc::Rc};

#[derive(IntoElement)]
pub struct Carousel {
    id: ElementId,
    item_width: f32,
    gap: f32,
    show_buttons: bool,
    auto_width: bool,
    drag_free: bool,
    pad_x: f32,
    dragged: Option<Rc<Cell<bool>>>,
    children: Vec<AnyElement>,
}

impl Carousel {
    pub fn new(id: impl Into<ElementId>) -> Self {
        Self {
            id: id.into(),
            item_width: 320.0,
            gap: 16.0,
            show_buttons: true,
            auto_width: false,
            drag_free: false,
            pad_x: 0.0,
            dragged: None,
            children: Vec::new(),
        }
    }

    pub fn item_width(mut self, width: f32) -> Self {
        self.item_width = width;
        self
    }

    pub fn gap(mut self, gap: f32) -> Self {
        self.gap = gap;
        self
    }

    pub fn show_buttons(mut self, show: bool) -> Self {
        self.show_buttons = show;
        self
    }

    /// Slides keep the width they have (`flex-shrink-0`) instead of `item_width`.
    pub fn auto_width(mut self) -> Self {
        self.auto_width = true;
        self
    }

    /// Embla `dragFree`: the strip follows a pressed pointer. A drag of more than 4px raises `dragged`
    /// (see [`Self::drag_guard`]) so the slide under the pointer does not also take the click.
    pub fn drag_free(mut self) -> Self {
        self.drag_free = true;
        self
    }

    /// Horizontal padding of the strip (`px-4` on the Embla viewport).
    pub fn content_padding(mut self, pad: f32) -> Self {
        self.pad_x = pad;
        self
    }

    /// The flag a drag raises; slides read it in their click handlers to ignore the click that ends a drag.
    pub fn drag_guard(mut self, flag: Rc<Cell<bool>>) -> Self {
        self.dragged = Some(flag);
        self
    }
}

impl ParentElement for Carousel {
    fn extend(&mut self, elements: impl IntoIterator<Item = AnyElement>) {
        self.children.extend(elements);
    }
}

impl RenderOnce for Carousel {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let scroll = window.use_keyed_state(
            (self.id.clone(), "carousel-scroll"),
            cx,
            |_, _| ScrollHandle::new(),
        );
        let handle = scroll.read(cx).clone();
        let offset = handle.offset().x;
        let max = handle.max_offset().width;
        let at_start = offset <= px(0.5);
        let at_end = max > px(0.0) && offset >= max - px(0.5);
        let step = px(self.item_width + self.gap);
        let drag = window.use_keyed_state((self.id.clone(), "carousel-drag"), cx, |_, _| {
            Rc::new(Cell::new(None::<(gpui::Point<gpui::Pixels>, gpui::Point<gpui::Pixels>)>))
        });
        let drag_start = drag.read(cx).clone();
        let dragged = self.dragged.clone().unwrap_or_else(|| Rc::new(Cell::new(false)));
        let previous = scroll.clone();
        let next = scroll.clone();
        let (auto_width, item_width) = (self.auto_width, self.item_width);
        let mut content = div()
            .id(self.id.clone())
            .w_full()
            .overflow_x_scroll()
            .track_scroll(&handle)
            .child(
                div()
                    .flex()
                    .flex_row()
                    .gap(px(self.gap))
                    .px(px(self.pad_x))
                    .children(self.children.into_iter().map(move |item| {
                        let slide = div().flex_none().min_w_0();
                        if auto_width { slide.child(item) } else { slide.w(px(item_width)).child(item) }
                    })),
            );
        if self.drag_free {
            let (down_start, move_start, up_start, out_start) = (drag_start.clone(), drag_start.clone(), drag_start.clone(), drag_start);
            let (down_flag, move_flag) = (dragged.clone(), dragged);
            let (down_scroll, move_scroll) = (scroll.clone(), scroll.clone());
            content = content
                .on_mouse_down(gpui::MouseButton::Left, move |event: &gpui::MouseDownEvent, _, cx| {
                    down_flag.set(false);
                    down_start.set(Some((event.position, down_scroll.read(cx).offset())));
                })
                .on_mouse_move(move |event: &gpui::MouseMoveEvent, window, cx| {
                    if event.pressed_button != Some(gpui::MouseButton::Left) {
                        move_start.set(None);
                        return;
                    }
                    let Some((start, offset)) = move_start.get() else { return };
                    let dx = event.position.x - start.x;
                    if dx.abs() > px(4.0) {
                        move_flag.set(true);
                    }
                    if move_flag.get() {
                        let handle = move_scroll.read(cx);
                        let x = (offset.x + dx).min(px(0.0)).max(-handle.max_offset().width);
                        handle.set_offset(gpui::point(x, offset.y));
                        cx.stop_propagation();
                        window.refresh();
                    }
                })
                .on_mouse_up(gpui::MouseButton::Left, move |_, _, _| up_start.set(None))
                .on_mouse_up_out(gpui::MouseButton::Left, move |_, _, _| out_start.set(None));
        }
        let mut wrapper = div().relative().w_full().child(content);
        if self.show_buttons {
            wrapper = wrapper
                .child(
                    div()
                        .absolute()
                        .left(px(-48.0))
                        .top_0()
                        .bottom_0()
                        .flex()
                        .items_center()
                        .child(arrow(
                            ElementId::Name(SharedString::from(format!("{}-previous", self.id))),
                            "icons/lucide-arrow-left.svg",
                            at_start,
                            move |_, window, cx| {
                                previous.update(cx, |handle, _| {
                                    handle.smooth_scroll_by(gpui::point(-step, px(0.0)))
                                });
                                window.refresh();
                            },
                        )),
                )
                .child(
                    div()
                        .absolute()
                        .right(px(-48.0))
                        .top_0()
                        .bottom_0()
                        .flex()
                        .items_center()
                        .child(arrow(
                            ElementId::Name(SharedString::from(format!("{}-next", self.id))),
                            "icons/lucide-arrow-right.svg",
                            at_end,
                            move |_, window, cx| {
                                next.update(cx, |handle, _| {
                                    handle.smooth_scroll_by(gpui::point(step, px(0.0)))
                                });
                                window.refresh();
                            },
                        )),
                );
        }
        wrapper
    }
}

fn arrow(
    id: ElementId,
    path: &'static str,
    disabled: bool,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> impl IntoElement {
    let handler: Rc<dyn Fn(&ClickEvent, &mut Window, &mut App)> = Rc::new(on_click);
    div()
        .id(id)
        .size(px(32.0))
        .flex_none()
        .flex()
        .items_center()
        .justify_center()
        .rounded_full()
        .border_1()
        .border_color(Theme::border_default())
        .bg(Theme::background())
        .shadow(shadow_xs())
        .when(disabled, |button| button.opacity(0.5))
        .when(!disabled, |button| {
            button
                .cursor_pointer()
                .hover(|style| style.bg(Theme::accent()))
                .on_click(move |event, window, cx| handler(event, window, cx))
        })
        .child(icon(
            path,
            16.0,
            if disabled { Theme::text_muted() } else { Theme::text_primary() },
        ))
}

