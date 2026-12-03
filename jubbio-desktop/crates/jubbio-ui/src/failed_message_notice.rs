use crate::theme::{alpha, radius, Theme};
use crate::{h_flex, icon, spinner, v_flex, IconButton, Side, StyledExt};
use gpui::{div, prelude::*, px, App, ClickEvent, ElementId, SharedString, Window};

/// A failed outgoing message with a one-line preview and fixed-width actions.
#[derive(IntoElement)]
pub struct FailedMessageNotice {
    id: ElementId,
    title: SharedString,
    preview: SharedString,
    retry: IconButton,
    retrying: bool,
    edit: Option<IconButton>,
    discard: IconButton,
}

impl FailedMessageNotice {
    pub fn new(
        id: impl Into<ElementId>,
        title: impl Into<SharedString>,
        preview: impl AsRef<str>,
        retry_label: impl Into<SharedString>,
        discard_label: impl Into<SharedString>,
    ) -> Self {
        Self {
            id: id.into(),
            title: title.into(),
            preview: preview.as_ref().split_whitespace().collect::<Vec<_>>().join(" ").into(),
            retry: IconButton::new("retry", "icons/lucide-rotate-ccw.svg")
                .tooltip(retry_label)
                .tooltip_side(Side::Top),
            retrying: false,
            edit: None,
            discard: IconButton::new("discard", "icons/lucide-x.svg")
                .tooltip(discard_label)
                .tooltip_side(Side::Top),
        }
    }

    pub fn retry_disabled(mut self, disabled: bool) -> Self {
        self.retry = self.retry.disabled(disabled);
        self
    }

    pub fn retrying(mut self, retrying: bool) -> Self {
        self.retrying = retrying;
        self
    }

    pub fn edit(mut self, label: impl Into<SharedString>, disabled: bool,
        handler: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.edit = Some(IconButton::new("edit", "icons/lucide-pencil.svg")
            .tooltip(label).tooltip_side(Side::Top).disabled(disabled).on_click(handler));
        self
    }

    pub fn on_retry(mut self, handler: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static) -> Self {
        self.retry = self.retry.on_click(handler);
        self
    }

    pub fn on_discard(mut self, handler: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static) -> Self {
        self.discard = self.discard.on_click(handler);
        self
    }
}

impl RenderOnce for FailedMessageNotice {
    fn render(self, _: &mut Window, _: &mut App) -> impl IntoElement {
        let retry = if self.retrying {
            h_flex().size(px(32.0)).flex_none().justify_center()
                .child(spinner("retry-spinner", 16.0, Theme::text_secondary())).into_any_element()
        } else {
            self.retry.into_any_element()
        };
        h_flex()
            .id(self.id)
            .w_full()
            .min_w_0()
            .flex_shrink_0()
            .gap(px(10.0))
            .pl(px(12.0))
            .pr(px(6.0))
            .py(px(8.0))
            .radius(radius::LG)
            .border_1()
            .border_color(alpha(Theme::status_error(), 0.25))
            .bg(alpha(Theme::status_error_subtle(), 0.55))
            .child(icon("icons/solar-danger-circle-bold.svg", 16.0, Theme::status_error()).flex_none())
            .child(
                v_flex()
                    .flex_1()
                    .min_w_0()
                    .child(div().w_full().truncate().text_size(px(13.0)).line_height(px(18.0))
                        .semibold().text_color(Theme::text_primary()).child(self.title))
                    .when(!self.preview.is_empty(), |body| {
                        body.child(div().w_full().truncate().text_size(px(12.0)).line_height(px(17.0))
                            .text_color(Theme::text_secondary()).child(self.preview))
                    }),
            )
            .child(h_flex().flex_none().gap(px(2.0)).child(retry)
                .children(self.edit.map(|edit| if self.retrying { edit.disabled(true) } else { edit }))
                .child(if self.retrying { self.discard.disabled(true) } else { self.discard }))
    }
}
