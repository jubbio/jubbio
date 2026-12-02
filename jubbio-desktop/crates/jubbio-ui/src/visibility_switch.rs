//! `VisibilitySwitch` (components/ui/VisibilitySwitch.tsx): a full-width visibility row with an icon,
//! a title, a public/private subtitle and the iOS switch on the right.
//!
//! The web's `variant` maps to its palette: `default` public = emerald / private = inset, `nsfw`
//! public = emerald / private = orange, `hide-offline` public = orange, `community` = accent.

use crate::style::StyledExt;
use crate::theme::{alpha, radius, text, tw, Theme};
use crate::{icon, Switch};
use gpui::{
    div, prelude::*, px, App, ClickEvent, ElementId, IntoElement, SharedString, Window,
};
use std::rc::Rc;

#[derive(Clone, Copy, PartialEq, Eq, Default)]
pub enum VisibilityVariant {
    #[default]
    Default,
    Nsfw,
    HideOffline,
    Community,
}

type ChangeHandler = Rc<dyn Fn(&bool, &mut Window, &mut App)>;

#[derive(IntoElement)]
pub struct VisibilitySwitch {
    id: ElementId,
    is_public: bool,
    label: SharedString,
    public_label: SharedString,
    private_label: SharedString,
    variant: VisibilityVariant,
    on_change: Option<ChangeHandler>,
}

impl VisibilitySwitch {
    /// Labels are passed in by the caller, so the kit has no translation dependency.
    pub fn new(
        id: impl Into<ElementId>,
        is_public: bool,
        label: impl Into<SharedString>,
        public_label: impl Into<SharedString>,
        private_label: impl Into<SharedString>,
    ) -> Self {
        Self {
            id: id.into(),
            is_public,
            label: label.into(),
            public_label: public_label.into(),
            private_label: private_label.into(),
            variant: VisibilityVariant::Default,
            on_change: None,
        }
    }

    pub fn variant(mut self, variant: VisibilityVariant) -> Self {
        self.variant = variant;
        self
    }

    pub fn on_change(
        mut self,
        handler: impl Fn(&bool, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_change = Some(Rc::new(handler));
        self
    }
}

impl RenderOnce for VisibilitySwitch {
    fn render(self, _window: &mut Window, _cx: &mut App) -> impl IntoElement {
        let is_public = self.is_public;
        let variant = self.variant;
        let switch_handler = self.on_change.clone();
        let (bg, border) = match (variant, is_public) {
            (VisibilityVariant::Nsfw, true) => (Some(alpha(tw::emerald_500(), 0.1)), None),
            (VisibilityVariant::Nsfw, false) => (Some(alpha(tw::orange_500(), 0.1)), None),
            (VisibilityVariant::HideOffline, true) => (Some(alpha(tw::orange_500(), 0.1)), None),
            (VisibilityVariant::HideOffline, false) => {
                (Some(alpha(Theme::surface_inset(), 0.4)), None)
            }
            (VisibilityVariant::Community, true) => {
                (Some(Theme::accent_subtle()), Some(Theme::accent_border()))
            }
            (VisibilityVariant::Community, false) => (
                Some(alpha(Theme::surface_overlay(), 0.4)),
                Some(Theme::border_default()),
            ),
            (VisibilityVariant::Default, true) => (Some(alpha(tw::emerald_500(), 0.1)), None),
            (VisibilityVariant::Default, false) => {
                (Some(alpha(Theme::surface_inset(), 0.4)), None)
            }
        };
        let (icon_path, icon_size, icon_color) = match (variant, is_public) {
            (VisibilityVariant::Nsfw, true) => {
                ("icons/solar-shield-bold-duotone.svg", 24.0, tw::emerald_400())
            }
            (VisibilityVariant::Nsfw, false) => {
                ("icons/solar-shield-bold-duotone.svg", 24.0, tw::orange_400())
            }
            (VisibilityVariant::HideOffline, true) => {
                ("icons/solar-lock-bold-duotone.svg", 24.0, tw::orange_400())
            }
            (VisibilityVariant::HideOffline, false) => {
                ("icons/solar-global-bold-duotone.svg", 24.0, Theme::text_secondary())
            }
            (VisibilityVariant::Community, true) => {
                ("icons/solar-global-bold-duotone.svg", 20.0, Theme::accent_primary_text())
            }
            (VisibilityVariant::Community, false) => {
                ("icons/solar-global-bold-duotone.svg", 20.0, Theme::text_secondary())
            }
            (_, true) => ("icons/solar-global-bold-duotone.svg", 24.0, tw::emerald_400()),
            (_, false) => ("icons/solar-lock-bold-duotone.svg", 24.0, Theme::text_secondary()),
        };
        let toggle = self.on_change.map(|handler| {
            move |_: &ClickEvent, window: &mut Window, cx: &mut App| handler(&(!is_public), window, cx)
        });
        let mut switch = Switch::new(self.id.clone(), is_public);
        if let Some(handler) = switch_handler {
            switch = switch.on_toggle(move |_: &ClickEvent, window, cx| {
                // The switch sits inside the clickable row: toggle once, not twice.
                cx.stop_propagation();
                handler(&(!is_public), window, cx);
            });
        }
        let subtitle = if is_public { self.public_label } else { self.private_label };
        div()
            .id(self.id)
            .w_full()
            .flex()
            .items_center()
            .justify_between()
            .gap(px(12.0))
            .px(px(16.0))
            .py(px(12.0))
            .radius(radius::XL)
            .when_some(bg, |row, bg| row.bg(bg))
            .when_some(border, |row, border| row.border_1().border_color(border))
            .cursor_pointer()
            .when_some(toggle, |row, toggle| row.on_click(toggle))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(12.0))
                    .min_w_0()
                    .child(icon(icon_path, icon_size, icon_color))
                    .child(
                        div()
                            .min_w_0()
                            .flex()
                            .flex_col()
                            .child(
                                div()
                                    .text_px(text::SM)
                                    .medium()
                                    .text_color(alpha(Theme::text_primary(), 0.9))
                                    .child(self.label),
                            )
                            .child(
                                div()
                                    .text_px(text::XS)
                                    .text_color(Theme::text_tertiary())
                                    .child(subtitle),
                            ),
                    ),
            )
            .child(div().flex().flex_none().child(switch))
    }
}
