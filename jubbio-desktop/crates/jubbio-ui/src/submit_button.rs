//! `SubmitButton` (components/ui/submit-button.tsx), desktop path: `Btn` in auth_controls.slint.
//!
//! kind: default (accent) · google · secondary · danger · warning. Base: full width, `h-11 rounded-xl`,
//! `text-sm font-semibold`, gap 10. A disabled button shows its reason (or the list of form errors) in
//! a card above it while hovered, like the web's HoverCard.
use super::{icon, spinner, SimpleTooltip};
use crate::theme::{alpha, tw, Theme};
use gpui::{
    deferred, div, img, prelude::*, px, relative, App, ClickEvent, ElementId, FontWeight, IntoElement, Rgba,
    SharedString, Window,
};
use std::rc::Rc;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum BtnKind {
    Default,
    Google,
    Secondary,
    Outline,
    Danger,
    Warning,
}

#[derive(IntoElement)]
pub struct Btn {
    id: ElementId,
    text: SharedString,
    kind: BtnKind,
    disabled: bool,
    muted: bool,
    loading: bool,
    height: f32,
    rtl: bool,
    icon: Option<&'static str>,
    reason: Option<SharedString>,
    errors: Vec<SharedString>,
    err_title: SharedString,
    err_desc: SharedString,
    on_click: Option<Rc<dyn Fn(&ClickEvent, &mut Window, &mut App)>>,
}

impl Btn {
    pub fn new(id: impl Into<ElementId>, text: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            text: text.into(),
            kind: BtnKind::Default,
            disabled: false,
            muted: false,
            loading: false,
            height: 44.0,
            rtl: false,
            icon: None,
            reason: None,
            errors: Vec::new(),
            err_title: SharedString::default(),
            err_desc: SharedString::default(),
            on_click: None,
        }
    }

    pub fn kind(mut self, kind: BtnKind) -> Self {
        self.kind = kind;
        self
    }

    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    pub fn loading(mut self, loading: bool) -> Self {
        self.loading = loading;
        self
    }

    /// Use the disabled palette while keeping the button interactive.
    pub fn muted(mut self, muted: bool) -> Self {
        self.muted = muted;
        self
    }

    pub fn height(mut self, height: f32) -> Self { self.height = height; self }
    pub fn rtl(mut self, rtl: bool) -> Self { self.rtl = rtl; self }
    pub fn icon(mut self, icon: &'static str) -> Self { self.icon = Some(icon); self }

    /// Shown in a small bubble above the button while it is disabled and hovered.
    pub fn disabled_reason(mut self, reason: impl Into<SharedString>) -> Self {
        self.reason = Some(reason.into());
        self
    }

    /// The form errors listed in the hover card (title, description, one line per error).
    pub fn errors(
        mut self,
        title: impl Into<SharedString>,
        description: impl Into<SharedString>,
        errors: Vec<SharedString>,
    ) -> Self {
        self.err_title = title.into();
        self.err_desc = description.into();
        self.errors = errors;
        self
    }

    pub fn on_click(mut self, handler: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static) -> Self {
        self.on_click = Some(Rc::new(handler));
        self
    }
}

struct Look {
    idle: Rgba,
    hover: Rgba,
    text: Rgba,
    spinner: Rgba,
}

impl Btn {
    fn look(&self, inactive: bool) -> Look {
        match self.kind {
            BtnKind::Outline => Look {
                idle: alpha(Theme::surface_raised(), 0.0),
                hover: if inactive {
                    alpha(Theme::surface_raised(), 0.0)
                } else {
                    Theme::interactive_hover()
                },

                text: if inactive {
                    alpha(Theme::text_secondary(), 0.5)
                } else {
                    Theme::text_secondary()
                },
                spinner: Theme::text_muted(),
            },
            BtnKind::Google => {
                let idle = if inactive { alpha(tw::white(), 0.6) } else { tw::white() };
                Look {
                    idle,
                    hover: if inactive { idle } else { tw::gray_50() },
                    text: if inactive {
                        alpha(tw::google_text(), 0.5)
                    } else {
                        tw::google_text()
                    },
                    spinner: tw::gray_500(),
                }
            }
            BtnKind::Secondary => {
                let idle = if inactive {
                    alpha(Theme::surface_inset(), 0.3)
                } else {
                    alpha(Theme::surface_inset(), 0.4)
                };
                Look {
                    idle,
                    hover: idle,
                    text: if inactive {
                        alpha(Theme::text_muted(), 0.5)
                    } else {
                        Theme::text_secondary()
                    },
                    spinner: tw::gray_500(),
                }
            }
            BtnKind::Danger => {
                let idle = if inactive {
                    alpha(tw::red_500(), 0.3)
                } else {
                    tw::red_500()
                };
                Look {
                    idle,
                    hover: if inactive { idle } else { tw::red_600() },
                    text: if inactive {
                        alpha(tw::red_200(), 0.5)
                    } else {
                        tw::white()
                    },
                    spinner: alpha(tw::white(), 0.7),
                }
            }
            BtnKind::Warning => {
                let idle = if inactive {
                    alpha(tw::amber_500(), 0.3)
                } else {
                    tw::amber_500()
                };
                Look {
                    idle,
                    hover: if inactive { idle } else { tw::amber_600() },
                    text: if inactive {
                        alpha(tw::amber_200(), 0.5)
                    } else {
                        tw::black()
                    },
                    spinner: alpha(tw::white(), 0.7),
                }
            }
            BtnKind::Default => {
                let idle = if inactive {
                    alpha(Theme::surface_inset(), 0.6)
                } else {
                    Theme::accent_primary()
                };
                Look {
                    idle,
                    hover: idle,
                    text: if inactive {
                        alpha(Theme::text_muted(), 0.6)
                    } else {
                        Theme::on_accent_button()
                    },
                    spinner: alpha(tw::white(), 0.7),
                }
            }
        }
    }
}

