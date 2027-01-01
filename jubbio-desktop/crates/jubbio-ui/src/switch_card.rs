//! `SwitchCard`: the settings row of a title, a description and a [`Switch`]. The whole card toggles, not only
//! the switch; pressing anywhere on it stretches the switch's thumb the way pressing the switch does, so a click
//! reads as one. Every "title + description + switch" box in the app comes from here.
//!
//! ```ignore
//! SwitchCard::new("sounds", "Sounds", self.sounds)
//!     .description("Play a sound for new messages")
//!     .on_toggle(cx.listener(|this, _, _, cx| { this.sounds = !this.sounds; cx.notify(); }))
//! ```
use crate::raised::{raised_edge, raised_fill};
use crate::switch::{Switch, SwitchSize};
use crate::theme::{alpha, Theme};
use crate::icon;
use gpui::{div, prelude::*, px, App, ClickEvent, ElementId, IntoElement, MouseButton, Rgba, SharedString, Window};
use std::rc::Rc;

struct Leading {
    path: &'static str,
    ink: Rgba,
    tile: Rgba,
    size: f32,
}

#[derive(IntoElement)]
pub struct SwitchCard {
    id: ElementId,
    title: SharedString,
    description: Option<SharedString>,
    checked: bool,
    disabled: bool,
    framed: bool,
    roomy: bool,
    corners: (bool, bool),
    size: SwitchSize,
    leading: Option<Leading>,
    on_toggle: Option<Rc<dyn Fn(&ClickEvent, &mut Window, &mut App)>>,
}

impl SwitchCard {
    pub fn new(id: impl Into<ElementId>, title: impl Into<SharedString>, checked: bool) -> Self {
        Self {
            id: id.into(),
            title: title.into(),
            description: None,
            checked,
            disabled: false,
            framed: true,
            roomy: false,
            corners: (false, false),
            size: SwitchSize::Default,
            leading: None,
            on_toggle: None,
        }
    }

    pub fn description(mut self, description: impl Into<SharedString>) -> Self {
        self.description = Some(description.into());
        self
    }

    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    /// No border and fill of its own: a row inside a card that already has them (rows are divided by the parent).
    pub fn row(mut self) -> Self {
        self.framed = false;
        self
    }

    /// The larger row of the web's connection settings: 15px title, 13px description, the icon level with the title,
    /// and only the switch dimmed while disabled.
    pub fn roomy(mut self) -> Self {
        self.roomy = true;
        self
    }

    /// A row's top / bottom corners follow the 11px inner radius of the card around it, so its hover and press fill
    /// stays inside the rounded corners.
    pub fn corners(mut self, top: bool, bottom: bool) -> Self {
        self.corners = (top, bottom);
        self
    }

    pub fn switch_size(mut self, size: SwitchSize) -> Self {
        self.size = size;
        self
    }

    /// A 36px tile with an icon before the text (`ToggleRow`).
    pub fn icon(mut self, path: &'static str) -> Self {
        self.leading = Some(Leading { path, ink: Theme::text_secondary(), tile: alpha(Theme::surface_overlay(), 0.7), size: 36.0 });
        self
    }

    /// The same with its own ink and tile fill, `size` px square.
    pub fn icon_tile(mut self, path: &'static str, ink: Rgba, tile: Rgba, size: f32) -> Self {
        self.leading = Some(Leading { path, ink, tile, size });
        self
    }

    /// Called on a click anywhere on the card (or Enter/Space while it has the keyboard focus).
    pub fn on_toggle(mut self, handler: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static) -> Self {
        self.on_toggle = Some(Rc::new(handler));
        self
    }
}

impl RenderOnce for SwitchCard {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let press = window.use_keyed_state((self.id.clone(), "switch-card-press"), cx, |_, _| false);
        let pressed = *press.read(cx) && !self.disabled;
        let group = SharedString::from(format!("{}-switch-card", self.id));
        let handler = self.on_toggle.filter(|_| !self.disabled);
        let (down, up, outside, leave) = (press.clone(), press.clone(), press.clone(), press);
        let framed = self.framed;
        let roomy = self.roomy;
        let r = 12.0;
        let inner = if roomy { 13.0 } else { 11.0 };

