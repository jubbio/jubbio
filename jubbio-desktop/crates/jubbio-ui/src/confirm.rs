//! `ConfirmDialog`: the shared confirmation component used by every confirm flow.
//!
//! It wraps the plain `Dialog` so all confirms share the GPUI card look: a 440px card, the title /
//! description header (or a 40px icon tile when one is given), an optional extra body, and the
//! Cancel / Confirm footer. The description can name a subject (a `@username`); that span is
//! rendered one weight heavier than the sentence and in the primary text color.
use super::{Btn, BtnKind};
use super::dialog::{dialog_body, dialog_footer, dialog_header, dialog_title, Dialog};
use super::icon;
use crate::theme::{alpha, tw, Theme};
use gpui::{
    div, prelude::*, px, AnyElement, App, ClickEvent, FontWeight, HighlightStyle, IntoElement,
    SharedString, StyledText, Window,
};
use std::rc::Rc;

type ClickHandler = Rc<dyn Fn(&ClickEvent, &mut Window, &mut App)>;
type DismissHandler = Rc<dyn Fn(&mut Window, &mut App)>;

#[derive(IntoElement)]
pub struct ConfirmDialog {
    id: &'static str,
    title: SharedString,
    description: Option<SharedString>,
    /// Substring of `description` to highlight (e.g. `@username`, including the `@`).
    subject: Option<SharedString>,
    subtitle: Option<SharedString>,
    icon: Option<&'static str>,
    confirm_label: SharedString,
    cancel_label: SharedString,
    danger: bool,
    warning: bool,
    loading: bool,
    cancel_disabled: bool,
    show_cancel: bool,
    confirm_disabled: bool,
    disabled_reason: Option<SharedString>,
    width: f32,
    show_close: bool,
    priority: Option<usize>,
    body: Option<AnyElement>,
    on_confirm: Option<ClickHandler>,
    on_cancel: Option<ClickHandler>,
    on_dismiss: Option<DismissHandler>,
}

impl ConfirmDialog {
    /// Labels come from the caller's translator; the kit has no application or locale dependency.
    pub fn new(id: &'static str, title: impl Into<SharedString>, confirm_label: impl Into<SharedString>, cancel_label: impl Into<SharedString>) -> Self {
        Self {
            id,
            title: title.into(),
            description: None,
            subject: None,
            subtitle: None,
            icon: None,
            confirm_label: confirm_label.into(),
            cancel_label: cancel_label.into(),
            danger: false,
            warning: false,
            loading: false,
            cancel_disabled: false,
            show_cancel: true,
            confirm_disabled: false,
            disabled_reason: None,
            width: 440.0,
            show_close: true,
            priority: None,
            body: None,
            on_confirm: None,
            on_cancel: None,
            on_dismiss: None,
        }
    }

    /// Draw order of the deferred layer (a confirm opened over a sheet needs more than the default).
    pub fn priority(mut self, priority: usize) -> Self {
        self.priority = Some(priority);
        self
    }

    pub fn description(mut self, text: impl Into<SharedString>) -> Self {
        self.description = Some(text.into());
        self
    }

    /// Highlight `subject` inside the description (weight +1, primary/white color).
    pub fn subject(mut self, subject: impl Into<SharedString>) -> Self {
        self.subject = Some(subject.into());
        self
    }

    /// Small line under the title in the icon header.
    pub fn subtitle(mut self, text: impl Into<SharedString>) -> Self {
        self.subtitle = Some(text.into());
        self
    }

    /// 40px icon tile in the header; the tile turns red with `danger`.
    pub fn icon(mut self, path: &'static str) -> Self {
        self.icon = Some(path);
        self
    }

    pub fn confirm_label(mut self, text: impl Into<SharedString>) -> Self {
        self.confirm_label = text.into();
        self
    }

    pub fn cancel_label(mut self, text: impl Into<SharedString>) -> Self {
        self.cancel_label = text.into();
        self
    }

