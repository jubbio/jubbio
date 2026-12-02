//! React `ModerationModal`: timeout / ban / kick with durations, the ban's message deletion,
//! a reason and the warning box; plus the "remove timeout" confirm.
use super::*;
use crate::input::Edited;
use crate::theme::{alpha, tw};
use gpui::Rgba;

const CUSTOM: i64 = -2;
const PERMANENT: i64 = -1;
const TIMEOUT_OPTIONS: [(&str, i64); 6] = [
    ("moderation.timeout60s", 60),
    ("moderation.timeout5m", 300),
    ("moderation.timeout10m", 600),
    ("moderation.timeout1h", 3600),
    ("moderation.timeout1d", 86400),
    ("moderation.other", CUSTOM),
];
const BAN_OPTIONS: [(&str, i64); 6] = [
    ("moderation.ban1h", 3600),
    ("moderation.ban1d", 86400),
    ("moderation.ban1w", 604800),
    ("moderation.ban1m", 2592000),
    ("moderation.banPermanent", PERMANENT),
    ("moderation.other", CUSTOM),
];

/// `formatDurationStr`.
fn format_duration(secs: i64) -> String {
    let (key, count) = if secs < 60 {
        ("moderation.durationSeconds", secs)
    } else if secs < 3600 {
        ("moderation.durationMinutes", secs / 60)
    } else if secs < 86400 {
        ("moderation.durationHours", secs / 3600)
    } else if secs < 604800 {
        ("moderation.durationDays", secs / 86400)
    } else if secs < 2592000 {
        ("moderation.durationWeeks", secs / 604800)
    } else if secs < 31536000 {
        ("moderation.durationMonths", secs / 2592000)
    } else {
        ("moderation.durationYears", secs / 31536000)
    };
    crate::i18n::format(key, &[("count", &count.to_string())])
}

impl ModModal {
    fn new(kind: ModKind, cx: &mut Context<HomeView>) -> Self {
        let field = |cx: &mut Context<HomeView>| {
            cx.new(|cx| {
                let mut input = TextInput::new("0", false, cx).with_digits_only().with_max_len(6).with_text_size(14.0);
                input.set_text("0", cx);
                input
            })
        };
        let days = field(cx);
        let hours = field(cx);
        let minutes = field(cx);
        for (index, input) in [&days, &hours, &minutes].into_iter().enumerate() {
            cx.subscribe(input, move |this, _, _: &Edited, cx| this.mod_custom_edited(index, cx)).detach();
        }
        let placeholder = crate::i18n::tr(if kind == ModKind::Ban {
            "moderation.banReasonPlaceholder"
        } else {
            "moderation.timeoutReasonPlaceholder"
        });
        let reason = cx.new(|cx| {
            TextInput::new(placeholder, false, cx)
                .with_multiline()
                .with_text_size(14.0)
                .with_placeholder_alpha(1.0)
        });
        cx.subscribe(&reason, |_, _, _: &Edited, cx| cx.notify()).detach();
        cx.subscribe(&reason, |this, _, _: &crate::input::Cancel, cx| {
            this.dismiss_message_overlay(cx);
        })
        .detach();
        Self {
            kind,
            selected: None,
            custom: false,
            custom_secs: None,
            days,
            hours,
            minutes,
            reason,
            delete_seconds: 0,
        }
    }

    /// `selectedDuration || parseInt(customDuration)`.
    pub(super) fn seconds(&self) -> Option<i64> {
        self.selected.or(self.custom_secs).filter(|seconds| *seconds != 0)
    }
}

impl HomeView {
    /// `openTimeoutModal` / `openBanModal` / `handleKickAction`: permission toast first.
    pub(crate) fn open_mod_modal(&mut self, kind: ModKind, cx: &mut Context<Self>) {
        let Some(state) = self.message_ui.moderation.as_ref() else {
            return;
        };
        let perms = self.mod_perms(&state.guild, sheet::resolve(state).owner);
        let (allowed, denied_key) = match kind {
            ModKind::Timeout => (perms.timeout, "moderation.noTimeoutPermission"),
            ModKind::Ban => (perms.ban, "moderation.noBanPermission"),
            ModKind::Kick => (perms.kick, "moderation.noKickPermission"),
        };
        if !allowed {
            self.toast(crate::auth::ToastKind::Error, crate::i18n::tr(denied_key), "", cx);
            return;
        }
        let modal = ModModal::new(kind, cx);
        if let Some(state) = self.message_ui.moderation.as_mut() {
            state.modal = Some(modal);
        }
        cx.notify();
    }

