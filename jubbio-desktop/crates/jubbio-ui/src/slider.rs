//! `Slider` (components/ui/slider.tsx), single thumb: track `h-1.5 rounded-full bg-primary/20`, range
//! `bg-primary`, thumb `h-4 w-4 rounded-full border border-primary/50 bg-background shadow`;
//! Disabled dims only the track/range; the solid thumb keeps the track underneath hidden.
//! Like Radix, the thumb stays inside the track's ends.
//!
//! ```ignore
//! Slider::new("volume", self.volume).range(0.0, 100.0).step(1.0).on_change(cx.listener(
//!     |this, value: &f32, _, cx| {
//!         this.volume = *value;
//!         cx.notify();
//!     },
//! ))
//! ```
use crate::theme::{alpha, Theme};
use gpui::{
    canvas, div, prelude::*, px, relative, App, Bounds, DispatchPhase, ElementId, IntoElement, MouseButton,
    MouseMoveEvent, MouseUpEvent, Pixels, Window,
};
use std::rc::Rc;

const THUMB: f32 = 16.0;
const TRACK: f32 = 6.0;

#[derive(IntoElement)]
pub struct Slider {
    id: ElementId,
    value: f32,
    min: f32,
    max: f32,
    step: Option<f32>,
    disabled: bool,
    rainbow: Option<Vec<gpui::Rgba>>,
    on_change: Option<Rc<dyn Fn(&f32, &mut Window, &mut App)>>,
}

/// What the component keeps between frames: where it was painted and whether the thumb is held.
#[derive(Default)]
struct SliderState {
    bounds: Bounds<Pixels>,
    dragging: bool,
}

impl Slider {
    /// A slider over `0.0..=100.0` (Radix's default range) showing `value`.
    pub fn new(id: impl Into<ElementId>, value: f32) -> Self {
        Self {
            id: id.into(),
            value,
            min: 0.0,
            max: 100.0,
            step: None,
            disabled: false,
            rainbow: None,
            on_change: None,
        }
    }

    /// A multi-colour track (`h-3`, 20px white thumb) for hue pickers: the stops are blended left to right.
    pub fn rainbow(mut self, stops: Vec<gpui::Rgba>) -> Self {
        self.rainbow = Some(stops).filter(|stops| stops.len() >= 2);
        self
    }

    /// `min` / `max`
    pub fn range(mut self, min: f32, max: f32) -> Self {
        self.min = min;
        self.max = max;
        self
    }

    /// `step`: values snap to `min + n * step`.
    pub fn step(mut self, step: f32) -> Self {
        self.step = Some(step).filter(|step| *step > 0.0);
        self
    }

    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    /// `onValueChange`: called with the new value while the thumb moves.
    pub fn on_change(mut self, handler: impl Fn(&f32, &mut Window, &mut App) + 'static) -> Self {
        self.on_change = Some(Rc::new(handler));
        self
    }
}

#[derive(Clone, Copy)]
struct Scale {
    min: f32,
    max: f32,
    step: Option<f32>,
    thumb: f32,
}

impl Scale {
    /// The value under the pointer at window x, for a slider painted at `bounds`.
    fn value_at(self, x: Pixels, bounds: Bounds<Pixels>) -> f32 {
        let travel = (f32::from(bounds.size.width) - self.thumb).max(1.0);
        let t = ((f32::from(x) - f32::from(bounds.left()) - self.thumb / 2.0) / travel).clamp(0.0, 1.0);
        let mut value = self.min + t * (self.max - self.min);
        if let Some(step) = self.step {
            value = self.min + ((value - self.min) / step).round() * step;
        }
        value.clamp(self.min.min(self.max), self.max.max(self.min))
    }
}

impl RenderOnce for Slider {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let state = window.use_keyed_state(self.id.clone(), cx, |_, _| SliderState::default());
        let rainbow = self.rainbow.is_some();
        let thumb = if rainbow { 20.0 } else { THUMB };
        let scale = Scale {
            min: self.min,
            max: self.max,
            step: self.step,
            thumb,
        };
        let span = self.max - self.min;
        let fraction = if span.abs() > f32::EPSILON {
            ((self.value - self.min) / span).clamp(0.0, 1.0)
        } else {
            0.0
        };
        let current = self.value;
        let handler = self.on_change.filter(|_| !self.disabled);
        let (press_state, press_handler) = (state.clone(), handler.clone());
        let (probe_state, drag_state, drag_handler) = (state.clone(), state.clone(), handler);

