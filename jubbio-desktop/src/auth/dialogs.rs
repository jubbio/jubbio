//! Auth dialogs (`auth_dialogs.slint`): OTP, 2FA, Google birth date, Google account link, legal text,
//! birth-date calendar, and the toasts of `toast.slint`.
use super::{mmss, Field as Which, OtpPurpose};
use crate::dates;
use crate::home::HomeView;
use crate::theme::{alpha, tw, Theme};
use crate::ui::dialog::{dialog_body, dialog_description, dialog_footer, dialog_header, dialog_title};
use crate::ui::{icon, Btn, Dialog, DialogButton, Field, Link, OtpInput};
use gpui::{div, prelude::*, px, AnyElement, Context, FontWeight, SharedString, Window};
use std::time::Instant;

fn s(text: &str) -> SharedString {
    SharedString::from(text.to_owned())
}

fn icon_tile(path: &'static str, size: f32, glyph: f32, radius: f32) -> impl IntoElement {
    div()
        .size(px(size))
        .flex_none()
        .flex()
        .items_center()
        .justify_center()
        .rounded(px(radius))
        .bg(Theme::accent_subtle())
        .child(icon(path, glyph, Theme::accent_primary_text()))
}

fn centered(child: impl IntoElement) -> impl IntoElement {
    div().w_full().flex().justify_center().child(child)
}

impl HomeView {
    pub(super) fn auth_dialogs(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let mut out = Vec::new();
        if self.auth.otp.is_some() {
            out.push(self.otp_dialog(cx));
        }
        if self.auth.tfa.is_some() {
            out.push(self.tfa_dialog(cx));
        }
        if self.auth.gbirth.is_some() {
            out.push(self.gbirth_dialog(cx));
        }
        if self.auth.glink.is_some() {
            out.push(self.glink_dialog(cx));
        }
        if self.auth.legal.is_some() {
            out.push(self.legal_dialog(cx));
        }
        out.extend(self.calendar_dialog(window, cx));
        out
    }

    fn otp_dialog(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let otp = self.auth.otp.as_ref().unwrap();
        let now = Instant::now();
        let left = otp.expires_at.saturating_duration_since(now).as_secs_f64().ceil() as i64;
        let expired = left <= 0;
        let can_resend = now >= otp.resend_at;
        let (title, email, busy, resending) = (otp.title, otp.email.clone(), otp.busy, otp.resending);
        let complete = self.auth.o_code.read(cx).text().chars().count() == 6;

        let countdown = if expired {
            s(crate::i18n::tr("auth.otp.codeExpired"))
        } else {
            SharedString::from(crate::i18n::format("auth.otp.codeExpiresIn", &[("time", &mmss(left))]))
        };

        Dialog::new("otp-dialog")
            .on_dismiss(cx.listener_dismiss(|this, cx| {
                this.auth.otp = None;
                cx.notify();
            }))
            .child(
                dialog_header()
                    .child(centered(icon_tile(
                        "icons/solar-letter-bold-duotone.svg",
                        56.0,
                        28.0,
                        16.0,
                    )))
                    .child(div().h(px(16.0)))
                    .child(dialog_title(title, 20.0).text_center())
                    .child(div().h(px(8.0)))
                    .child(
                        div()
                            .w_full()
                            .flex()
                            .justify_center()
                            .gap(px(4.0))
                            .text_size(px(14.0))
                            .child(
                                div()
                                    .font(crate::theme::inter(FontWeight::MEDIUM))
                                    .text_color(Theme::accent_primary_text())
                                    .child(s(&email)),
                            )
                            .child(
                                div()
                                    .text_color(Theme::text_tertiary())
                                    .child(s(crate::i18n::tr("auth.otp.enterCodeSent"))),
                            ),
                    ),
            )
            .child(
                dialog_body()
                    .child(centered(OtpInput::new(&self.auth.o_code, 6)))
                    .child(
                        div()
                            .w_full()
                            .text_center()
                            .text_size(px(14.0))
                            .text_color(if expired { tw::red_400() } else { Theme::text_tertiary() })
                            .child(countdown),
                    )
                    .child(
                        div()
                            .w_full()
                            .flex()
                            .items_center()
                            .justify_center()
                            .gap(px(4.0))
                            .text_size(px(14.0))
                            .text_color(Theme::text_muted())
                            .child(s(crate::i18n::tr("auth.otp.didntReceiveCode")))
                            .child(if can_resend {
                                Link::new(
                                    "otp-resend",
                                    if resending {
                                        crate::i18n::tr("auth.sending")
                                    } else {
                                        crate::i18n::tr("auth.otp.resend")
                                    },
                                )
                                .color(Theme::accent_primary_text())
                                .on_click(cx.listener(|this, _, _, cx| this.otp_resend(cx)))
                                .into_any_element()
                            } else {
                                div()
                                    .child(s(crate::i18n::tr("auth.otp.pleaseWait")))
                                    .into_any_element()
                            }),
                    ),
            )
            .child(
                dialog_footer()
                    .child(
                        DialogButton::new("otp-cancel", crate::i18n::tr("common.cancel")).on_click(cx.listener(
                            |this, _, _, cx| {
                                this.auth.otp = None;
                                cx.notify();
                            },
                        )),
                    )
                    .child(
                        DialogButton::new(
                            "otp-verify",
                            if busy {
                                crate::i18n::tr("auth.otp.verifying")
                            } else {
                                crate::i18n::tr("auth.otp.verify")
                            },
                        )
                        .primary()
                        .disabled(!complete || expired)
                        .busy(busy)
                        .on_click(cx.listener(|this, _, _, cx| this.otp_verify(cx))),
                    ),
            )
            .into_any_element()
    }