    fn mod_select_duration(&mut self, value: i64, cx: &mut Context<Self>) {
        let Some(modal) = self.message_ui.moderation.as_mut().and_then(|state| state.modal.as_mut()) else {
            return;
        };
        modal.custom_secs = None;
        if value == CUSTOM {
            modal.custom = true;
            modal.selected = None;
        } else {
            modal.custom = false;
            modal.selected = Some(value);
        }
        for input in [modal.days.clone(), modal.hours.clone(), modal.minutes.clone()] {
            input.update(cx, |input, cx| {
                if input.text() != "0" {
                    input.set_text("0", cx);
                }
            });
        }
        cx.notify();
    }

    /// The day / hour / minute inputs: React derives all three boxes from one total on every change.
    fn mod_custom_edited(&mut self, which: usize, cx: &mut Context<Self>) {
        let Some(modal) = self.message_ui.moderation.as_mut().and_then(|state| state.modal.as_mut()) else {
            return;
        };
        let parse = |text: &str| text.trim().parse::<i64>().unwrap_or(0);
        let total = modal.custom_secs.unwrap_or(0);
        let (days_now, hours_now, minutes_now) = (total / 86400, (total % 86400) / 3600, (total % 3600) / 60);
        let typed = [
            parse(modal.days.read(cx).text()),
            parse(modal.hours.read(cx).text()),
            parse(modal.minutes.read(cx).text()),
        ];
        // an echo of our own normalisation changes nothing
        if typed[which] == [days_now, hours_now, minutes_now][which] && modal.custom_secs.is_some() {
            return;
        }
        let next = match which {
            0 => typed[0] * 86400,
            1 => days_now * 86400 + typed[1] * 3600,
            _ => days_now * 86400 + hours_now * 3600 + typed[2] * 60,
        };
        modal.custom_secs = Some(next);
        let texts = [next / 86400, (next % 86400) / 3600, (next % 3600) / 60];
        for (input, value) in [modal.days.clone(), modal.hours.clone(), modal.minutes.clone()].into_iter().zip(texts) {
            let text = value.to_string();
            input.update(cx, |input, cx| {
                if input.text() != text {
                    input.set_text(&text, cx);
                }
            });
        }
        cx.notify();
    }

    fn mod_warning(&self, modal: &ModModal, name: &str) -> String {
        let seconds = modal.seconds();
        match modal.kind {
            ModKind::Ban => {
                if seconds == Some(PERMANENT) || (seconds.is_none() && modal.selected.is_none() && !modal.custom) {
                    crate::i18n::format("moderation.warningBanPermanent", &[("name", name)])
                } else if let Some(seconds) = seconds.filter(|seconds| *seconds > 0) {
                    crate::i18n::format(
                        "moderation.warningBanDuration",
                        &[("name", name), ("duration", &format_duration(seconds))],
                    )
                } else {
                    String::new()
                }
            }
            ModKind::Kick => crate::i18n::format("moderation.warningKick", &[("name", name)]),
            ModKind::Timeout => match seconds.filter(|seconds| *seconds > 0) {
                Some(seconds) => crate::i18n::format(
                    "moderation.warningTimeout",
                    &[("name", name), ("duration", &format_duration(seconds))],
                ),
                None => String::new(),
            },
        }
    }

