//! `Button` and `IconButton` (components/ui/button.tsx).
//!
//! Base: `inline-flex items-center justify-center gap-2 rounded-md text-sm font-medium`, icons 16px,
//! `disabled:opacity-50`. Variants and sizes carry the names of `buttonVariants`.
//!
//! ```ignore
//! Button::new("save", "Save").on_click(cx.listener(|this, _, _, cx| this.save(cx)))
//! Button::new("more", "More").variant(ButtonVariant::Outline).size(ButtonSize::Sm).icon("icons/lucide-plus.svg")
//! Button::icon_only("close", "icons/lucide-x.svg").variant(ButtonVariant::Ghost)
//! IconButton::new("pin", "icons/lucide-bookmark.svg").tooltip("Pin")
//! ```
use crate::style::{shadow_xs, StyledExt};
use crate::theme::{alpha, radius, text, Theme};
use crate::{icon, Side, SimpleTooltip};
use gpui::{div, prelude::*, px, App, ClickEvent, ElementId, IntoElement, Rgba, SharedString, Window};
use std::rc::Rc;

type ClickHandler = Rc<dyn Fn(&ClickEvent, &mut Window, &mut App)>;

#[derive(Clone, Copy, PartialEq, Eq, Default)]
pub enum ButtonVariant {
    /// `bg-primary text-primary-foreground hover:bg-primary/90`
    #[default]
    Default,
    /// `bg-destructive text-text-primary hover:bg-destructive/90 dark:bg-destructive/60`
    Destructive,
    /// `border bg-background hover:bg-accent`; dark: `bg-input/30 border-input hover:bg-input/50`
    Outline,
    /// `bg-secondary text-secondary-foreground hover:bg-secondary/80`
    Secondary,
    /// `hover:bg-accent hover:text-accent-foreground dark:hover:bg-accent/50`
    Ghost,
    /// `text-primary underline-offset-4 hover:underline`
    Link,
}

#[derive(Clone, Copy, PartialEq, Eq, Default)]
pub enum ButtonSize {
    /// `h-9 px-4`, `px-3` with an icon
    #[default]
    Default,
    /// `h-8 gap-1.5 px-3`, `px-2.5` with an icon
    Sm,
    /// `h-10 px-6`, `px-4` with an icon
    Lg,
    /// `size-9`
    Icon,
}

#[derive(IntoElement)]
pub struct Button {
    id: ElementId,
    label: Option<SharedString>,
    variant: ButtonVariant,
    size: ButtonSize,
    icon: Option<&'static str>,
    icon_right: Option<&'static str>,
    disabled: bool,
    full_width: bool,
    raised: bool,
    on_click: Option<ClickHandler>,
}

impl Button {
    /// Button slot for app-specific content (navigation rows, reaction/toolbars and themed actions).
    /// Deliberately has no hover style: callers may supply one without registering it twice.
    /// Standard actions should use `Button::new` and a named variant instead.
    pub fn frame(id: impl Into<ElementId>) -> gpui::Stateful<gpui::Div> {
        div().id(id).flex().items_center().justify_center()
    }

    pub fn new(id: impl Into<ElementId>, label: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            label: Some(label.into()),
            variant: ButtonVariant::Default,
            size: ButtonSize::Default,
            icon: None,
            icon_right: None,
            disabled: false,
            full_width: false,
            raised: true,
            on_click: None,
        }
    }

    /// Draws the plain shadcn look even on dark themes (no raised edge).
    pub fn flat(mut self) -> Self {
        self.raised = false;
        self
    }

    /// The raised look (on by default, dark themes only; see [`Self::flat`]): outline and secondary buttons get a white gradient and the raised edge instead of their border
    /// and shadow, and a ghost button gets them while hovered.
    pub fn raised(mut self) -> Self {
        self.raised = true;
        self
    }

    /// `size="icon"`: a square button holding only an icon.
    pub fn icon_only(id: impl Into<ElementId>, path: &'static str) -> Self {
        let mut button = Self::new(id, "");
        button.label = None;
        button.icon = Some(path);
        button.size = ButtonSize::Icon;
        button
    }

    pub fn variant(mut self, variant: ButtonVariant) -> Self {
        self.variant = variant;
        self
    }

    pub fn size(mut self, size: ButtonSize) -> Self {
        self.size = size;
        self
    }

    /// An icon before the label.
    pub fn icon(mut self, path: &'static str) -> Self {
        self.icon = Some(path);
        self
    }

    /// An icon after the label.
    pub fn icon_right(mut self, path: &'static str) -> Self {
        self.icon_right = Some(path);
        self
    }

    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    /// `w-full`
    pub fn full_width(mut self) -> Self {
        self.full_width = true;
        self
    }

    pub fn on_click(mut self, handler: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static) -> Self {
        self.on_click = Some(Rc::new(handler));
        self
    }
}