    fn tfa_dialog(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let tfa = self.auth.tfa.as_ref().unwrap();
        let (backup, busy, email_method) = (tfa.backup, tfa.busy, tfa.method == "email");
        let (title, desc) = if backup {
            (
                crate::i18n::tr("privacy.twoFAModal.backupCodeVerification"),
                crate::i18n::tr("privacy.twoFAModal.backupCodeDesc"),
            )
        } else if email_method {
            (
                crate::i18n::tr("auth.emailVerification"),
                crate::i18n::tr("privacy.twoFAModal.emailCodeDesc"),
            )
        } else {
            (
                crate::i18n::tr("privacy.twoFAModal.twoFAVerification"),
                crate::i18n::tr("privacy.twoFAModal.appCodeDesc"),
            )
        };
        let left = tfa
            .resend_at
            .map(|t| t.saturating_duration_since(Instant::now()).as_secs_f64().ceil() as i64)
            .unwrap_or(0);
        let resend_label = if left > 0 {
            crate::i18n::format("privacy.twoFAModal.resendCooldown", &[("seconds", &left.to_string())])
        } else {
            crate::i18n::tr("auth.otp.resend").to_owned()
        };
        let need = if backup { 8 } else { 6 };
        let complete = self.auth.t_code.read(cx).text().chars().count() == need;

        Dialog::new("tfa-dialog")
            .plain()
            .on_dismiss(cx.listener_dismiss(|this, cx| {
                this.auth.tfa = None;
                cx.notify();
            }))
            .child(
                dialog_header()
                    .pt(px(20.0))
                    .pb(px(16.0))
                    .gap(px(6.0))
                    .child(dialog_title(title, 18.0))
                    .child(dialog_description(desc, 13.0).text_color(Theme::muted_foreground())),
            )
            .child(
                dialog_body()
                    .pb(px(20.0))
                    .items_center()
                    .child(OtpInput::new(&self.auth.t_code, need))
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .items_center()
                            .gap(px(4.0))
                            .text_size(px(13.0))
                            .text_color(Theme::text_muted())
                            .when(email_method && !backup, |c| {
                                c.child(
                                    div()
                                        .flex()
                                        .gap(px(4.0))
                                        .child(s(crate::i18n::tr("auth.otp.didntReceiveCode")))
                                        .child(
                                            Link::new("tfa-resend", resend_label)
                                                .size(13.0)
                                                .color(Theme::accent_primary_text())
                                                .on_click(cx.listener(move |this, _, _, cx| {
                                                    if left <= 0 {
                                                        this.tfa_resend(cx);
                                                    }
                                                })),
                                        ),
                                )
                            })
                            .child(
                                div()
                                    .flex()
                                    .gap(px(4.0))
                                    .child(s(if backup {
                                        crate::i18n::tr("privacy.twoFAModal.canAccessApp")
                                    } else {
                                        crate::i18n::tr("privacy.twoFAModal.cantAccessApp")
                                    }))
                                    .child(
                                        Link::new(
                                            "tfa-toggle",
                                            if backup {
                                                crate::i18n::tr("privacy.twoFAModal.useNormalCode")
                                            } else {
                                                crate::i18n::tr("privacy.twoFAModal.useBackupCode")
                                            },
                                        )
                                        .size(13.0)
                                        .color(Theme::accent_primary_text())
                                        .on_click(cx.listener(|this, _, _, cx| this.tfa_toggle_backup(cx))),
                                    ),
                            ),
                    ),
            )
            .child(
                div()
                    .w_full()
                    .px(px(20.0))
                    .py(px(16.0))
                    .border_t_1()
                    .border_color(Theme::border_subtle())
                    .bg(alpha(Theme::surface_base(), 0.5))
                    .child(
                        Btn::new(
                            "tfa-verify",
                            if busy {
                                crate::i18n::tr("auth.otp.verifying")
                            } else {
                                crate::i18n::tr("auth.otp.verify")
                            },
                        )
                        .disabled(!complete)
                        .disabled_reason(if backup {
                            crate::i18n::tr("privacy.twoFADisable.enterBackupCode")
                        } else {
                            crate::i18n::tr("drawers.twoFAEnable.enter6DigitCode")
                        })
                        .loading(busy)
                        .on_click(cx.listener(|this, _, _, cx| this.tfa_verify(cx))),
                    ),
            )
            .into_any_element()
    }

    fn gbirth_dialog(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let birth = self.auth.gbirth.as_ref().unwrap();
        let message = if birth.message.is_empty() {
            crate::i18n::tr("auth.google.birthDateDescription").to_owned()
        } else {
            birth.message.clone()
        };
        let (date, busy) = (birth.date, birth.busy);
        let error = date.and_then(dates::birth_error).unwrap_or_default();
        let valid = date.is_some() && error.is_empty();

        Dialog::new("gbirth-dialog")
            .on_dismiss(cx.listener_dismiss(|this, cx| {
                this.auth.gbirth = None;
                this.auth.google_id_token = None;
                cx.notify();
            }))
            .child(
                dialog_header()
                    .child(centered(icon_tile("icons/lucide-cake.svg", 56.0, 28.0, 16.0)))
                    .child(div().h(px(16.0)))
                    .child(dialog_title(crate::i18n::tr("auth.google.birthDateTitle"), 20.0).text_center())
                    .child(div().h(px(8.0)))
                    .child(dialog_description(message, 14.0).text_center()),
            )
            .child(
                dialog_body().gap(px(16.0)).child(
                    div()
                        .w_full()
                        .flex()
                        .flex_col()
                        .gap(px(8.0))
                        .child(
                            div()
                                .flex()
                                .text_size(px(14.0))
                                .font(crate::theme::inter(FontWeight::MEDIUM))
                                .child(
                                    div()
                                        .text_color(Theme::text_secondary())
                                        .child(s(crate::i18n::tr("auth.birthDate"))),
                                )
                                .child(div().text_color(alpha(tw::red_500(), 0.9)).child("*")),
                        )
                        .child(
                            div()
                                .id("gb-date")
                                .relative()
                                .child(crate::ui::anchor::surface_probe("gb-date"))
                                .w_full()
                                .h(px(40.0))
                                .px(px(12.0))
                                .flex()
                                .items_center()
                                .gap(px(8.0))
                                .rounded(px(8.0))
                                .border_1()
                                .border_color(Theme::border())
                                .bg(alpha(Theme::surface_inset(), 0.4))
                                .cursor_pointer()
                                .on_click(cx.listener(|this, _, _, cx| this.open_calendar(1, cx)))
                                .child(icon(
                                    "icons/solar-calendar-bold-duotone.svg",
                                    16.0,
                                    Theme::text_tertiary(),
                                ))
                                .child(
                                    div()
                                        .text_size(px(14.0))
                                        .text_color(if date.is_some() {
                                            Theme::text_primary()
                                        } else {
                                            Theme::text_muted()
                                        })
                                        .child(match date {
                                            Some(d) => SharedString::from(dates::long_label(d)),
                                            None => s(crate::i18n::tr("auth.selectDate")),
                                        }),
                                ),
                        )
                        .children((!error.is_empty()).then(|| {
                            div()
                                .text_size(px(14.0))
                                .text_color(Theme::destructive())
                                .child(s(&error))
                        })),
                ),
            )
            .child(
                dialog_footer()
                    .child(
                        DialogButton::new("gb-cancel", crate::i18n::tr("common.cancel")).on_click(cx.listener(
                            |this, _, _, cx| {
                                this.auth.gbirth = None;
                                this.auth.google_id_token = None;
                                cx.notify();
                            },
                        )),
                    )
                    .child(
                        DialogButton::new(
                            "gb-submit",
                            if busy {
                                crate::i18n::tr("auth.sending")
                            } else {
                                crate::i18n::tr("common.continue")
                            },
                        )
                        .primary()
                        .disabled(!valid)
                        .busy(busy)
                        .on_click(cx.listener(|this, _, _, cx| this.gbirth_submit(cx))),
                    ),
            )
            .into_any_element()
    }

    fn glink_dialog(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let link = self.auth.glink.as_ref().unwrap();
        let message = if link.message.is_empty() {
            crate::i18n::tr("auth.google.linkDescription").to_owned()
        } else {
            link.message.clone()
        };
        let (error, busy) = (link.error.clone(), link.busy);
        let empty = self.auth.gl_password.read(cx).text().is_empty();

        Dialog::new("glink-dialog")
            .on_dismiss(cx.listener_dismiss(|this, cx| {
                this.auth.glink = None;
                this.auth.google_id_token = None;
                cx.notify();
            }))
            .child(
                dialog_header().child(
                    div()
                        .flex()
                        .gap(px(16.0))
                        .child(icon_tile("icons/solar-link-bold-duotone.svg", 48.0, 24.0, 16.0))
                        .child(
                            div()
                                .flex_1()
                                .flex()
                                .flex_col()
                                .gap(px(4.0))
                                .child(dialog_title(crate::i18n::tr("auth.google.linkTitle"), 18.0))
                                .child(dialog_description(message, 14.0)),
                        ),
                ),
            )
            .child(
                dialog_body().gap(px(16.0)).child(
                    Field::new("gl-password", &self.auth.gl_password)
                        .label(crate::i18n::tr("auth.password"))
                        .required()
                        .icon("icons/solar-lock-password-bold-duotone.svg")
                        .error(error)
                        .password(),
                ),
            )
            .child(
                dialog_footer()
                    .child(
                        DialogButton::new("gl-cancel", crate::i18n::tr("common.cancel")).on_click(cx.listener(
                            |this, _, _, cx| {
                                this.auth.glink = None;
                                this.auth.google_id_token = None;
                                cx.notify();
                            },
                        )),
                    )
                    .child(
                        DialogButton::new(
                            "gl-submit",
                            if busy {
                                crate::i18n::tr("auth.google.linking")
                            } else {
                                crate::i18n::tr("auth.google.linkConfirm")
                            },
                        )
                        .primary()
                        .disabled(empty)
                        .busy(busy)
                        .on_click(cx.listener(|this, _, _, cx| this.glink_submit(cx))),
                    ),
            )
            .into_any_element()
    }

    fn legal_dialog(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let (title, body) = self.auth.legal.clone().unwrap();
        Dialog::new("legal-dialog")
            .max_width(896.0)
            .on_dismiss(cx.listener_dismiss(|this, cx| {
                this.auth.legal = None;
                cx.notify();
            }))
            .child(
                div()
                    .w_full()
                    .h(px(57.0))
                    .flex_none()
                    .pl(px(16.0))
                    .pr(px(48.0))
                    .flex()
                    .items_center()
                    .border_b_1()
                    .border_color(Theme::border_subtle())
                    .text_size(px(18.0))
                    .font(crate::theme::inter(FontWeight::SEMIBOLD))
                    .text_color(Theme::text_primary())
                    .child(s(&title)),
            )
            .child(
                div()
                    .id("legal-scroll")
                    .w_full()
                    .h(px(420.0))
                    .overflow_y_scroll()
                    .p(px(16.0))
                    .text_size(px(14.0))
                    .text_color(Theme::text_secondary())
                    .child(s(&body)),
            )
            .into_any_element()
    }

    fn calendar_dialog(&self, window: &Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        const CALENDAR_WIDTH: f32 = 340.0;
        let cal = self.auth.calendar.as_ref()?;
        let (key, priority) = if cal.target == 0 { ("birth-date", 30) } else { ("gb-date", 220) };
        let field = crate::ui::anchor::bounds(key)?;
        let viewport = window.viewport_size();
        let gap = px(6.0);
        let above = field.top() - gap - px(40.0);
        let below = viewport.height - field.bottom() - gap - px(8.0);
        let left = field.center().x - px(CALENDAR_WIDTH / 2.0);
        let (position, anchor, available) = if above >= px(160.0) || above >= below {
            (gpui::point(left, field.top() - gap), gpui::Corner::BottomLeft, above)
        } else {
            (gpui::point(left, field.bottom() + gap), gpui::Corner::TopLeft, below)
        };

        let (y, m) = cal.view;
        let selected = if cal.target == 0 {
            self.auth.reg_date
        } else {
            self.auth.gbirth.as_ref().and_then(|g| g.date)
        };
        let max = dates::max_birth_date();
        let min = dates::min_birth_date();
        let (month_view, jump_view, pick_view) = (cx.entity(), cx.entity(), cx.entity());
        let calendar = jubbio_ui::Calendar::new("auth-calendar", y, m, SharedString::from(dates::caption(y, m)))
            .weekdays((0..7).map(|d| SharedString::from(dates::weekday_label(d))).collect())
            .month_names(
                (1..=12)
                    .map(|month| {
                        SharedString::from(
                            dates::label(dates::Ymd { y: 2024, m: month, d: 1 }, dates::DateStyle::MonthYear)
                                .split_whitespace()
                                .next()
                                .unwrap_or("")
                                .to_owned(),
                        )
                    })
                    .collect(),
            )
            .min(Some(jubbio_ui::CalendarDate::new(min.y, min.m, min.d)))
            .max(Some(jubbio_ui::CalendarDate::new(max.y, max.m, max.d)))
            .selected(selected.map(|d| jubbio_ui::CalendarDate::new(d.y, d.m, d.d)))
            .on_month(move |delta, _, cx| month_view.update(cx, |this, cx| this.shift_month(*delta, cx)))
            .on_jump(move |target, _, cx| {
                jump_view.update(cx, |this, cx| {
                    if let Some(cal) = this.auth.calendar.as_mut() {
                        cal.view = (*target).max((min.y, min.m)).min((max.y, max.m));
                    }
                    cx.notify();
                });
            })
            .on_select(move |date, _, cx| {
                pick_view.update(cx, |this, cx| this.pick_date(date.year, date.month, date.day, cx))
            });

        Some(crate::ui::popover(position)
            .anchor(anchor)
            .width(px(CALENDAR_WIDTH))
            .priority(priority)
            .on_dismiss(cx.listener_dismiss(|this, cx| {
                this.auth.calendar = None;
                cx.notify();
            }))
            .child(
                div()
                    .id("auth-calendar-scroll")
                    .max_h((available - px(2.0)).max(px(0.0)))
                    .overflow_y_scroll()
                    .p(px(12.0))
                    .child(centered(calendar)),
            )
            .into_any_element())
    }

    pub(crate) fn auth_toasts(&mut self, cx: &mut Context<Self>) -> AnyElement {
        self.toast_host(cx).into_any_element()
    }
}

/// `cx.listener` for closures that take no event (dialog dismissal).
trait ListenerDismiss {
    fn listener_dismiss(
        &self,
        f: impl Fn(&mut HomeView, &mut Context<HomeView>) + 'static,
    ) -> impl Fn(&mut Window, &mut gpui::App) + 'static;
}

impl ListenerDismiss for Context<'_, HomeView> {
    fn listener_dismiss(
        &self,
        f: impl Fn(&mut HomeView, &mut Context<HomeView>) + 'static,
    ) -> impl Fn(&mut Window, &mut gpui::App) + 'static {
        let this = self.entity();
        move |_, cx| {
            this.update(cx, |view, cx| f(view, cx));
        }
    }
}

#[allow(dead_code)]
fn _unused(_: Which, _: OtpPurpose) {}
