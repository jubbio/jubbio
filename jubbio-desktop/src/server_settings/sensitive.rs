//! The password / Google / 2FA confirmation shared by "transfer ownership" (OwnershipSettings.tsx) and
//! "delete server" (ServerSettingsPanel.tsx): a password dialog (or a Google sign-in for accounts without a
//! password), then a 2FA code dialog when the backend answers `requires2FA`.
use super::*;
use crate::input::Submit;
use crate::theme::tw;
use crate::ui::{icon, Dialog, Link, OtpInput};
use gpui::FontWeight;
use std::sync::{atomic::{AtomicBool, Ordering}, Arc};

#[derive(Clone)]
pub(crate) enum Purpose {
    Transfer { user: i64 },
    Delete,
}

pub struct Sensitive {
    purpose: Purpose,
    password: Entity<TextInput>,
    code: Entity<TextInput>,
    stage_two_fa: bool,
    two_fa_email: bool,
    backup: bool,
    busy: bool,
    google_busy: bool,
    pending: (Option<String>, Option<String>),
    cancel_google: Option<Arc<AtomicBool>>,
    resend_until: Option<std::time::Instant>,
}

enum Outcome {
    Done,
    NeedsTwoFa(bool),
    Failed(String),
}

fn needs_two_fa(error: &crate::api::ApiError) -> Option<bool> {
    (error.status == Some(400) && error.details["requires2FA"] == true)
        .then(|| error.details["twoFactorMethod"].as_str() == Some("email"))
}

impl Sensitive {
    pub(crate) fn is_busy(&self) -> bool {
        self.busy || self.google_busy
    }
}

impl HomeView {
    pub(crate) fn ss_sensitive_open(&mut self, purpose: Purpose, cx: &mut Context<Self>) {
        let password = cx.new(|cx| {
            TextInput::new(
                crate::i18n::tr(match purpose {
                    Purpose::Delete => "serverSettings.deleteServer.passwordPlaceholder",
                    Purpose::Transfer { .. } => "serverSettings.ownership.passwordPlaceholder",
                }),
                true,
                cx,
            )
            .with_placeholder_alpha(0.6)
        });
        let code = cx.new(|cx| TextInput::new("", false, cx).with_digits_only().with_max_len(6));
        cx.subscribe(&password, |_, _, _: &Edited, cx| cx.notify()).detach();
        cx.subscribe(&password, |this, _, _: &Submit, cx| this.ss_sensitive_submit_password(cx)).detach();
        cx.subscribe(&code, |_, _, _: &Edited, cx| cx.notify()).detach();
        if let Some(state) = self.server_settings.as_mut() {
            state.sensitive = Some(Sensitive {
                purpose,
                password,
                code,
                stage_two_fa: false,
                two_fa_email: false,
                backup: false,
                busy: false,
                google_busy: false,
                pending: (None, None),
                cancel_google: None,
                resend_until: None,
            });
        }
        cx.notify();
    }

    /// Esc / backdrop / cancel. A request in flight keeps the dialog.
    pub(crate) fn ss_sensitive_close(&mut self, cx: &mut Context<Self>) -> bool {
        let Some(state) = self.server_settings.as_mut() else { return false };
        let Some(flow) = state.sensitive.as_mut() else { return false };
        if flow.busy {
            return true;
        }
        if let Some(cancel) = flow.cancel_google.take() {
            cancel.store(true, Ordering::Relaxed);
        }
        state.sensitive = None;
        cx.notify();
        true
    }

    fn ss_sensitive_submit_password(&mut self, cx: &mut Context<Self>) {
        let Some(flow) = self.server_settings.as_ref().and_then(|s| s.sensitive.as_ref()).filter(|f| !f.busy && !f.stage_two_fa)
        else {
            return;
        };
        let password = flow.password.read(cx).text().to_owned();
        if password.is_empty() {
            return;
        }
        self.ss_sensitive_send((Some(password), None), None, cx);
    }

