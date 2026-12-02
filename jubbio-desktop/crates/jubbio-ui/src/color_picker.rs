//! A colour picker body in the style of the system pickers: a saturation / value square, a hue bar, the previous
//! and the new colour side by side, a hex field (the caller's editor) and the red / green / blue values.
//!
//! The kit owns no text editor, so the hex field is passed in as an element; every change of the square or the
//! bar is reported as `(hue, saturation, value)` and the caller stores it (keeping the hue for greys).
//! Put it inside a [`crate::popover`] anchored to the swatch that opens it.
use crate::theme::{alpha, tw, Theme};
use gpui::{
    div, point, prelude::*, px, AnyElement, App, ElementId, FontWeight, IntoElement, MouseButton, MouseDownEvent,
    MouseMoveEvent, MouseUpEvent, Rgba, SharedString, Window,
};
use std::{cell::Cell, rc::Rc};

pub type Hsv = (f32, f32, f32);

#[derive(Clone, Copy, PartialEq, Eq)]
enum Pad {
    Square,
    Bar,
}

thread_local! {
    static DRAG: Cell<Option<Pad>> = const { Cell::new(None) };
}

pub fn hsv_to_rgb(h: f32, s: f32, v: f32) -> (f32, f32, f32) {
    let h = h.rem_euclid(360.0);
    let c = v * s;
    let x = c * (1.0 - ((h / 60.0) % 2.0 - 1.0).abs());
    let m = v - c;
    let (r, g, b) = match (h / 60.0) as u32 {
        0 => (c, x, 0.0),
        1 => (x, c, 0.0),
        2 => (0.0, c, x),
        3 => (0.0, x, c),
        4 => (x, 0.0, c),
        _ => (c, 0.0, x),
    };
    (r + m, g + m, b + m)
}

pub fn rgb_to_hsv((r, g, b): (f32, f32, f32)) -> Hsv {
    let max = r.max(g).max(b);
    let delta = max - r.min(g).min(b);
    let hue = if delta == 0.0 {
        0.0
    } else if max == r {
        60.0 * (((g - b) / delta) % 6.0)
    } else if max == g {
        60.0 * ((b - r) / delta + 2.0)
    } else {
        60.0 * ((r - g) / delta + 4.0)
    };
    (if hue < 0.0 { hue + 360.0 } else { hue }, if max == 0.0 { 0.0 } else { delta / max }, max)
}

pub fn hsv_to_hex(h: f32, s: f32, v: f32) -> String {
    let (r, g, b) = hsv_to_rgb(h, s, v);
    format!("#{:02x}{:02x}{:02x}", (r * 255.0).round() as u8, (g * 255.0).round() as u8, (b * 255.0).round() as u8)
}

#[derive(IntoElement)]
pub struct ColorPicker {
    id: SharedString,
    hsv: Hsv,
    previous: Option<Rgba>,
    hex: Option<AnyElement>,
    width: f32,
    on_change: Option<Rc<dyn Fn(Hsv, &mut Window, &mut App)>>,
}

impl ColorPicker {
    /// `id` must be unique per picker (the pads record their bounds under it).
    pub fn new(id: impl Into<SharedString>, hsv: Hsv) -> Self {
        Self { id: id.into(), hsv, previous: None, hex: None, width: 248.0, on_change: None }
    }

    /// The colour the picker was opened with (the left half of the preview).
    pub fn previous(mut self, color: Rgba) -> Self {
        self.previous = Some(color);
        self
    }

    /// The hex editor (a bordered input holding `#rrggbb`).
    pub fn hex(mut self, input: impl IntoElement) -> Self {
        self.hex = Some(input.into_any_element());
        self
    }

    pub fn width(mut self, width: f32) -> Self {
        self.width = width;
        self
    }

    pub fn on_change(mut self, handler: impl Fn(Hsv, &mut Window, &mut App) + 'static) -> Self {
        self.on_change = Some(Rc::new(handler));
        self
    }
}

const SQUARE_HEIGHT: f32 = 148.0;
const BAR_HEIGHT: f32 = 12.0;

