//! `Switch` (components/ui/switch.tsx): the iOS style switch. `default` is 51x31 with a 27px thumb,
//! `sm` is 38x22 with an 18px thumb; checked: `bg-emerald-500`, otherwise `bg-surface-inset`;
//! disabled: `opacity-50`. Press stretches the thumb, keeping its outer edge anchored.
//!
//! ```ignore
//! Switch::new("sounds", self.sounds).on_toggle(cx.listener(|this, _, _, cx| {
//!     this.sounds = !this.sounds;
//!     cx.notify();
//! }))
//! ```
use crate::theme::{mix, tw, Theme};
use gpui::{div, prelude::*, px, App, ClickEvent, ElementId, IntoElement, MouseButton, Window};
use std::{rc::Rc, time::{Duration, Instant}};

const TRANSITION: Duration = Duration::from_millis(200);

struct Motion {
    pressed: bool,
    from: [f32; 3], // thumb width, left offset, checked colour fraction
    to: [f32; 3],
    since: Option<Instant>,
}

impl Motion {
    fn sample(&self, now: Instant) -> ([f32; 3], bool) {
        let Some(since) = self.since else { return (self.to, false) };
        let progress = (now.duration_since(since).as_secs_f32() / TRANSITION.as_secs_f32()).min(1.0);
        let eased = gpui::ease_in_out(progress);
        (std::array::from_fn(|i| self.from[i] + (self.to[i] - self.from[i]) * eased), progress < 1.0)
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Default)]
pub enum SwitchSize {
    /// `h-[31px] w-[51px]`
    #[default]
    Default,
    /// `h-[22px] w-[38px]`
    Sm,
}

#[derive(IntoElement)]
pub struct Switch {
    id: ElementId,
    checked: bool,
    size: SwitchSize,
    disabled: bool,
    /// `Some`: a parent (a [`crate::SwitchCard`]) owns the click and the press; this switch only draws.
    pressed: Option<bool>,
    on_toggle: Option<Rc<dyn Fn(&ClickEvent, &mut Window, &mut App)>>,
}

/// The name this component had before it gained `size`.
pub type IosSwitch = Switch;

impl Switch {
    pub fn new(id: impl Into<ElementId>, checked: bool) -> Self {
        Self {
            id: id.into(),
            checked,
            size: SwitchSize::Default,
            disabled: false,
            pressed: None,
            on_toggle: None,
        }
    }

    pub fn size(mut self, size: SwitchSize) -> Self {
        self.size = size;
        self
    }

    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    /// The press state comes from the parent that handles the click; the switch then has no mouse handling or
    /// focus stop of its own.
    pub fn pressed(mut self, pressed: bool) -> Self {
        self.pressed = Some(pressed);
        self
    }

    /// Called on a click; the view flips its own value.
    pub fn on_toggle(mut self, handler: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static) -> Self {
        self.on_toggle = Some(Rc::new(handler));
        self
    }
}

impl RenderOnce for Switch {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let handler = self.on_toggle.filter(|_| !self.disabled);
        // (width, height, thumb, thumb x when checked)
        let (width, height, thumb, on_x) = match self.size {
            SwitchSize::Default => (51.0, 31.0, 27.0, 22.0),
            SwitchSize::Sm => (38.0, 22.0, 18.0, 18.0),
        };
        let checked = self.checked;
        let initial = [thumb, if checked { on_x } else { 2.0 }, if checked { 1.0 } else { 0.0 }];
        let state = window.use_keyed_state((self.id.clone(), "switch-motion"), cx, |_, _| Motion {
            pressed: false, from: initial, to: initial, since: None,
        });
        let ((thumb_width, left, colour), animating) = state.update(cx, |motion, _| {
            if let Some(pressed) = self.pressed { motion.pressed = pressed && !self.disabled; }
            else if self.disabled || !window.is_window_active() { motion.pressed = false; }
            let stretch = if motion.pressed { if thumb == 27.0 { 6.0 } else { 4.0 } } else { 0.0 };
            let target = [thumb + stretch, if checked { on_x - stretch } else { 2.0 }, if checked { 1.0 } else { 0.0 }];
            let now = Instant::now();
            if target != motion.to {
                motion.from = motion.sample(now).0;
                motion.to = target;
                motion.since = Some(now);
            }
            let (value, animating) = motion.sample(now);
            if !animating { motion.since = None; }
            ((value[0], value[1], value[2]), animating)
        });
        if animating { window.request_animation_frame(); }
        let down = state.clone();
        let up = state.clone();
        let outside = state.clone();
        let disabled = self.disabled;
        let controlled = self.pressed.is_some();
        div()
            .id(self.id)
            .press_scale(false)
            .when(!self.disabled && !controlled, |d| crate::focus::tabbable(d))
            .relative()
            .w(px(width))
            .h(px(height))
            .flex_none()
            .rounded(px(height / 2.0))
            .bg(mix(Theme::surface_inset(), tw::emerald_500(), colour))
            .when(self.disabled, |d| d.opacity(0.5))
            .when(!self.disabled, |d| d.cursor_pointer())
            .on_mouse_down(MouseButton::Left, move |_, window, cx| {
                if disabled || controlled { return; }
                down.update(cx, |motion, cx| { motion.pressed = true; cx.notify(); });
                window.refresh();
            })
            .on_mouse_up(MouseButton::Left, move |_, window, cx| {
                if controlled { return; }
                up.update(cx, |motion, cx| { motion.pressed = false; cx.notify(); });
                window.refresh();
            })
            .on_mouse_up_out(MouseButton::Left, move |_, window, cx| {
                if !controlled && outside.read(cx).pressed {
                    outside.update(cx, |motion, cx| { motion.pressed = false; cx.notify(); });
                    window.refresh();
                }
            })
            .on_hover(move |hovered, window, cx| {
                if !controlled && !hovered && state.read(cx).pressed {
                    state.update(cx, |motion, cx| { motion.pressed = false; cx.notify(); });
                    window.refresh();
                }
            })
            .when_some(handler, |d, handler| d.on_click(move |e, w, c| handler(e, w, c)))
            .child(
                div()
                    .absolute()
                    .top(px(2.0))
                    .left(px(left))
                    .w(px(thumb_width))
                    .h(px(thumb))
                    .rounded_full()
                    .bg(tw::white())
                    .shadow_sm(),
            )
    }
}