    pub fn danger(mut self) -> Self {
        self.danger = true;
        self
    }

    /// Amber confirm action (React `variant="warning"`, e.g. unblocking a user).
    pub fn warning(mut self) -> Self {
        self.warning = true;
        self
    }

    /// Spinner on the confirm button; the confirm action is ignored while it is set.
    pub fn loading(mut self, loading: bool) -> Self {
        self.loading = loading;
        self
    }

    pub fn cancel_disabled(mut self, disabled: bool) -> Self {
        self.cancel_disabled = disabled;
        self
    }

    pub fn show_cancel(mut self, show: bool) -> Self {
        self.show_cancel = show;
        self
    }

    pub fn confirm_disabled(mut self, disabled: bool) -> Self {
        self.confirm_disabled = disabled;
        self
    }

    /// Hover bubble shown on a disabled button (e.g. "Please wait" while the action runs).
    pub fn disabled_reason(mut self, reason: impl Into<SharedString>) -> Self {
        self.disabled_reason = Some(reason.into());
        self
    }

    pub fn width(mut self, width: f32) -> Self {
        self.width = width;
        self
    }

    pub fn show_close(mut self, show: bool) -> Self {
        self.show_close = show;
        self
    }

    /// Extra element between the description and the footer (e.g. form fields).
    pub fn body(mut self, element: impl IntoElement) -> Self {
        self.body = Some(element.into_any_element());
        self
    }

    pub fn on_confirm(
        mut self,
        handler: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_confirm = Some(Rc::new(handler));
        self
    }

    pub fn on_cancel(mut self, handler: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static) -> Self {
        self.on_cancel = Some(Rc::new(handler));
        self
    }

    pub fn on_dismiss(mut self, handler: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.on_dismiss = Some(Rc::new(handler));
        self
    }
}

/// Description line; the matching subject span is medium weight and primary (white) text.
fn description_text(text: SharedString, subject: Option<SharedString>, size: f32) -> gpui::Div {
    let base = div().text_size(px(size)).text_color(Theme::text_tertiary());
    let mark = subject.and_then(|subject| {
        text.find(subject.as_ref())
            .map(|start| (start, start + subject.len()))
    });
    match mark {
        Some((start, end)) => base.child(StyledText::new(text).with_highlights(vec![(
            start..end,
            HighlightStyle {
                font_weight: Some(FontWeight::MEDIUM),
                color: Some(Theme::text_primary().into()),
                ..Default::default()
            },
        )])),
        None => base.child(text),
    }
}