impl RenderOnce for ColorPicker {
    fn render(self, _: &mut Window, _: &mut App) -> impl IntoElement {
        let (hue, sat, val) = self.hsv;
        let width = self.width;
        let (r, g, b) = hsv_to_rgb(hue, sat, val);
        let current = Rgba { r, g, b, a: 1.0 };
        let (pr, pg, pb) = hsv_to_rgb(hue, 1.0, 1.0);
        let pure_hue = Rgba { r: pr, g: pg, b: pb, a: 1.0 };
        let id = self.id.clone();
        let square_key = SharedString::from(format!("{id}-square"));
        let bar_key = SharedString::from(format!("{id}-bar"));
        let handler = self.on_change.clone();

        // `x`, `y` in window coordinates -> new hsv for a pad
        let apply = {
            let (square_key, bar_key) = (square_key.clone(), bar_key.clone());
            move |pad: Pad, position: gpui::Point<gpui::Pixels>, current: Hsv| -> Option<Hsv> {
                let key = if pad == Pad::Square { &square_key } else { &bar_key };
                let bounds = crate::anchor::bounds(key)?;
                let fx = ((f32::from(position.x) - f32::from(bounds.origin.x)) / f32::from(bounds.size.width).max(1.0)).clamp(0.0, 1.0);
                let fy = ((f32::from(position.y) - f32::from(bounds.origin.y)) / f32::from(bounds.size.height).max(1.0)).clamp(0.0, 1.0);
                Some(match pad {
                    Pad::Square => (current.0, fx, 1.0 - fy),
                    Pad::Bar => (fx * 360.0, current.1, current.2),
                })
            }
        };

        let hsv = self.hsv;
        let square = {
            let (apply, handler) = (apply.clone(), handler.clone());
            div()
                .id(ElementId::Name(square_key.clone()))
                .relative()
                .w_full()
                .h(px(SQUARE_HEIGHT))
                .rounded(px(8.0))
                .overflow_hidden()
                .cursor_crosshair()
                .child(crate::anchor::surface_probe(square_key.clone()))
                .child(div().absolute().inset_0().bg(gpui::linear_gradient(
                    90.0,
                    gpui::linear_color_stop(tw::white(), 0.0),
                    gpui::linear_color_stop(pure_hue, 1.0),
                )))
                .child(div().absolute().inset_0().bg(gpui::linear_gradient(
                    180.0,
                    gpui::linear_color_stop(gpui::hsla(0.0, 0.0, 0.0, 0.0), 0.0),
                    gpui::linear_color_stop(tw::black(), 1.0),
                )))
                .child(
                    div()
                        .absolute()
                        .left(gpui::relative(sat))
                        .top(gpui::relative(1.0 - val))
                        .size(px(0.0))
                        .child(
                            div()
                                .absolute()
                                .left(px(-7.0))
                                .top(px(-7.0))
                                .size(px(14.0))
                                .rounded_full()
                                .border_2()
                                .border_color(tw::white())
                                .bg(current)
                                .shadow(vec![gpui::BoxShadow {
                                    color: gpui::hsla(0.0, 0.0, 0.0, 0.5),
                                    offset: point(px(0.0), px(0.0)),
                                    blur_radius: px(3.0),
                                    spread_radius: px(0.0),
                                }]),
                        ),
                )
                .on_mouse_down(MouseButton::Left, move |event: &MouseDownEvent, window, cx| {
                    DRAG.with(|d| d.set(Some(Pad::Square)));
                    if let (Some(next), Some(handler)) = (apply(Pad::Square, event.position, hsv), handler.as_ref()) {
                        handler(next, window, cx);
                    }
                })
        };

        let stops = [0xff0000u32, 0xffff00, 0x00ff00, 0x00ffff, 0x0000ff, 0xff00ff, 0xff0000];
        let mut spectrum = div().flex().size_full();
        for pair in stops.windows(2) {
            spectrum = spectrum.child(div().flex_1().h_full().bg(gpui::linear_gradient(
                90.0,
                gpui::linear_color_stop(gpui::rgb(pair[0]), 0.0),
                gpui::linear_color_stop(gpui::rgb(pair[1]), 1.0),
            )));
        }
        let bar = {
            let (apply, handler) = (apply.clone(), handler.clone());
            div()
                .id(ElementId::Name(bar_key.clone()))
                .relative()
                .w_full()
                .h(px(BAR_HEIGHT))
                .rounded_full()
                .cursor_pointer()
                .child(crate::anchor::surface_probe(bar_key.clone()))
                .child(div().size_full().rounded_full().overflow_hidden().child(spectrum))
                .child(
                    div()
                        .absolute()
                        .left(gpui::relative(hue.rem_euclid(360.0) / 360.0))
                        .top(px(0.0))
                        .size(px(0.0))
                        .child(
                            div()
                                .absolute()
                                .left(px(-8.0))
                                .top(px(-2.0))
                                .size(px(16.0))
                                .rounded_full()
                                .border_2()
                                .border_color(tw::white())
                                .bg(pure_hue)
                                .shadow(vec![gpui::BoxShadow {
                                    color: gpui::hsla(0.0, 0.0, 0.0, 0.4),
                                    offset: point(px(0.0), px(1.0)),
                                    blur_radius: px(3.0),
                                    spread_radius: px(0.0),
                                }]),
                        ),
                )
                .on_mouse_down(MouseButton::Left, move |event: &MouseDownEvent, window, cx| {
                    DRAG.with(|d| d.set(Some(Pad::Bar)));
                    if let (Some(next), Some(handler)) = (apply(Pad::Bar, event.position, hsv), handler.as_ref()) {
                        handler(next, window, cx);
                    }
                })
        };

        // previous | new
        let preview = div()
            .flex_none()
            .w(px(56.0))
            .h(px(36.0))
            .flex()
            .rounded(px(8.0))
            .overflow_hidden()
            .border_1()
            .border_color(Theme::border_default())
            .child(div().flex_1().h_full().bg(self.previous.unwrap_or(current)))
            .child(div().flex_1().h_full().bg(current));

        let channel = |label: &'static str, value: f32| {
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .items_center()
                .gap(px(2.0))
                .py(px(6.0))
                .rounded(px(8.0))
                .bg(alpha(Theme::surface_inset(), 0.4))
                .border_1()
                .border_color(Theme::border_subtle())
                .child(
                    div()
                        .text_size(px(10.0))
                        .line_height(px(12.0))
                        .font(crate::theme::inter(FontWeight::MEDIUM))
                        .text_color(Theme::text_muted())
                        .child(label),
                )
                .child(
                    div()
                        .text_size(px(13.0))
                        .line_height(px(16.0))
                        .font(crate::theme::inter(FontWeight::MEDIUM))
                        .text_color(Theme::text_primary())
                        .child(SharedString::from(((value * 255.0).round() as u32).to_string())),
                )
        };

