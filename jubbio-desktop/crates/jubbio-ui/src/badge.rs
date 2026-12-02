//! `Badge` (components/ui/badge.tsx): `rounded-md border px-2 py-0.5 text-xs font-medium gap-1`,
//! icons 12px.
//!
//! ```ignore
//! Badge::new("New")
//! Badge::new("Beta").variant(BadgeVariant::Outline).icon("icons/lucide-info.svg")
//! ```
use crate::style::StyledExt;
use crate::theme::{alpha, radius, text, Theme};
use crate::icon;
use gpui::{div, prelude::*, px, App, IntoElement, SharedString, Window};

#[derive(Clone, Copy, PartialEq, Eq, Default)]
pub enum BadgeVariant {
    /// `border-transparent bg-primary text-primary-foreground`
    #[default]
    Default,
    /// `border-transparent bg-secondary text-secondary-foreground`
    Secondary,
    /// `border-transparent bg-destructive text-text-primary dark:bg-destructive/60`
    Destructive,
    /// `text-foreground` on the default border
    Outline,
}

#[derive(IntoElement)]
pub struct Badge {
    label: SharedString,
    variant: BadgeVariant,
    icon: Option<&'static str>,
}

impl Badge {
    pub fn new(label: impl Into<SharedString>) -> Self {
        Self {
            label: label.into(),
            variant: BadgeVariant::Default,
            icon: None,
        }
    }

    pub fn variant(mut self, variant: BadgeVariant) -> Self {
        self.variant = variant;
        self
    }

    pub fn icon(mut self, path: &'static str) -> Self {
        self.icon = Some(path);
        self
    }
}

impl RenderOnce for Badge {
    fn render(self, _window: &mut Window, _cx: &mut App) -> impl IntoElement {
        let transparent = alpha(Theme::border_default(), 0.0);
        let (bg, ink, border) = match self.variant {
            BadgeVariant::Default => (Some(Theme::primary()), Theme::primary_foreground(), transparent),
            BadgeVariant::Secondary => (Some(Theme::secondary()), Theme::secondary_foreground(), transparent),
            BadgeVariant::Destructive => (
                Some(alpha(Theme::destructive(), if Theme::is_dark() { 0.6 } else { 1.0 })),
                Theme::text_primary(),
                transparent,
            ),
            BadgeVariant::Outline => (None, Theme::foreground(), Theme::border_default()),
        };
        div()
            .flex_none()
            .flex()
            .items_center()
            .justify_center()
            .gap(px(4.0))
            .px(px(8.0))
            .py(px(2.0))
            .radius(radius::MD)
            .border_1()
            .border_color(border)
            .when_some(bg, |b, bg| b.bg(bg))
            .text_px(text::XS)
            .line_height(px(16.0))
            .medium()
            .whitespace_nowrap()
            .text_color(ink)
            .overflow_hidden()
            .when_some(self.icon, |b, path| b.child(icon(path, 12.0, ink)))
            .child(self.label)
    }
}