        let text = div()
            .flex_1()
            .min_w_0()
            .flex()
            .flex_col()
            .child(
                div()
                    .text_size(px(if roomy { 15.0 } else { 14.0 }))
                    .line_height(px(if roomy { 22.5 } else { 20.0 }))
                    .font(crate::theme::inter(gpui::FontWeight::MEDIUM))
                    .text_color(if roomy { Theme::text_secondary() } else { Theme::text_primary() })
                    .child(self.title),
            )
            .children(self.description.map(|description| {
                div()
                    .when(roomy, |d| d.mt(px(2.0)))
                    .text_size(px(if roomy { 13.0 } else { 12.0 }))
                    .line_height(px(if roomy { 19.5 } else { 17.0 }))
                    .text_color(if roomy { Theme::text_tertiary() } else { Theme::text_muted() })
                    .child(description)
            }));

        div()
            .id(self.id.clone())
            .debug_selector(|| self.id.to_string())
            .press_scale(false)
            .group(group.clone())
            .relative()
            .w_full()
            .flex()
            .items_center()
            .gap(px(12.0))
            .px(px(16.0))
            .py(px(12.0))
            .when(framed, |d| d.rounded(px(r)).bg(alpha(Theme::surface_raised(), if pressed { 0.7 } else { 0.4 })))
            .when(self.corners.0, |d| d.rounded_t(px(inner)))
            .when(self.corners.1, |d| d.rounded_b(px(inner)))
            .when(!framed, |d| d.when(pressed, |d| d.bg(alpha(Theme::surface_overlay(), 0.7))))
            .when(!self.disabled, |d| {
                crate::focus::tabbable(d).cursor_pointer().hover(move |s| {
                    s.bg(if framed { alpha(Theme::surface_raised(), 0.6) } else { alpha(Theme::surface_overlay(), 0.5) })
                })
            })
            .when(self.disabled && !roomy, |d| d.opacity(0.5))
            .when(framed, |d| d.child(raised_fill(r)))
            .children(self.leading.map(|leading| {
                div()
                    .size(px(leading.size))
                    .flex_none()
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded(px(if leading.size >= 36.0 || roomy { 10.0 } else { 8.0 }))
                    .when(roomy, |mut d| {
                        d.style().align_self = Some(gpui::AlignSelf::FlexStart);
                        d.mt(px(2.0))
                    })
                    .bg(leading.tile)
                    .child(icon(leading.path, 16.0, leading.ink))
            }))
            .child(text)
            .child(div().flex_none().child(Switch::new((self.id.clone(), "switch"), self.checked).size(self.size).disabled(self.disabled).pressed(pressed)))
            .when(framed, |d| d.child(raised_edge(r).hover_group(group)))
            .on_mouse_down(MouseButton::Left, move |_, window, cx| {
                down.update(cx, |pressed, cx| { *pressed = true; cx.notify(); });
                window.refresh();
            })
            .on_mouse_up(MouseButton::Left, move |_, window, cx| {
                up.update(cx, |pressed, cx| { *pressed = false; cx.notify(); });
                window.refresh();
            })
            .on_mouse_up_out(MouseButton::Left, move |_, window, cx| {
                if *outside.read(cx) {
                    outside.update(cx, |pressed, cx| { *pressed = false; cx.notify(); });
                    window.refresh();
                }
            })
            .on_hover(move |hovered, window, cx| {
                if !hovered && *leave.read(cx) {
                    leave.update(cx, |pressed, cx| { *pressed = false; cx.notify(); });
                    window.refresh();
                }
            })
            .when_some(handler, |d, handler| d.on_click(move |e, w, c| handler(e, w, c)))
    }
}