    fn ss_sensitive_google(&mut self, cx: &mut Context<Self>) {
        let Some(flow) = self.server_settings.as_mut().and_then(|s| s.sensitive.as_mut()) else { return };
        if let Some(running) = flow.cancel_google.take() {
            running.store(true, Ordering::Relaxed);
            flow.google_busy = false;
            cx.notify();
            return;
        }
        let attempt = Arc::new(AtomicBool::new(false));
        flow.cancel_google = Some(attempt.clone());
        flow.google_busy = true;
        cx.notify();
        let cancel = attempt.clone();
        let work = cx.background_spawn(async move {
            let api = crate::api::Api::new().map_err(|error| error.to_string())?;
            let flow = crate::google::start_cancellable(cancel.clone())?;
            let code = flow.result.recv_timeout(std::time::Duration::from_secs(3 * 60)).map_err(|_| "timeout".to_string())??;
            if cancel.load(Ordering::Relaxed) {
                return Err("cancelled".to_owned());
            }
            api.google_exchange(&code, &flow.redirect_uri, &flow.verifier).map_err(|error| error.message)
        });
        cx.spawn(async move |this, cx| {
            let result = work.await;
            let _ = this.update(cx, |this, cx| {
                if attempt.load(Ordering::Relaxed) {
                    return;
                }
                if let Some(flow) = this.server_settings.as_mut().and_then(|s| s.sensitive.as_mut()) {
                    flow.cancel_google = None;
                    flow.google_busy = false;
                }
                match result {
                    Ok(token) => this.ss_sensitive_send((None, Some(token)), None, cx),
                    Err(_) => cx.notify(),
                }
            });
        })
        .detach();
    }

    fn ss_sensitive_two_fa_submit(&mut self, cx: &mut Context<Self>) {
        let Some(flow) = self.server_settings.as_ref().and_then(|s| s.sensitive.as_ref()).filter(|f| !f.busy && f.stage_two_fa) else {
            return;
        };
        let need = if flow.backup { 8 } else { 6 };
        let code = flow.code.read(cx).text().to_owned();
        if code.chars().count() != need {
            let message = crate::i18n::format(
                "privacy.twoFAModal.enterDigitCode",
                &[
                    ("length", &need.to_string()),
                    (
                        "type",
                        crate::i18n::tr(if flow.backup { "privacy.twoFAModal.backupType" } else { "privacy.twoFAModal.verificationType" }),
                    ),
                ],
            );
            self.toast(crate::auth::ToastKind::Error, &message, "", cx);
            return;
        }
        let pending = flow.pending.clone();
        self.ss_sensitive_send(pending, Some(code), cx);
    }

