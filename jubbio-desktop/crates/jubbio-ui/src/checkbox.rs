//! `Checkbox` (components/ui/checkbox.tsx): `size-4 rounded-[4px] border border-input shadow-xs`,
//! `dark:bg-input/30`; checked: `bg-primary border-primary text-primary-foreground` with a 14px
//! check; disabled: `opacity-50`.
//!
//! ```ignore
//! Checkbox::new("agree", self.agree).on_change(cx.listener(|this, on: &bool, _, cx| {
//!     this.agree = *on;
//!     cx.notify();
//! }))
//! ```
use crate::icon;
use crate::style::{shadow_xs, StyledExt};
use crate::theme::{alpha, Theme};
use gpui::{div, prelude::*, px, App, ElementId, IntoElement, Window};
use std::rc::Rc;

#[derive(IntoElement)]
pub struct Checkbox {
    id: ElementId,
    checked: bool,
    disabled: bool,
    accent: bool,
    on_change: Option<Rc<dyn Fn(&bool, &mut Window, &mut App)>>,
}

impl Checkbox {
    pub fn new(id: impl Into<ElementId>, checked: bool) -> Self {
        Self {
            id: id.into(),
            checked,
            disabled: false,
            accent: false,
            on_change: None,
        }
    }

    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    /// The settings forms' colours: `border-border-strong`, checked `bg-accent-primary text-text-on-accent`.
    pub fn accent(mut self) -> Self {
        self.accent = true;
        self
    }

    /// `onCheckedChange`: called with the new value.
    pub fn on_change(mut self, handler: impl Fn(&bool, &mut Window, &mut App) + 'static) -> Self {
        self.on_change = Some(Rc::new(handler));
        self
    }
}

impl RenderOnce for Checkbox {
    fn render(self, _window: &mut Window, _cx: &mut App) -> impl IntoElement {
        let checked = self.checked;
        let handler = self.on_change.filter(|_| !self.disabled);
        let (fill, edge, ink) = if self.accent {
            (Theme::accent_primary(), Theme::border_strong(), Theme::text_on_accent())
        } else {
            (Theme::primary(), Theme::input(), Theme::primary_foreground())
        };
        div()
            .id(self.id)
            .when(!self.disabled, |b| crate::focus::tabbable(b))
            .flex_none()
            .size(px(16.0))
            .flex()
            .items_center()
            .justify_center()
            .radius(4.0)
            .border_1()
            .shadow(shadow_xs())
            .map(|b| {
                if checked {
                    b.bg(fill).border_color(fill)
                } else {
                    b.border_color(edge)
                        .when(Theme::is_dark(), |b| b.bg(alpha(Theme::input(), 0.3)))
                }
            })
            .when(self.disabled, |b| b.opacity(0.5))
            .when(!self.disabled, |b| b.cursor_pointer())
            .when_some(handler, |b, handler| {
                b.on_click(move |_, window, cx| handler(&!checked, window, cx))
            })
            .when(checked, |b| {
                b.child(icon("icons/lucide-check.svg", 14.0, ink))
            })
    }
}