impl RenderOnce for Btn {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let inactive = self.disabled || self.loading;
        let look = self.look(inactive || self.muted);
        let hovered = window.use_keyed_state(self.id.clone(), cx, |_, _| false);
        let is_hovered = *hovered.read(cx);
        let has_errors = inactive && !self.errors.is_empty();
        let show_reason = self.disabled && !self.loading && !has_errors && self.reason.is_some();

        let spin_id = SharedString::from(format!("{:?}-spin", self.id));
        // Press feedback is applied by the window; the button's layout remains fixed.
        let k = 1.0_f32;
        let handler = self.on_click.clone();
        let button = super::Button::frame(self.id.clone())
            .debug_selector(|| format!("submit-{}", self.id))
            .w(relative(k))
            .h(px(self.height * k))
            .when(self.rtl, |button| button.flex_row_reverse())
            .flex_none()
            .flex()
            .items_center()
            .justify_center()
            .gap(px(10.0 * k))
            .rounded(px(12.0 * k))
            .bg(look.idle)
            .when(matches!(self.kind, BtnKind::Google | BtnKind::Outline), |b| {
                b.border_1().border_color(Theme::border_default())
            })
            .when(!inactive, |b| {
                b.cursor_pointer()
                    .hover(|s| s.bg(look.hover))
            })
            .map(|button| {
                let hovered = hovered.clone();
                let track = move |over: bool, _: &mut Window, cx: &mut App| {
                    hovered.update(cx, |state, cx| {
                        if *state != over {
                            *state = over;
                            cx.notify();
                        }
                    });
                };
                match self.reason.clone().filter(|_| show_reason) {
                    // the reason tooltip and the hover card share the element's one hover listener
                    Some(reason) => button.simple_tooltip_with(
                        SharedString::from(format!("{:?}-reason", self.id)),
                        [reason],
                        super::Side::Top,
                        track,
                    ),
                    None => button.on_hover(move |over, window, cx| track(*over, window, cx)),
                }
            })
            .when(!inactive, |b| {
                b.when_some(handler, |b, handler| {
                    b.on_click(move |event, window, cx| handler(event, window, cx))
                })
            })
            .when(self.loading, |b| b.child(spinner(spin_id, 20.0 * k, look.spinner)))
            .when(!self.loading && !self.muted && self.kind == BtnKind::Google, |b| {
                b.child(img("icons/google.svg").size(px(18.0 * k)).flex_none())
            })
            .when(!self.loading && self.kind != BtnKind::Google, |b| b.when_some(self.icon, |b, path| b.child(icon(path, 16.0, look.text))))
            .when(!self.loading, |b| {
                b.child(
                    div()
                        .text_size(px(14.0 * k))
                        .font(crate::theme::inter(FontWeight::SEMIBOLD))
                        .text_color(look.text)
                        .child(self.text.clone()),
                )
            });

        let card = if has_errors && is_hovered {
            Some(error_card(&self.err_title, &self.err_desc, &self.errors).into_any_element())
        } else {
            None
        };

        div()
            .relative()
            .w_full()
            .h(px(self.height))
            .flex()
            .items_center()
            .justify_center()
            .child(button)
            .when_some(card, |wrapper, card| wrapper.child(deferred(card).with_priority(10)))
    }
}

/// HoverCard: `bg-popover border rounded-md shadow-lg p-4`, above the trigger with an 8px gap.
fn error_card(title: &SharedString, description: &SharedString, errors: &[SharedString]) -> impl IntoElement {
    div()
        .absolute()
        .bottom(px(52.0))
        .left_0()
        .w_full()
        .occlude()
        .p(px(16.0))
        .flex()
        .flex_col()
        .gap(px(12.0))
        .rounded(px(8.0))
        .border_1()
        .border_color(Theme::border_default())
        .bg(Theme::surface_raised())
        .shadow_lg()
        .when(!title.is_empty(), |c| {
            c.child(
                div()
                    .text_size(px(14.0))
                    .font(crate::theme::inter(FontWeight::SEMIBOLD))
                    .text_color(Theme::text_primary())
                    .child(title.clone()),
            )
        })
        .when(!description.is_empty(), |c| {
            c.child(
                div()
                    .text_size(px(12.0))
                    .text_color(Theme::text_muted())
                    .child(description.clone()),
            )
        })
        .child(
            div()
                .pt(px(4.0))
                .flex()
                .flex_col()
                .gap(px(8.0))
                .children(errors.iter().map(|error| {
                    div()
                        .flex()
                        .items_start()
                        .gap(px(8.0))
                        .child(icon(
                            "icons/lucide-x.svg",
                            16.0,
                            Theme::destructive(),
                        ))
                        .child(
                            div()
                                .text_size(px(12.0))
                                .font(crate::theme::inter(FontWeight::MEDIUM))
                                .text_color(Theme::text_primary())
                                .child(error.clone()),
                        )
                })),
        )
}