        let move_handler = handler.clone();
        let drag_apply = apply;
        div()
            .id(ElementId::Name(id))
            .w(px(width))
            .flex()
            .flex_col()
            .gap(px(12.0))
            .on_mouse_move(move |event: &MouseMoveEvent, window, cx| {
                let pad = DRAG.with(|d| d.get());
                if event.pressed_button != Some(MouseButton::Left) {
                    if pad.is_some() {
                        DRAG.with(|d| d.set(None));
                    }
                    return;
                }
                if let (Some(pad), Some(handler)) = (pad, move_handler.as_ref()) {
                    if let Some(next) = drag_apply(pad, event.position, hsv) {
                        handler(next, window, cx);
                    }
                }
            })
            .on_mouse_up(MouseButton::Left, |_: &MouseUpEvent, _, _| DRAG.with(|d| d.set(None)))
            .on_mouse_up_out(MouseButton::Left, |_: &MouseUpEvent, _, _| DRAG.with(|d| d.set(None)))
            .child(square)
            .child(bar)
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(10.0))
                    .child(preview)
                    .children(self.hex.map(|hex| div().flex_1().min_w_0().child(hex))),
            )
            .child(
                div()
                    .flex()
                    .gap(px(6.0))
                    .child(channel("R", r))
                    .child(channel("G", g))
                    .child(channel("B", b)),
            )
    }
}