    fn ss_sensitive_send(&mut self, creds: (Option<String>, Option<String>), code: Option<String>, cx: &mut Context<Self>) {
        let Some(state) = self.server_settings.as_ref() else { return };
        let (guild, instance) = (state.guild_id.clone(), state.instance);
        let Some(flow) = state.sensitive.as_ref() else { return };
        let purpose = flow.purpose.clone();
        let Some(session) = self.data().map(|data| data.session.clone()) else { return };
        if let Some(flow) = self.server_settings.as_mut().and_then(|s| s.sensitive.as_mut()) {
            flow.busy = true;
            flow.pending = creds.clone();
        }
        cx.notify();
        let (password, google) = creds;
        let target = guild.clone();
        let work = cx.background_spawn(async move {
            let api = crate::app_api::AppApi::for_session(session, 0).map_err(|error| error.message)?;
            let result = match &purpose {
                Purpose::Transfer { user, .. } => api
                    .transfer_ownership(&target, &user.to_string(), password.as_deref(), google.as_deref(), code.as_deref())
                    .map(|body| (body["requires2FA"] == true).then(|| body["twoFactorMethod"].as_str() == Some("email"))),
                Purpose::Delete => crate::rest::guilds::delete_guild(
                    &api,
                    &target,
                    &crate::rest::guilds::DeleteGuildPayload { password, google_id_token: google, two_factor_code: code },
                )
                .map(|response| {
                    (response.requires2_fa == Some(true)).then(|| {
                        matches!(response.two_factor_method, Some(crate::rest::guilds::DeleteGuildResponseTwoFactorMethod::Email))
                    })
                }),
            };
            Ok::<_, String>(match result {
                Ok(Some(email)) => Outcome::NeedsTwoFa(email),
                Ok(None) => Outcome::Done,
                Err(error) => match needs_two_fa(&error) {
                    Some(email) => Outcome::NeedsTwoFa(email),
                    None => Outcome::Failed(error.message),
                },
            })
        });
        cx.spawn(async move |this, cx| {
            let outcome = work.await.unwrap_or_else(Outcome::Failed);
            let _ = this.update(cx, |this, cx| {
                let Some(flow) = this
                    .server_settings
                    .as_mut()
                    .filter(|s| s.guild_id == guild && s.instance == instance)
                    .and_then(|s| s.sensitive.as_mut())
                else {
                    return;
                };
                flow.busy = false;
                let purpose = flow.purpose.clone();
                match outcome {
                    Outcome::NeedsTwoFa(email) => {
                        flow.stage_two_fa = true;
                        flow.two_fa_email = email;
                        flow.backup = false;
                        flow.resend_until = email.then(|| std::time::Instant::now() + std::time::Duration::from_secs(90));
                        let code = flow.code.clone();
                        code.update(cx, |input, cx| input.set_text("", cx));
                    }
                    Outcome::Failed(message) => {
                        let fallback = match purpose {
                            Purpose::Delete => message,
                            Purpose::Transfer { .. } => {
                                if message.is_empty() { crate::i18n::tr("serverSettings.ownership.transferFailed").to_owned() } else { message }
                            }
                        };
                        this.toast(crate::auth::ToastKind::Error, &fallback, "", cx);
                    }
                    Outcome::Done => {
                        if let Some(state) = this.server_settings.as_mut() {
                            state.sensitive = None;
                        }
                        match purpose {
                            Purpose::Delete => {
                                this.toast(crate::auth::ToastKind::Success, crate::i18n::tr("serverSettings.deleteServer.success"), "", cx);
                                this.close_server_settings(cx);
                                this.open_home_by_user(cx);
                            }
                            Purpose::Transfer { .. } => {
                                this.toast(crate::auth::ToastKind::Success, crate::i18n::tr("serverSettings.ownership.transferSuccess"), "", cx);
                                if let Some(os) = this.server_settings.as_mut().and_then(|s| s.ownership.as_mut()) {
                                    os.clear_selection();
                                }
                                // like the web: the panel closes three seconds later
                                cx.spawn(async move |this, cx| {
                                    cx.background_executor().timer(std::time::Duration::from_secs(3)).await;
                                    let _ = this.update(cx, |this, cx| {
                                        if this.server_settings.as_ref().is_some_and(|s| s.instance == instance) {
                                            this.close_server_settings(cx);
                                        }
                                    });
                                })
                                .detach();
                            }
                        }
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn ss_sensitive_toggle_backup(&mut self, cx: &mut Context<Self>) {
        let Some(flow) = self.server_settings.as_mut().and_then(|s| s.sensitive.as_mut()) else { return };
        flow.backup = !flow.backup;
        let (code, max) = (flow.code.clone(), if flow.backup { 8 } else { 6 });
        code.update(cx, |input, cx| {
            input.set_text("", cx);
            input.set_max_len(Some(max));
        });
        cx.notify();
    }

    fn ss_sensitive_resend(&mut self, cx: &mut Context<Self>) {
        let Some(flow) = self.server_settings.as_mut().and_then(|s| s.sensitive.as_mut()) else { return };
        if flow.resend_until.is_some_and(|until| until > std::time::Instant::now()) {
            return;
        }
        flow.resend_until = Some(std::time::Instant::now() + std::time::Duration::from_secs(90));
        self.run_in_background(
            move |api| crate::rest::two_fa::send_email_two_fa_code(&api).map(|_| ()),
            move |this, result, cx| {
                if let Err(error) = result {
                    this.toast(crate::auth::ToastKind::Error, &error.message, "", cx);
                }
                cx.notify();
            },
            cx,
        );
        cx.notify();
    }

    pub(crate) fn ss_sensitive_dialog(&mut self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let name = self.server_settings.as_ref()?.guild_name.clone();
        let has_password = self.data().and_then(|data| data.me.has_password).unwrap_or(true);
        let flow = self.server_settings.as_ref()?.sensitive.as_ref()?;
        if flow.stage_two_fa {
            return Some(self.ss_sensitive_two_fa_dialog(cx));
        }
        let tr = crate::i18n::tr;
        let delete = matches!(flow.purpose, Purpose::Delete);
        let (busy, google_busy) = (flow.busy, flow.google_busy);
        let password = flow.password.clone();
        let filled = !password.read(cx).text().is_empty();
        let prefix = if delete { "serverSettings.deleteServer" } else { "serverSettings.ownership" };
        let key = |suffix: &str| -> String { format!("{prefix}.{suffix}") };
        let lookup = |suffix: &str| crate::i18n::lookup(&key(suffix)).unwrap_or_default();

        let header = if delete {
            div()
                .px(px(16.0))
                .py(px(16.0))
                .border_b_1()
                .border_color(Theme::border_subtle())
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(12.0))
                        .child(
                            div()
                                .size(px(40.0))
                                .rounded_full()
                                .bg(alpha(tw::red_500(), 0.1))
                                .flex()
                                .items_center()
                                .justify_center()
                                .child(icon("icons/solar-trash-bin-trash-bold-duotone.svg", 20.0, tw::red_400())),
                        )
                        .child(
                            div()
                                .child(
                                    div()
                                        .text_size(px(18.0))
                                        .font(crate::theme::inter(FontWeight::SEMIBOLD))
                                        .text_color(Theme::text_primary())
                                        .child(tr("serverSettings.deleteServer.title")),
                                )
                                .child(
                                    div()
                                        .text_size(px(12.0))
                                        .text_color(Theme::text_tertiary())
                                        .child(tr("serverSettings.deleteServer.irreversible")),
                                ),
                        ),
                )
                .child(
                    div()
                        .mt(px(12.0))
                        .text_size(px(14.0))
                        .line_height(px(22.0))
                        .text_color(Theme::text_secondary())
                        .child(
                            div()
                                .flex()
                                .flex_wrap()
                                .gap(px(4.0))
                                .child(
                                    div()
                                        .font(crate::theme::inter(FontWeight::SEMIBOLD))
                                        .child(SharedString::from(name.clone())),
                                )
                                .child(SharedString::from(crate::i18n::format("serverSettings.deleteServer.description", &[("name", "")]))),
                        ),
                )
        } else {
            div()
                .px(px(16.0))
                .py(px(16.0))
                .border_b_1()
                .border_color(Theme::border_subtle())
                .child(
                    div()
                        .text_size(px(18.0))
                        .font(crate::theme::inter(FontWeight::SEMIBOLD))
                        .text_color(Theme::text_primary())
                        .child(tr("serverSettings.ownership.passwordTitle")),
                )
                .child(
                    div()
                        .mt(px(4.0))
                        .text_size(px(14.0))
                        .text_color(Theme::text_tertiary())
                        .child(tr("serverSettings.ownership.passwordDesc")),
                )
        };

        let mut body = div().px(px(16.0)).py(px(16.0)).flex().flex_col().gap(px(16.0));
        if delete {
            let line = |text: &'static str| {
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.0))
                    .child(div().size(px(6.0)).flex_none().rounded_full().bg(alpha(tw::red_400(), 0.6)))
                    .child(tr(text))
            };
            body = body.child(
                div()
                    .p(px(16.0))
                    .rounded(px(14.0))
                    .bg(alpha(tw::red_500(), 0.05))
                    .border_1()
                    .border_color(alpha(tw::red_500(), 0.2))
                    .flex()
                    .gap(px(12.0))
                    .child(
                        div()
                            .mt(px(2.0))
                            .size(px(20.0))
                            .flex_none()
                            .rounded_full()
                            .bg(alpha(tw::red_500(), 0.2))
                            .flex()
                            .items_center()
                            .justify_center()
                            .text_size(px(12.0))
                            .font(crate::theme::inter(FontWeight::BOLD))
                            .text_color(tw::red_500())
                            .child("!"),
                    )
                    .child(
                        div()
                            .flex_1()
                            .child(
                                div()
                                    .mb(px(8.0))
                                    .text_size(px(14.0))
                                    .font(crate::theme::inter(FontWeight::SEMIBOLD))
                                    .text_color(tw::red_400())
                                    .child(tr("serverSettings.deleteServer.warningTitle")),
                            )
                            .child(
                                div()
                                    .flex()
                                    .flex_col()
                                    .gap(px(8.0))
                                    .text_size(px(14.0))
                                    .text_color(Theme::text_secondary())
                                    .child(line("serverSettings.deleteServer.warningRooms"))
                                    .child(line("serverSettings.deleteServer.warningMembers"))
                                    .child(line("serverSettings.deleteServer.warningSettings")),
                            ),
                    ),
            );
        }
        if has_password {
            // Same shared field as the login form's password input (`Field` + `.password()`).
            body = body.child(
                crate::ui::field::Field::new("ss-sensitive-password", &password)
                    .label(SharedString::from(lookup("passwordLabel").to_owned()))
                    .icon("icons/solar-lock-password-bold-duotone.svg")
                    .password(),
            );
        } else {
            body = body.child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(12.0))
                    .child(div().text_size(px(14.0)).text_color(Theme::text_secondary()).child(SharedString::from(lookup("googleVerifyDesc").to_owned())))
                    .child(
                        div()
                            .id("ss-sensitive-google")
                            .w_full()
                            .h(px(44.0))
                            .flex()
                            .items_center()
                            .justify_center()
                            .gap(px(12.0))
                            .rounded(px(14.0))
                            .border_1()
                            .border_color(Theme::border_default())
                            .bg(alpha(Theme::surface_overlay(), 0.5))
                            .cursor_pointer()
                            .hover(|s| s.bg(Theme::interactive_hover()))
                            .when(google_busy, |d| d.opacity(0.7))
                            .on_click(cx.listener(|this, _, _, cx| this.ss_sensitive_google(cx)))
                            .child(gpui::img("icons/google.svg").size(px(18.0)))
                            .child(
                                div()
                                    .text_size(px(14.0))
                                    .font(crate::theme::inter(FontWeight::MEDIUM))
                                    .text_color(Theme::text_primary())
                                    .child(tr(if google_busy { "privacy.linking" } else { "auth.google.continueWith" })),
                            ),
                    ),
            );
        }

        let footer_button = |id: &'static str, label: SharedString, primary: bool, disabled: bool| {
            let base = div()
                .id(id)
                .flex_1()
                .h(px(40.0))
                .flex()
                .items_center()
                .justify_center()
                .rounded(px(14.0))
                .text_size(px(14.0))
                .child(label);
            let base = if primary {
                base.font(crate::theme::inter(FontWeight::SEMIBOLD))
                    .bg(if disabled { Theme::surface_inset() } else { tw::red_500() })
                    .text_color(if disabled { Theme::text_tertiary() } else { Theme::text_primary() })
            } else {
                base.font(crate::theme::inter(FontWeight::MEDIUM))
                    .bg(alpha(Theme::surface_inset(), 0.4))
                    .border_1()
                    .border_color(Theme::border_subtle())
                    .text_color(Theme::text_secondary())
            };
            if disabled { base.cursor_not_allowed().opacity(if primary { 1.0 } else { 0.5 }) } else {
                base.cursor_pointer().hover(move |s| if primary { s.bg(tw::red_600()) } else { s.bg(Theme::interactive_muted()) })
            }
        };
        let footer = div()
            .px(px(16.0))
            .py(px(12.0))
            .border_t_1()
            .border_color(Theme::border_subtle())
            .flex()
            .gap(px(12.0))
            .child(
                footer_button(
                    "ss-sensitive-cancel",
                    SharedString::from(lookup(if delete { "cancel" } else { "cancelButton" }).to_owned()),
                    false,
                    busy || google_busy && false,
                )
                .on_click(cx.listener(|this, _, _, cx| {
                    this.ss_sensitive_close(cx);
                })),
            )
            .when(has_password, |row| {
                row.child(
                    footer_button(
                        "ss-sensitive-confirm",
                        SharedString::from(
                            lookup(if busy { if delete { "deleting" } else { "verifying" } } else { "confirm" }).to_owned(),
                        ),
                        true,
                        !filled || busy,
                    )
                    .on_click(cx.listener(|this, _, _, cx| this.ss_sensitive_submit_password(cx))),
                )
            });
        let close = cx.entity();
        Some(
            Dialog::new("ss-sensitive")
                .priority(240)
                .max_width(448.0)
                .on_dismiss(move |_, cx| {
                    close.update(cx, |this, cx| {
                        this.ss_sensitive_close(cx);
                    })
                })
                .child(header)
                .child(body)
                .child(footer)
                .into_any_element(),
        )
    }

    fn ss_sensitive_two_fa_dialog(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let tr = crate::i18n::tr;
        let flow = self.server_settings.as_ref().unwrap().sensitive.as_ref().unwrap();
        let (backup, busy, email) = (flow.backup, flow.busy, flow.two_fa_email);
        let code = flow.code.clone();
        let (title, desc) = if backup {
            ("privacy.twoFAModal.backupCodeVerification", "privacy.twoFAModal.backupCodeDesc")
        } else if email {
            ("privacy.twoFAModal.emailVerification", "privacy.twoFAModal.emailCodeDesc")
        } else {
            ("privacy.twoFAModal.twoFAVerification", "privacy.twoFAModal.appCodeDesc")
        };
        let left = flow
            .resend_until
            .map(|until| until.saturating_duration_since(std::time::Instant::now()).as_secs_f64().ceil() as i64)
            .unwrap_or(0);
        let need = if backup { 8 } else { 6 };
        let complete = code.read(cx).text().chars().count() == need;
        let muted = |text: String| div().text_color(Theme::text_muted()).child(SharedString::from(text));
        let close = cx.entity();
        let mut helper = div().flex().flex_col().items_center().gap(px(4.0)).text_size(px(13.0));
        if email && !backup {
            helper = helper.child(
                div()
                    .flex()
                    .gap(px(4.0))
                    .child(muted(tr("privacy.twoFAModal.codeNotReceived").to_owned()))
                    .child(if left > 0 {
                        muted(crate::i18n::format("privacy.twoFAModal.resendCooldown", &[("seconds", &left.to_string())])).into_any_element()
                    } else {
                        Link::new("ss-sensitive-resend", tr("privacy.twoFAModal.resendCode"))
                            .size(13.0)
                            .color(Theme::accent_primary_text())
                            .on_click(cx.listener(|this, _, _, cx| this.ss_sensitive_resend(cx)))
                            .into_any_element()
                    }),
            );
        }
        if !email || backup {
            helper = helper.child(
                div()
                    .flex()
                    .gap(px(4.0))
                    .child(muted(
                        tr(if backup { "privacy.twoFAModal.canAccessApp" } else { "privacy.twoFAModal.cantAccessApp" }).to_owned(),
                    ))
                    .child(
                        Link::new(
                            "ss-sensitive-backup",
                            tr(if backup { "privacy.twoFAModal.useNormalCode" } else { "privacy.twoFAModal.useBackupCode" }),
                        )
                        .size(13.0)
                        .color(Theme::accent_primary_text())
                        .on_click(cx.listener(|this, _, _, cx| this.ss_sensitive_toggle_backup(cx))),
                    ),
            );
        }
        Dialog::new("ss-sensitive-2fa")
            .priority(240)
            .plain()
            .on_dismiss(move |_, cx| {
                close.update(cx, |this, cx| {
                    this.ss_sensitive_close(cx);
                })
            })
            .child(
                div()
                    .px(px(20.0))
                    .pt(px(20.0))
                    .pb(px(16.0))
                    .flex()
                    .flex_col()
                    .gap(px(6.0))
                    .child(crate::ui::dialog::dialog_title(tr(title), 18.0))
                    .child(crate::ui::dialog::dialog_description(tr(desc), 13.0)),
            )
            .child(
                div()
                    .px(px(20.0))
                    .pb(px(20.0))
                    .flex()
                    .flex_col()
                    .items_center()
                    .gap(px(20.0))
                    .when(busy, |d| d.opacity(0.6))
                    .child(OtpInput::new(&code, need))
                    .child(helper),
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
                        crate::ui::Btn::new("ss-sensitive-verify", tr(if busy { "auth.otp.verifying" } else { "auth.otp.verify" }))
                            .disabled(!complete)
                            .loading(busy)
                            .on_click(cx.listener(|this, _, _, cx| this.ss_sensitive_two_fa_submit(cx))),
                    ),
            )
            .into_any_element()
    }

    /// The red "Sunucuyu Sil" row under the navigation (`renderDeleteButton`).
    pub(crate) fn ss_delete_server_row(&self, cx: &mut Context<Self>) -> AnyElement {
        div()
            .id("ss-delete-server")
            .w_full()
            .flex()
            .items_center()
            .gap(px(10.0))
            .p(px(6.0))
            .rounded(px(6.0))
            .border_1()
            .border_color(alpha(tw::red_500(), 0.3))
            .bg(alpha(tw::red_500(), 0.05))
            .cursor_pointer()
            .hover(|s| s.bg(alpha(tw::red_500(), 0.15)))
            .child(
                div()
                    .size(px(28.0))
                    .flex_none()
                    .rounded(px(6.0))
                    .bg(alpha(tw::red_500(), 0.2))
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(icon("icons/solar-trash-bin-trash-bold-duotone.svg", 16.0, tw::red_400())),
            )
            .child(
                div()
                    .flex_1()
                    .truncate()
                    .text_size(px(14.0))
                    .font(crate::theme::inter(FontWeight::MEDIUM))
                    .text_color(tw::red_400())
                    .child(crate::i18n::tr("serverSettings.deleteServer.button")),
            )
            .on_click(cx.listener(|this, _, _, cx| this.ss_sensitive_open(Purpose::Delete, cx)))
            .into_any_element()
    }
}