    fn mod_toggle_button(
        &self,
        id: SharedString,
        label: SharedString,
        selected: bool,
        radius: (bool, bool),
        on_click: impl Fn(&mut Self, &mut Context<Self>) + 'static,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let ring = alpha(tw::orange_400(), 0.5);
        div()
            .id(id)
            .flex_1()
            .min_w_0()
            .h(px(32.0))
            .flex()
            .items_center()
            .justify_center()
            .cursor_pointer()
            .border_1()
            .text_size(px(12.0))
            .when(radius.0, |d| d.rounded_l(px(14.0)))
            .when(radius.1, |d| d.rounded_r(px(14.0)))
            .when(selected, |d| {
                d.border_color(ring)
                    .bg(alpha(tw::orange_500(), 0.1))
                    .text_color(tw::orange_300())
                    .shadow(vec![gpui::BoxShadow {
                        color: ring.into(),
                        offset: gpui::point(px(0.0), px(0.0)),
                        blur_radius: px(0.0),
                        spread_radius: px(2.0),
                    }])
            })
            .when(!selected, |d| {
                d.border_color(Theme::border_subtle())
                    .bg(alpha(Theme::surface_inset(), 0.4))
                    .text_color(Theme::text_secondary())
                    .hover(|style| style.bg(Theme::interactive_muted()))
            })
            .child(label)
            .on_click(cx.listener(move |this, _, _, cx| on_click(this, cx)))
            .into_any_element()
    }