struct Look {
    bg: Option<Rgba>,
    hover_bg: Option<Rgba>,
    ink: Rgba,
    hover_ink: Rgba,
    border: Option<Rgba>,
    shadow: bool,
}

fn look(variant: ButtonVariant) -> Look {
    let dark = Theme::is_dark();
    match variant {
        ButtonVariant::Default => Look {
            bg: Some(Theme::primary()),
            hover_bg: Some(alpha(Theme::primary(), 0.9)),
            ink: Theme::primary_foreground(),
            hover_ink: Theme::primary_foreground(),
            border: None,
            shadow: true,
        },
        ButtonVariant::Destructive => Look {
            bg: Some(alpha(Theme::destructive(), if dark { 0.6 } else { 1.0 })),
            hover_bg: Some(alpha(Theme::destructive(), 0.9)),
            ink: Theme::text_primary(),
            hover_ink: Theme::text_primary(),
            border: None,
            shadow: true,
        },
        ButtonVariant::Outline => Look {
            bg: Some(if dark { alpha(Theme::input(), 0.3) } else { Theme::background() }),
            hover_bg: Some(if dark { alpha(Theme::input(), 0.5) } else { Theme::accent() }),
            ink: Theme::text_primary(),
            hover_ink: Theme::accent_foreground(),
            border: Some(if dark { Theme::input() } else { Theme::border_default() }),
            shadow: true,
        },
        ButtonVariant::Secondary => Look {
            bg: Some(Theme::secondary()),
            hover_bg: Some(alpha(Theme::secondary(), 0.8)),
            ink: Theme::secondary_foreground(),
            hover_ink: Theme::secondary_foreground(),
            border: None,
            shadow: true,
        },
        ButtonVariant::Ghost => Look {
            bg: None,
            hover_bg: Some(alpha(Theme::accent(), if dark { 0.5 } else { 1.0 })),
            ink: Theme::text_primary(),
            hover_ink: Theme::accent_foreground(),
            border: None,
            shadow: false,
        },
        ButtonVariant::Link => Look {
            bg: None,
            hover_bg: None,
            ink: Theme::primary(),
            hover_ink: Theme::primary(),
            border: None,
            shadow: false,
        },
    }
}

impl Button {
    /// The shared control with GPUI's event/layout decorators available to specialized toolbars.
    pub fn into_div(self) -> gpui::Stateful<gpui::Div> {
        let look = look(self.variant);
        let has_icon = self.icon.is_some() || self.icon_right.is_some();
        let (height, pad_x, gap) = match self.size {
            ButtonSize::Default => (36.0, if has_icon { 12.0 } else { 16.0 }, 8.0),
            ButtonSize::Sm => (32.0, if has_icon { 10.0 } else { 12.0 }, 6.0),
            ButtonSize::Lg => (40.0, if has_icon { 16.0 } else { 24.0 }, 8.0),
            ButtonSize::Icon => (36.0, 0.0, 8.0),
        };
        let group: SharedString = format!("button-{:?}", self.id).into();
        let (ink, hover_ink) = (look.ink, look.hover_ink);
        let glyph = |path: &'static str| {
            let group = group.clone();
            icon(path, 16.0, ink).group_hover(group, move |s| s.text_color(hover_ink))
        };
        let handler = self.on_click.filter(|_| !self.disabled);