        div()
            .id(self.id)
            .relative()
            .w_full()
            .h(px(thumb))
            .flex()
            .items_center()
            .when(!self.disabled, |s| s.cursor_pointer())
            .when_some(press_handler, |s, handler| {
                s.on_mouse_down(MouseButton::Left, move |event, window, cx| {
                    let bounds = press_state.read(cx).bounds;
                    press_state.update(cx, |state, cx| {
                        state.dragging = true;
                        cx.notify();
                    });
                    let value = scale.value_at(event.position.x, bounds);
                    if value != current {
                        handler(&value, window, cx);
                    }
                    cx.stop_propagation();
                })
            })
            // track + range
            .child(match self.rainbow.clone() {
                Some(stops) => div()
                    .relative()
                    .w_full()
                    .h(px(12.0))
                    .when(self.disabled, |s| s.opacity(0.5))
                    .rounded_full()
                    .overflow_hidden()
                    .flex()
                    .children(stops.windows(2).map(|pair| {
                        div().flex_1().h_full().bg(gpui::linear_gradient(
                            90.0,
                            gpui::linear_color_stop(pair[0], 0.0),
                            gpui::linear_color_stop(pair[1], 1.0),
                        ))
                    }))
                    .into_any_element(),
                None => div()
                    .relative()
                    .w_full()
                    .h(px(TRACK))
                    .when(self.disabled, |s| s.opacity(0.5))
                    .rounded_full()
                    .overflow_hidden()
                    .bg(alpha(Theme::primary(), 0.2))
                    .child(
                        div()
                            .absolute()
                            .top_0()
                            .left_0()
                            .h_full()
                            .w(px(thumb / 2.0))
                            .bg(Theme::primary()),
                    )
                    .child(
                        div()
                            .absolute()
                            .top_0()
                            .left(px(thumb / 2.0))
                            .right(px(thumb / 2.0))
                            .h_full()
                            .child(div().h_full().w(relative(fraction)).bg(Theme::primary())),
                    )
                    .into_any_element(),
            })
            // thumb: a zero-width marker at the value, the 16px circle centred on it
            .child(
                div()
                    .absolute()
                    .top_0()
                    .left(px(thumb / 2.0))
                    .right(px(thumb / 2.0))
                    .h_full()
                    .child(
                        div().relative().h_full().w(relative(fraction)).child(
                            div()
                                .absolute()
                                .top_0()
                                .right(px(-thumb / 2.0))
                                .size(px(thumb))
                                .rounded_full()
                                .when(rainbow, |t| t.border_2().border_color(alpha(crate::theme::tw::white(), 0.5)).bg(gpui::white()))
                                .when(!rainbow, |t| t.border_1().border_color(alpha(Theme::primary(), 0.5)).bg(Theme::background()))
                                .shadow_sm(),
                        ),
                    ),
            )
            // records where the slider is, and follows the pointer while the thumb is held
            .child(
                canvas(
                    move |bounds, _, cx| {
                        probe_state.update(cx, |state, _| state.bounds = bounds);
                        bounds
                    },
                    move |_, bounds, window, cx| {
                        if !drag_state.read(cx).dragging {
                            return;
                        }
                        let Some(handler) = drag_handler else { return };
                        let move_state = drag_state.clone();
                        window.on_mouse_event(move |event: &MouseMoveEvent, phase, window, cx| {
                            if phase != DispatchPhase::Capture {
                                return;
                            }
                            if event.pressed_button != Some(MouseButton::Left) {
                                move_state.update(cx, |state, cx| {
                                    state.dragging = false;
                                    cx.notify();
                                });
                                return;
                            }
                            let value = scale.value_at(event.position.x, bounds);
                            if value != current {
                                handler(&value, window, cx);
                            }
                            cx.stop_propagation();
                        });
                        window.on_mouse_event(move |event: &MouseUpEvent, phase, _, cx| {
                            if phase == DispatchPhase::Capture && event.button == MouseButton::Left {
                                drag_state.update(cx, |state, cx| {
                                    state.dragging = false;
                                    cx.notify();
                                });
                            }
                        });
                    },
                )
                .absolute()
                .inset_0(),
            )
    }
}