impl RenderOnce for ConfirmDialog {
    fn render(self, _window: &mut Window, _cx: &mut App) -> impl IntoElement {
        let has_icon = self.icon.is_some();
        let header = if let Some(path) = self.icon {
            let (tile_bg, glyph) = if self.danger {
                (alpha(tw::red_500(), 0.15), tw::red_400())
            } else if self.warning {
                (alpha(tw::amber_500(), 0.15), tw::amber_400())
            } else {
                (Theme::accent_subtle(), Theme::accent_primary_text())
            };
            let mut info = div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .gap(px(2.0))
                .child(dialog_title(self.title.clone(), 16.0));
            if let Some(subtitle) = self.subtitle.clone() {
                info = info.child(super::dialog::dialog_description(subtitle, 12.0));
            }
            div()
                .flex()
                .flex_col()
                .gap(px(16.0))
                .px(px(20.0))
                .pt(px(20.0))
                .pb(px(16.0))
                .pr(px(56.0))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(12.0))
                        .child(
                            div()
                                .size(px(40.0))
                                .flex_none()
                                .flex()
                                .items_center()
                                .justify_center()
                                .rounded(px(12.0))
                                .bg(tile_bg)
                                .child(icon(path, 20.0, glyph)),
                        )
                        .child(info),
                )
        } else {
            let mut header = dialog_header()
                .pr(px(56.0))
                .gap(px(6.0))
                .child(dialog_title(self.title.clone(), 20.0));
            if let Some(description) = self.description.clone() {
                header = header.child(description_text(description, self.subject.clone(), 14.0));
            }
            header
        };

        let mut body_items: Vec<AnyElement> = Vec::new();
        if has_icon {
            if let Some(description) = self.description.clone() {
                body_items.push(description_text(description, self.subject.clone(), 13.0).into_any_element());
            }
        }
        if let Some(body) = self.body {
            body_items.push(body);
        }
        let body = (!body_items.is_empty()).then(|| {
            if has_icon {
                div()
                    .flex()
                    .flex_col()
                    .gap(px(8.0))
                    .px(px(20.0))
                    .pb(px(20.0))
                    .children(body_items)
            } else {
                dialog_body().children(body_items)
            }
        });

        let mut cancel = Btn::new(
            gpui::ElementId::Name(format!("{}-cancel", self.id).into()),
            self.cancel_label.clone(),
        )
            .kind(BtnKind::Secondary)
            .disabled(self.cancel_disabled);
        if let Some(reason) = self.disabled_reason.clone() {
            cancel = cancel.disabled_reason(reason);
        }
        if let Some(handler) = self.on_cancel {
            cancel = cancel.on_click(move |event, window, cx| handler(event, window, cx));
        }
        let mut confirm = Btn::new(
            gpui::ElementId::Name(format!("{}-ok", self.id).into()),
            self.confirm_label.clone(),
        )
            .kind(if self.danger {
                BtnKind::Danger
            } else if self.warning {
                BtnKind::Warning
            } else {
                BtnKind::Default
            })
            .loading(self.loading)
            .disabled(self.confirm_disabled);
        if let Some(reason) = self.disabled_reason.clone() {
            confirm = confirm.disabled_reason(reason);
        }
        if let Some(handler) = self.on_confirm {
            confirm = confirm.on_click(move |event, window, cx| handler(event, window, cx));
        }

        let footer = dialog_footer()
            .when(self.show_cancel, |row| row.child(div().flex_1().child(cancel)))
            .child(div().flex_1().debug_selector(|| format!("{}-confirm", self.id)).child(confirm));

        let mut dialog = Dialog::new(self.id)
            .plain()
            .max_width(self.width)
            .show_close(self.show_close);
        if let Some(priority) = self.priority {
            dialog = dialog.priority(priority);
        }
        if let Some(dismiss) = self.on_dismiss {
            dialog = dialog.on_dismiss(move |window, cx| dismiss(window, cx));
        }
        dialog = dialog.child(header);
        if let Some(body) = body {
            dialog = dialog.child(body);
        }
        dialog.child(footer)
    }
}

#[cfg(test)]
mod height_tests {
    use super::*;
    use gpui::{Context, Render, TestAppContext};

    struct Fixture;

    impl Render for Fixture {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            div().size_full().child(
                ConfirmDialog::new("height", "Delete Message", "Delete", "Cancel")
                    .icon("icons/lucide-x.svg")
                    .subtitle("This cannot be undone")
                    .description("Are you sure you want to delete this message? It will be permanently removed and this applies to every member of the channel.")
                    .body(div().text_size(px(12.0)).child("You can hold Shift and click the delete button to remove a message quickly, without opening this dialog."))
                    .danger(),
            )
        }
    }

    // Wrapped lines must be part of the card's height, or the buttons end up in a scroll area.
    #[gpui::test]
    fn a_dialog_with_wrapping_text_is_tall_enough_for_its_buttons(cx: &mut TestAppContext) {
        let (_, cx) = cx.add_window_view(|_, _| Fixture);
        cx.update(|window, app| window.draw(app).clear());
        let card = cx.debug_bounds("dialog-card").unwrap();
        let button = cx.debug_bounds("height-confirm").unwrap();
        assert!(button.bottom() <= card.bottom(), "button {button:?} is cut off by the card {card:?}");
    }
}