        let clickable = handler.is_some();
        let raised = self.raised && Theme::is_dark();
        let raised_fill = raised && matches!(self.variant, ButtonVariant::Outline | ButtonVariant::Secondary);
        let raised_ghost = raised && self.variant == ButtonVariant::Ghost;
        let radius_px = radius::MD;
        Self::frame(self.id)
            .group(group.clone())
            .relative()
            .flex_none()
            .h(px(height))
            .when(self.size == ButtonSize::Icon, |b| b.w(px(height)))
            .when(self.full_width, |b| b.w_full())
            .px(px(pad_x))
            .flex()
            .items_center()
            .justify_center()
            .gap(px(gap))
            .radius(radius::MD)
            .text_px(text::SM)
            .medium()
            .whitespace_nowrap()
            .text_color(ink)
            .when(raised_fill, |b| b.bg(crate::raised::raised_active_bg()))
            .when(!raised_fill, |b| b.when_some(look.bg, |b, bg| b.bg(bg)))
            .when(!raised_fill, |b| b.when_some(look.border, |b, border| b.border_1().border_color(border)))
            .when(look.shadow && !raised_fill, |b| b.shadow(shadow_xs()))
            .when(self.disabled, |b| b.opacity(0.5))
            .when(!self.disabled, |b| {
                b.cursor_pointer().hover(|s| {
                    let s = s.text_color(hover_ink);
                    let s = if self.variant == ButtonVariant::Link { s.underline() } else { s };
                    if raised_fill {
                        s.bg(crate::raised::raised_hover_bg())
                    } else if raised_ghost {
                        s.bg(crate::raised::raised_ghost_hover_bg())
                    } else {
                        match look.hover_bg {
                            Some(bg) => s.bg(bg),
                            None => s,
                        }
                    }
                })
            })
            .when_some(handler, |b, handler| {
                b.on_click(move |event, window, cx| handler(event, window, cx))
            })
            .when(clickable, |b| crate::focus::tabbable(b))
            .when(clickable, |b| b.child(crate::anchor::trigger_probe()))
            .when_some(self.icon, |b, path| b.child(glyph(path)))
            .when_some(self.label, |b, label| b.child(label))
            .when_some(self.icon_right, |b, path| b.child(glyph(path)))
            .when(raised_fill, |b| b.child(crate::raised::raised_edge(radius_px).active()))
            .when(raised_ghost, |b| b.child(crate::raised::raised_edge(radius_px).ghost().hover_group(group.clone())))
    }
}

impl RenderOnce for Button {
    fn render(self, _window: &mut Window, _cx: &mut App) -> impl IntoElement { self.into_div() }
}

/// `IconButton`: the compact button of headers and toolbars.
/// `size-8 rounded-lg text-text-primary/80 hover:text-text-primary hover:bg-surface-overlay/50`;
/// disabled: `opacity-40`. The tooltip opens below by default, like the web.
#[derive(IntoElement)]
pub struct IconButton {
    id: ElementId,
    icon: &'static str,
    icon_size: f32,
    tooltip: Option<SharedString>,
    side: Side,
    disabled: bool,
    on_click: Option<ClickHandler>,
}

impl IconButton {
    pub fn new(id: impl Into<ElementId>, icon: &'static str) -> Self {
        Self {
            id: id.into(),
            icon,
            icon_size: 16.0,
            tooltip: None,
            side: Side::Bottom,
            disabled: false,
            on_click: None,
        }
    }

    /// The icon is 16px unless the call site's class says otherwise.
    pub fn icon_size(mut self, size: f32) -> Self {
        self.icon_size = size;
        self
    }

    pub fn tooltip(mut self, label: impl Into<SharedString>) -> Self {
        self.tooltip = Some(label.into());
        self
    }

    /// `tooltipSide`
    pub fn tooltip_side(mut self, side: Side) -> Self {
        self.side = side;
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

impl IconButton {
    pub fn into_div(self) -> gpui::Stateful<gpui::Div> {
        let group: SharedString = format!("icon-button-{:?}", self.id).into();
        let tooltip_key: SharedString = format!("icon-button-tip-{:?}", self.id).into();
        let disabled = self.disabled;
        let handler = self.on_click.filter(|_| !disabled);
        let handler_present = handler.is_some();
        let rest = alpha(Theme::text_primary(), 0.8);
        let glyph = icon(self.icon, self.icon_size, rest);

        Button::frame(self.id)
            .group(group.clone())
            .relative()
            .flex_none()
            .size(px(32.0))
            .flex()
            .items_center()
            .justify_center()
            .radius(radius::LG)
            .when(disabled, |b| b.opacity(0.4))
            .when(!disabled, |b| {
                b.cursor_pointer()
                    .hover(|s| s.bg(alpha(Theme::surface_overlay(), 0.5)))
            })
            .when_some(self.tooltip, |b, label| b.simple_tooltip_at(tooltip_key, [label], self.side))
            .when_some(handler, |b, handler| {
                b.on_click(move |event, window, cx| handler(event, window, cx))
            })
            .when(handler_present, |b| crate::focus::tabbable(b))
            .when(handler_present, |b| b.child(crate::anchor::trigger_probe()))
            .child(if disabled {
                glyph
            } else {
                glyph.group_hover(group, |s| s.text_color(Theme::text_primary()))
            })
    }
}

impl RenderOnce for IconButton {
    fn render(self, _window: &mut Window, _cx: &mut App) -> impl IntoElement { self.into_div() }
}
