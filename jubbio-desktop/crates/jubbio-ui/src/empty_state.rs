//! `PageLoader`, `EmptyState` and `ErrorState` (components/shared/EmptyState.tsx): the loading, empty
//! and failed states of a page, `py-20 px-6` and centred.
//!
//! ```ignore
//! EmptyState::new("No friends yet")
//!     .icon(icon("icons/lucide-heart.svg", 28.0, Theme::text_muted()))
//!     .description("People you add show up here.")
//!     .action(Button::new("add", "Add a friend"))
//! ErrorState::new("retry").description(error).on_retry(cx.listener(|this, _, _, cx| this.reload(cx)))
//! ```
use crate::style::StyledExt;
use crate::theme::{alpha, radius, text, tw, Theme};
use crate::{icon, spinning};
use gpui::{
    div, prelude::*, px, AnyElement, App, ClickEvent, Div, ElementId, IntoElement, SharedString, Window,
};
use std::rc::Rc;

/// `PageLoader`: a 32px `text-text-muted` spinner in a `py-20` block. `id` keys the animation.
pub fn page_loader(id: impl Into<SharedString>) -> Div {
    div().flex().items_center().justify_center().py(px(80.0)).child(spinning(
        id,
        "icons/lucide-loader-circle.svg",
        32.0,
        Theme::text_muted(),
    ))
}

fn frame() -> Div {
    div()
        .flex()
        .flex_col()
        .items_center()
        .justify_center()
        .py(px(80.0))
        .px(px(24.0))
}

/// The `size-16 rounded-2xl` tile that holds the icon.
fn tile(background: impl Into<gpui::Hsla>) -> Div {
    div()
        .size(px(64.0))
        .mb(px(16.0))
        .flex()
        .items_center()
        .justify_center()
        .radius(radius::XL2)
        .bg(background.into())
}

/// `text-lg font-semibold text-text-secondary mb-1.5`.
fn title(text_: SharedString) -> Div {
    div()
        .mb(px(6.0))
        .text_px(text::LG)
        .semibold()
        .text_color(Theme::text_secondary())
        .child(text_)
}

/// `text-sm text-text-muted text-center max-w-sm`.
fn description(text_: SharedString) -> Div {
    div()
        .max_w(px(384.0))
        .text_px(text::SM)
        .text_color(Theme::text_muted())
        .text_center()
        .child(text_)
}

#[derive(IntoElement)]
pub struct EmptyState {
    title: SharedString,
    icon: Option<AnyElement>,
    description: Option<SharedString>,
    action: Option<AnyElement>,
}

impl EmptyState {
    pub fn new(title: impl Into<SharedString>) -> Self {
        Self {
            title: title.into(),
            icon: None,
            description: None,
            action: None,
        }
    }

    /// What sits in the `bg-surface-overlay/40` tile.
    pub fn icon(mut self, icon: impl IntoElement) -> Self {
        self.icon = Some(icon.into_any_element());
        self
    }

    pub fn description(mut self, description: impl Into<SharedString>) -> Self {
        self.description = Some(description.into());
        self
    }

    /// Below the text, `mt-4`.
    pub fn action(mut self, action: impl IntoElement) -> Self {
        self.action = Some(action.into_any_element());
        self
    }
}

impl RenderOnce for EmptyState {
    fn render(self, _window: &mut Window, _cx: &mut App) -> impl IntoElement {
        frame()
            .child(tile(alpha(Theme::surface_overlay(), 0.4)).children(self.icon))
            .child(title(self.title))
            .children(self.description.map(description))
            .children(self.action.map(|action| div().mt(px(16.0)).child(action)))
    }
}

#[derive(IntoElement)]
pub struct ErrorState {
    id: ElementId,
    title: SharedString,
    description: Option<SharedString>,
    retry_text: SharedString,
    icon: Option<AnyElement>,
    on_retry: Option<Rc<dyn Fn(&ClickEvent, &mut Window, &mut App)>>,
}

impl ErrorState {
    /// `id` is the retry button's. The texts default to the web's English fallbacks; pass the
    /// translated ones with [`ErrorState::title`] and [`ErrorState::retry_text`].
    pub fn new(id: impl Into<ElementId>) -> Self {
        Self {
            id: id.into(),
            title: "Something went wrong".into(),
            description: None,
            retry_text: "Retry".into(),
            icon: None,
            on_retry: None,
        }
    }

    pub fn title(mut self, title: impl Into<SharedString>) -> Self {
        self.title = title.into();
        self
    }

    pub fn description(mut self, description: impl Into<SharedString>) -> Self {
        self.description = Some(description.into());
        self
    }

    pub fn retry_text(mut self, text: impl Into<SharedString>) -> Self {
        self.retry_text = text.into();
        self
    }

    /// Replaces the default `solar:refresh-bold-duotone` (28px, `text-red-400`).
    pub fn icon(mut self, icon: impl IntoElement) -> Self {
        self.icon = Some(icon.into_any_element());
        self
    }

    /// The retry button shows only with a handler.
    pub fn on_retry(mut self, handler: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static) -> Self {
        self.on_retry = Some(Rc::new(handler));
        self
    }
}

impl RenderOnce for ErrorState {
    fn render(self, _window: &mut Window, _cx: &mut App) -> impl IntoElement {
        let glyph = self.icon.unwrap_or_else(|| {
            icon("icons/lucide-refresh-cw.svg", 28.0, tw::red_400()).into_any_element()
        });
        let retry = self.on_retry.map(|handler| {
            // `px-4 py-2 rounded-xl bg-accent-subtle text-accent-primary-text text-sm font-medium
            // hover:bg-accent-subtle/25`
            div()
                .id(self.id)
                .px(px(16.0))
                .py(px(8.0))
                .radius(radius::XL)
                .bg(Theme::accent_subtle())
                .hover(|s| s.bg(alpha(Theme::accent_subtle(), 0.25)))
                .text_px(text::SM)
                .medium()
                .text_color(Theme::accent_primary_text())
                .cursor_pointer()
                .on_click(move |event, window, cx| handler(event, window, cx))
                .child(self.retry_text)
        });
        let has_retry = retry.is_some();
        frame()
            .child(tile(alpha(tw::red_500(), 0.1)).child(glyph))
            .child(title(self.title))
            .children(
                self.description
                    .map(|text_| description(text_).when(has_retry, |d| d.mb(px(16.0)))),
            )
            .children(retry)
    }
}