    pub(super) fn mod_modal_dialog(&mut self, cx: &mut Context<Self>) -> Option<AnyElement> {
        use crate::i18n::{format, tr};
        let state = self.message_ui.moderation.as_ref()?;
        let modal = state.modal.as_ref()?;
        let name = sheet::resolve(state).name;
        let kind = modal.kind;
        let (title_key, title_icon, icon_ink) = match kind {
            ModKind::Ban => ("moderation.banMember", "icons/solar-forbidden-bold-duotone.svg", tw::red_400()),
            ModKind::Kick => ("moderation.kickMember", "icons/solar-user-minus-bold-duotone.svg", tw::orange_400()),
            ModKind::Timeout => (
                if sheet::resolve(state).timed_out { "moderation.timeoutUpdate" } else { "moderation.timeoutApply" },
                "icons/solar-clock-circle-bold-duotone.svg",
                tw::orange_400(),
            ),
        };
        let description = format(
            match kind {
                ModKind::Ban => "moderation.memberBannedDesc",
                ModKind::Kick => "moderation.memberKickedDesc",
                ModKind::Timeout => "moderation.memberTimedOutDesc",
            },
            &[("name", &name)],
        );
        let label = |text: &'static str| {
            div()
                .text_size(px(14.0))
                .font(crate::theme::inter(FontWeight::MEDIUM))
                .text_color(Theme::text_secondary())
                .child(tr(text))
        };
        let mut content = div().px(px(16.0)).py(px(20.0)).flex().flex_col().gap(px(16.0));
        if kind != ModKind::Kick {
            let options = if kind == ModKind::Timeout { TIMEOUT_OPTIONS } else { BAN_OPTIONS };
            let mut row = div().flex();
            for (index, (key, value)) in options.into_iter().enumerate() {
                let selected = modal.selected == Some(value) || (value == CUSTOM && modal.custom);
                row = row.child(self.mod_toggle_button(
                    SharedString::from(format!("mod-duration-{value}")),
                    SharedString::from(tr(key)),
                    selected,
                    (index == 0, index == options.len() - 1),
                    move |this, cx| this.mod_select_duration(value, cx),
                    cx,
                ));
            }
            content = content.child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(12.0))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .child(label(if kind == ModKind::Timeout {
                                "moderation.presetDurations"
                            } else {
                                "moderation.banDuration"
                            }))
                            .when(kind == ModKind::Ban, |d| {
                                d.child(
                                    div()
                                        .ml(px(8.0))
                                        .text_size(px(12.0))
                                        .text_color(Theme::text_muted())
                                        .child(tr("moderation.banDurationHint")),
                                )
                            }),
                    )
                    .child(row),
            );
            if modal.custom {
                let box_of = |key: &'static str, id: &'static str, input: &Entity<TextInput>| {
                    div()
                        .flex_1()
                        .flex()
                        .flex_col()
                        .gap(px(6.0))
                        .child(
                            div()
                                .text_size(px(12.0))
                                .font(crate::theme::inter(FontWeight::MEDIUM))
                                .text_color(Theme::text_muted())
                                .child(tr(key)),
                        )
                        .child(crate::ui::Field::new(id, input).box_height(44.0))
                };
                let mut custom = div()
                    .flex()
                    .flex_col()
                    .gap(px(12.0))
                    .child(label("moderation.customDuration"))
                    .child(
                        div()
                            .flex()
                            .gap(px(12.0))
                            .child(box_of("moderation.dayLabel", "mod-custom-days", &modal.days))
                            .child(box_of("moderation.hourLabel", "mod-custom-hours", &modal.hours))
                            .child(box_of("moderation.minuteLabel", "mod-custom-minutes", &modal.minutes)),
                    );
                if let Some(total) = modal.custom_secs.filter(|total| *total > 0) {
                    custom = custom.child(
                        div()
                            .p(px(12.0))
                            .rounded(px(14.0))
                            .border_1()
                            .border_color(Theme::border_subtle())
                            .bg(alpha(Theme::surface_inset(), 0.4))
                            .flex()
                            .flex_col()
                            .items_center()
                            .child(
                                div()
                                    .mb(px(4.0))
                                    .text_size(px(12.0))
                                    .text_color(Theme::text_muted())
                                    .child(tr("moderation.totalDuration")),
                            )
                            .child(
                                div()
                                    .text_size(px(18.0))
                                    .font(crate::theme::inter(FontWeight::SEMIBOLD))
                                    .text_color(Theme::text_secondary())
                                    .child(SharedString::from(format_duration(total))),
                            ),
                    );
                }
                content = content.child(custom);
            }
        }
        if kind == ModKind::Ban {
            let view = cx.entity();
            let mut select = crate::ui::Select::new(
                "mod-ban-delete",
                Some(SharedString::from(modal.delete_seconds.to_string())),
            )
            .full_width()
            .compact(true);
            for seconds in [0, 3600, 86400, 604800, -1] {
                select = select.option(
                    seconds.to_string(),
                    crate::i18n::lookup(&format!("moderation.deleteBanMessagesOptions.{seconds}"))
                        .unwrap_or_default()
                        .to_owned(),
                );
            }
            let select = select.on_change(move |value, _, cx| {
                view.update(cx, |this, cx| {
                    if let Some(modal) = this.message_ui.moderation.as_mut().and_then(|state| state.modal.as_mut()) {
                        if let Ok(seconds) = value.parse() {
                            modal.delete_seconds = seconds;
                            cx.notify();
                        }
                    }
                })
            });
            content = content.child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(8.0))
                    .child(label("moderation.deleteBanMessages"))
                    .child(select)
                    .when(modal.delete_seconds != 0, |d| {
                        d.child(
                            div()
                                .text_size(px(12.0))
                                .text_color(Theme::text_muted())
                                .child(tr("moderation.deleteBanMessagesWarning")),
                        )
                    }),
            );
        }
        if kind != ModKind::Kick {
            content = content.child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(8.0))
                    .child(label("moderation.reasonOptional"))
                    .child(crate::ui::Field::new("mod-reason", &modal.reason).box_height(80.0)),
            );
        }
        let timeout_picked = modal.selected.is_some() || (modal.custom && modal.custom_secs.is_some());
        let show_warning = (kind == ModKind::Timeout && timeout_picked) || kind != ModKind::Timeout;
        if show_warning {
            let (ink, fill) = if kind == ModKind::Ban {
                (tw::red_400(), tw::red_500())
            } else {
                (tw::orange_400(), tw::orange_500())
            };
            content = content.child(
                div()
                    .p(px(12.0))
                    .rounded(px(14.0))
                    .border_1()
                    .border_color(alpha(fill, 0.2))
                    .bg(alpha(fill, 0.1))
                    .w_full()
                    .min_w_0()
                    .flex()
                    .items_center()
                    .gap(px(8.0))
                    .text_color(ink)
                    .child(div().flex_none().mr(px(4.0)).child(icon("icons/solar-danger-triangle-bold-duotone.svg", 20.0, ink)))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .text_size(px(14.0))
                            .font(crate::theme::inter(FontWeight::MEDIUM))
                            .child(SharedString::from(self.mod_warning(modal, &name))),
                    ),
            );
        }
        let apply_disabled = kind == ModKind::Timeout && modal.selected.is_none() && modal.custom_secs.is_none();
        let (apply_bg, apply_hover): (Rgba, Rgba) = if kind == ModKind::Ban {
            (tw::red_600(), tw::red_700())
        } else {
            (tw::orange_600(), tw::orange_700())
        };
        let apply_label = tr(match kind {
            ModKind::Ban => "moderation.banAction",
            ModKind::Kick => "moderation.kickAction",
            ModKind::Timeout => "moderation.timeoutAction",
        });
        let footer = div()
            .px(px(16.0))
            .py(px(12.0))
            .border_t_1()
            .border_color(Theme::border_subtle())
            .flex()
            .items_center()
            .gap(px(8.0))
            .child(
                div()
                    .id("mod-modal-cancel")
                    .flex_1()
                    .h(px(40.0))
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded(px(14.0))
                    .cursor_pointer()
                    .bg(alpha(Theme::surface_inset(), 0.4))
                    .hover(|style| style.bg(Theme::interactive_muted()))
                    .text_size(px(14.0))
                    .font(crate::theme::inter(FontWeight::MEDIUM))
                    .text_color(Theme::text_secondary())
                    .child(tr("moderation.cancel"))
                    .on_click(cx.listener(|this, _, _, cx| {
                        if let Some(state) = this.message_ui.moderation.as_mut() {
                            state.modal = None;
                            cx.notify();
                        }
                    })),
            )
            .child({
                let button = div()
                    .id("mod-modal-apply")
                    .flex_1()
                    .h(px(40.0))
                    .flex()
                    .items_center()
                    .justify_center()
                    .gap(px(6.0))
                    .rounded(px(14.0))
                    .bg(apply_bg)
                    .text_size(px(14.0))
                    .font(crate::theme::inter(FontWeight::SEMIBOLD))
                    .text_color(Theme::text_primary())
                    .child(apply_label);
                if apply_disabled {
                    button.opacity(0.5).cursor_not_allowed()
                } else {
                    button
                        .cursor_pointer()
                        .hover(move |style| style.bg(apply_hover))
                        .on_click(cx.listener(|this, _, _, cx| this.mod_modal_apply(cx)))
                }
            });
        let dismiss = cx.entity();
        Some(
            crate::ui::Dialog::new("mod-modal")
                .priority(230)
                .on_dismiss(move |_, cx| {
                    dismiss.update(cx, |this, cx| {
                        if let Some(state) = this.message_ui.moderation.as_mut() {
                            state.modal = None;
                            cx.notify();
                        }
                    })
                })
                .child(
                    div()
                        .px(px(16.0))
                        .py(px(16.0))
                        .border_b_1()
                        .border_color(Theme::border_subtle())
                        .flex()
                        .flex_col()
                        .gap(px(6.0))
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(8.0))
                                .text_size(px(18.0))
                                .font(crate::theme::inter(FontWeight::SEMIBOLD))
                                .text_color(Theme::text_primary())
                                .child(icon(title_icon, 20.0, icon_ink))
                                .child(tr(title_key)),
                        )
                        .child(
                            div()
                                .text_size(px(14.0))
                                .text_color(Theme::text_muted())
                                .child(SharedString::from(description)),
                        ),
                )
                .child(content)
                .child(footer)
                .into_any_element(),
        )
    }

    pub(super) fn mod_clear_dialog(&mut self, name: &str, clearing: bool, cx: &mut Context<Self>) -> AnyElement {
        use crate::i18n::{format, tr};
        let dismiss = cx.entity();
        crate::ui::ConfirmDialog::new("mod-clear-timeout", tr("moderation.removeTimeout"))
            .icon("icons/solar-restart-bold-duotone.svg")
            .description(format("userDetailsPopover.clearTimeoutConfirm", &[("name", name)]))
            .confirm_label(tr("moderation.removeTimeout"))
            .loading(clearing)
            .cancel_disabled(clearing)
            .priority(230)
            .on_dismiss(move |_, cx| {
                dismiss.update(cx, |this, cx| {
                    if let Some(state) = this.message_ui.moderation.as_mut().filter(|state| !state.clearing) {
                        state.clear_confirm = false;
                        cx.notify();
                    }
                })
            })
            .on_cancel(cx.listener(|this, _, _, cx| {
                if let Some(state) = this.message_ui.moderation.as_mut().filter(|state| !state.clearing) {
                    state.clear_confirm = false;
                    cx.notify();
                }
            }))
            .on_confirm(cx.listener(|this, _, _, cx| this.mod_clear_timeout(cx)))
            .into_any_element()
    }
}
