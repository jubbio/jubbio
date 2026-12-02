//! The chrome of `Input` (components/ui/input.tsx) and `Textarea` (components/ui/textarea.tsx).
//!
//! The kit does not own a text editor: the box takes the editor (the application's `TextInput`
//! entity) as its child and is told whether it has the focus.
//!
//! ```ignore
//! Input::new("name")
//!     .icon("icons/lucide-search.svg")
//!     .focused(self.name.read(cx).is_focused(window))
//!     .child(self.name.clone())
//! ```
use crate::style::StyledExt;
use crate::theme::{radius, text, Theme};
use crate::icon;
use gpui::{div, prelude::*, px, AnyElement, App, ElementId, IntoElement, MouseButton, MouseDownEvent, Window};
use std::rc::Rc;

type PressHandler = Rc<dyn Fn(&MouseDownEvent, &mut Window, &mut App)>;

/// `relative flex items-center gap-2 rounded-lg bg-surface-inset/30 px-3 h-12 w-full`,
/// `ring-1 ring-border-subtle`; focused: `bg-surface-inset/40 ring-2 ring-accent-primary/25
/// ring-offset-1 ring-offset-surface-raised`; disabled: `opacity-50`.
#[derive(IntoElement)]
pub struct Input {
    id: ElementId,
    icon: Option<&'static str>,
    right: Option<AnyElement>,
    focused: bool,
    invalid: bool,
    borderless: bool,
    multiline: bool,
    disabled: bool,
    height: f32,
    on_press: Option<PressHandler>,
    children: Vec<AnyElement>,
}

impl Input {
    pub fn new(id: impl Into<ElementId>) -> Self {
        Self {
            id: id.into(),
            icon: None,
            right: None,
            focused: false,
            invalid: false,
            borderless: false,
            multiline: false,
            disabled: false,
            height: 48.0,
            on_press: None,
            children: Vec::new(),
        }
    }

    /// `icon`: 16px, `text-text-muted`, before the editor.
    pub fn icon(mut self, path: &'static str) -> Self {
        self.icon = Some(path);
        self
    }

    /// `rightElement`
    pub fn right(mut self, element: impl IntoElement) -> Self {
        self.right = Some(element.into_any_element());
        self
    }

    pub fn focused(mut self, focused: bool) -> Self {
        self.focused = focused;
        self
    }

    pub fn invalid(mut self, invalid: bool) -> Self { self.invalid = invalid; self }

    /// Compound editors own their outer frame; keep the editor's layout without a second ring.
    pub fn borderless(mut self) -> Self { self.borderless = true; self }

    /// Let a multiline child fill the field vertically instead of measuring it as one line.
    pub fn multiline(mut self) -> Self { self.multiline = true; self }

    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    /// `h-12` unless the call site's `wrapperClassName` sets another height.
    pub fn height(mut self, height: f32) -> Self {
        self.height = height;
        self
    }

    /// A press anywhere in the box (to focus the editor).
    pub fn on_press(mut self, handler: impl Fn(&MouseDownEvent, &mut Window, &mut App) + 'static) -> Self {
        self.on_press = Some(Rc::new(handler));
        self
    }
}

impl ParentElement for Input {
    fn extend(&mut self, elements: impl IntoIterator<Item = AnyElement>) {
        self.children.extend(elements);
    }
}

impl Input {
    pub fn into_div(self) -> gpui::Stateful<gpui::Div> {
        let rings = if self.borderless { Vec::new() } else { crate::field_surface::field_rings(self.focused, self.invalid) };
        let press = self.on_press.filter(|_| !self.disabled);
        let background = crate::field_surface::field_background(self.focused, false);
        div()
            .id(self.id)
            .relative()
            .w_full()
            .h(px(self.height))
            .flex_none()
            .flex()
            .items_center()
            .gap(px(8.0))
            .px(px(12.0))
            .radius(radius::LG)
            .bg(background)
            .children(rings)
            .text_px(text::SM)
            .text_color(Theme::text_primary())
            .when(self.disabled, |b| b.opacity(0.5))
            .when(!self.disabled, |b| b.cursor_text())
            .when_some(press, |b, press| {
                b.on_mouse_down(MouseButton::Left, move |event, window, cx| press(event, window, cx))
            })
            .when(self.multiline, |b| b.items_start().py(px(14.0)))
            .when_some(self.icon, |b, path| b.child(icon(path, 16.0, Theme::text_muted())))
            .child(div().flex_1().min_w_0().when(self.multiline, |d| d.h_full().min_h_0()).children(self.children))
            .when_some(self.right, |b, right| b.child(div().flex_none().child(right)))
    }
}

impl RenderOnce for Input {
    fn render(self, _window: &mut Window, _cx: &mut App) -> impl IntoElement { self.into_div() }
}

/// `min-h-16 w-full rounded-md border border-input bg-transparent dark:bg-input/30 px-3 py-2 text-sm
/// shadow-xs`; focused: `border-ring ring-[3px] ring-ring/50`; invalid: `border-destructive
/// ring-destructive/20` (`/40` in the dark themes); disabled: `opacity-50`.
#[derive(IntoElement)]
pub struct Textarea {
    id: ElementId,
    focused: bool,
    invalid: bool,
    disabled: bool,
    on_press: Option<PressHandler>,
    children: Vec<AnyElement>,
}

impl Textarea {
    pub fn new(id: impl Into<ElementId>) -> Self {
        Self {
            id: id.into(),
            focused: false,
            invalid: false,
            disabled: false,
            on_press: None,
            children: Vec::new(),
        }
    }

    pub fn focused(mut self, focused: bool) -> Self {
        self.focused = focused;
        self
    }

    /// `aria-invalid`
    pub fn invalid(mut self, invalid: bool) -> Self {
        self.invalid = invalid;
        self
    }

    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    /// A press anywhere in the box (to focus the editor).
    pub fn on_press(mut self, handler: impl Fn(&MouseDownEvent, &mut Window, &mut App) + 'static) -> Self {
        self.on_press = Some(Rc::new(handler));
        self
    }
}

impl ParentElement for Textarea {
    fn extend(&mut self, elements: impl IntoIterator<Item = AnyElement>) {
        self.children.extend(elements);
    }
}

impl Textarea {
    pub fn into_div(self) -> gpui::Stateful<gpui::Div> {
        let press = self.on_press.filter(|_| !self.disabled);
        div()
            .id(self.id)
            .relative()
            .w_full()
            .min_h(px(64.0))
            .flex()
            .px(px(12.0))
            .py(px(10.0))
            .radius(radius::LG)
            .bg(crate::field_surface::field_background(self.focused, false))
            .children(crate::field_surface::field_rings(self.focused, self.invalid))
            .text_px(text::SM)
            .text_color(Theme::text_primary())
            .when(self.disabled, |b| b.opacity(0.5))
            .when(!self.disabled, |b| b.cursor_text())
            .when_some(press, |b, press| {
                b.on_mouse_down(MouseButton::Left, move |event, window, cx| press(event, window, cx))
            })
            .child(div().flex_1().min_w_0().children(self.children))
    }
}

impl RenderOnce for Textarea {
    fn render(self, _window: &mut Window, _cx: &mut App) -> impl IntoElement { self.into_div() }
}
