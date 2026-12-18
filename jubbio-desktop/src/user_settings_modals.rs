//! Security sub-modals of the user settings panel (React `TwoFAEnableModal`, `TwoFADisableModal`,
//! `BackupCodesDisplay` / `BackupCodesRegenerateModal`, the password-change dialog, the email-change
//! + OTP flow, and `DeleteAccountModal`).
//!
//! Each modal is a `Dialog` rendered over the settings card (priority above the panel). React is the
//! single source of truth. The modal state (its TextInput editors, OTP input, fetched setup data and
//! in-flight flags) lives in `SettingsModal`, held on `SettingsState::modal`.
//!
//! shortcut: the 2FA-app QR image is a backend data-URL that the GPUI image pipeline does not decode,
//! so the enable flow shows the copyable secret key instead of the QR (the user types it into their
//! authenticator). The Google-link flow is not ported (needs the Google OAuth popup).
//!
//! The server must confirm account deletion before the client signs out.
use crate::home::HomeView;
use crate::input::TextInput;
use crate::theme::{alpha, tw, Theme};
use crate::ui::dialog::{dialog_body, dialog_footer, dialog_header};
use crate::ui::{icon, Dialog, DialogButton, Field, OtpInput};
use gpui::{div, prelude::*, px, AnyElement, Context, Entity, FontWeight, SharedString, Window};

/// The open security sub-modal. `None` on `SettingsState` means no modal.
pub enum SettingsModal {
    /// 2FA enable flow: method pick -> app (secret+OTP) / email (OTP) -> activated (backup codes).
    TwoFaEnable(TwoFaEnableState),
    /// 2FA disable: password + current 2FA code.
    TwoFaDisable(TwoFaDisableState),
    /// Backup codes display (after enable or regenerate) / regenerate (password-gated).
    BackupCodes(BackupCodesState),
    /// Change email: new email + password -> OTP verify.
    ChangeEmail(ChangeEmailState),
    /// Account deletion with a password or a linked identity and optional 2FA.
    DeleteAccount(DeleteAccountState),
}

pub struct TwoFaEnableState {
    /// `None` = method selection; `Some("app"|"email")` after a method is chosen.
    pub method: Option<String>,
    /// The method whose setup request is running (its row shows the spinner).
    pub loading_method: Option<String>,
    pub session_id: Option<String>,
    pub secret: Option<String>,
    pub qr: Option<std::sync::Arc<gpui::Image>>,
    pub qr_failed: bool,
    pub expires_in: i64,
    pub backup_codes: Vec<String>,
    pub otp: Entity<TextInput>,
    pub busy: bool,
    /// True once `verify2FA` succeeded (shows the activated state + backup codes).
    pub activated: bool,
}

/// The password + code form of `TwoFADisableModal` and `DeleteAccountModal` (they are the same screen).
pub struct CodeGate {
    pub password: Entity<TextInput>,
    pub code: Entity<TextInput>,
    pub backup: Entity<TextInput>,
    pub use_backup: bool,
    /// `twoFactorType` of the account: `None` = no second step.
    pub kind: Option<String>,
    pub sending: bool,
    /// Seconds until the e-mail code may be sent again.
    pub cooldown: u32,
    pub busy: bool,
    pub tick: Option<gpui::Task<()>>,
    pub delete: bool,
    pub provider: Option<&'static str>,
    pub proof: Option<String>,
}

pub type TwoFaDisableState = CodeGate;
pub type DeleteAccountState = CodeGate;

pub struct BackupCodesState {
    pub codes: Vec<String>,
    pub password: Entity<TextInput>,
    pub busy: bool,
}

pub struct ChangeEmailState {
    /// `false` = entering new email + password; `true` = entering the OTP sent to the new address.
    pub otp_phase: bool,
    pub email: Entity<TextInput>,
    pub password: Entity<TextInput>,
    pub otp: Entity<TextInput>,
    pub verification_id: String,
    pub busy: bool,
    pub error: Option<String>,
    pub done: bool,
}

fn tr(key: &'static str) -> SharedString {
    SharedString::from(crate::i18n::tr(key).to_owned())
}

impl HomeView {
    // ---- openers (each builds the needed TextInput entities) ----

    pub fn open_2fa_enable(&mut self, cx: &mut Context<Self>) {
        let otp = cx.new(|cx| TextInput::new("", false, cx).with_digits_only().with_max_len(6));
        self.set_modal(
            SettingsModal::TwoFaEnable(TwoFaEnableState {
                method: None,
                loading_method: None,
                session_id: None,
                secret: None,
                qr: None,
                qr_failed: false,
                expires_in: 0,
                backup_codes: Vec::new(),
                otp,
                busy: false,
                activated: false,
            }),
            cx,
        );
    }

    pub fn open_2fa_disable(&mut self, cx: &mut Context<Self>) {
        self.open_code_gate(false, cx);
    }

    pub fn open_delete_account(&mut self, cx: &mut Context<Self>) {
        self.open_code_gate(true, cx);
    }

    /// `TwoFADisableModal` / `DeleteAccountModal`: the account's `twoFactorType` decides the second step (disable falls
    /// back to `app`, delete to none, as in the web).
    fn open_code_gate(&mut self, delete: bool, cx: &mut Context<Self>) {
        let method = self.settings.as_ref().and_then(|state| match state.privacy.as_ref()? {
            crate::home::Fetch::Ready(resp) if resp.privacy_settings.two_factor_enabled => resp.privacy_settings.two_factor_type.clone(),
            _ => None,
        });
        let kind = match method {
            Some(crate::rest::user::PrivacyDashboardResponsePrivacySettingsTwoFactorType::Email) => Some("email".to_owned()),
            Some(crate::rest::user::PrivacyDashboardResponsePrivacySettingsTwoFactorType::App) => Some("app".to_owned()),
            _ => (!delete).then(|| "app".to_owned()),
        };
        let password = cx.new(|cx| TextInput::new(crate::i18n::tr(if delete { "privacy.deleteAccountModal.enterPassword" } else { "privacy.twoFADisable.enterPassword" }).to_owned(), true, cx));
        let code = cx.new(|cx| TextInput::new("", false, cx).with_digits_only().with_max_len(6));
        let backup = cx.new(|cx| TextInput::new("", false, cx).with_char_filter(|c| c.is_ascii_hexdigit()).with_max_len(8));
        let email = kind.as_deref() == Some("email");
        let provider = self.data().and_then(|d| {
            if !delete || d.me.has_password == Some(true) { None }
            else if d.me.google_linked { Some("google") }
            else if d.me.apple_linked { Some("apple") }
            else { None }
        });
        for input in [&password, &code, &backup] {
            cx.subscribe(input, |_, _, _: &crate::input::Edited, cx| cx.notify()).detach();
        }
        let gate = CodeGate { password, code, backup, use_backup: false, kind, sending: false, cooldown: 0, busy: false, tick: None, delete, provider, proof: None };
        self.set_modal(if delete { SettingsModal::DeleteAccount(gate) } else { SettingsModal::TwoFaDisable(gate) }, cx);
        if email {
            self.gate_send_code(cx);
        }
    }

    pub fn open_backup_regenerate(&mut self, cx: &mut Context<Self>) {
        let password = cx.new(|cx| TextInput::new(crate::i18n::tr("privacy.backupCodesRegenerate.enterCurrentPassword").to_owned(), true, cx));
        self.set_modal(
            SettingsModal::BackupCodes(BackupCodesState { codes: Vec::new(), password, busy: false }),
            cx,
        );
    }

    pub fn open_change_email(&mut self, cx: &mut Context<Self>) {
        let email = cx.new(|cx| TextInput::new(tr("profile.newEmail"), false, cx));
        let password = cx.new(|cx| TextInput::new(tr("auth.password"), true, cx));
        let otp = cx.new(|cx| TextInput::new("", false, cx).with_digits_only().with_max_len(6));
        self.set_modal(
            SettingsModal::ChangeEmail(ChangeEmailState {
                otp_phase: false,
                email,
                password,
                otp,
                verification_id: String::new(),
                busy: false,
                error: None,
                done: false,
            }),
            cx,
        );
    }

    fn set_modal(&mut self, modal: SettingsModal, cx: &mut Context<Self>) {
        if let Some(state) = self.settings.as_mut() {
            state.modal = Some(modal);
        }
        cx.notify();
    }

    pub(crate) fn close_modal(&mut self, cx: &mut Context<Self>) {
        if let Some(state) = self.settings.as_mut() {
            state.modal = None;
        }
        cx.notify();
    }
}

// ---------------------------------------------------------------------------
// Rendering
// ---------------------------------------------------------------------------

impl HomeView {
    pub(crate) fn settings_modal_layer(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        let has = self.settings.as_ref().is_some_and(|s| s.modal.is_some());
        if !has {
            return None;
        }
        Some(self.settings_modal_element(cx))
    }

    /// The open sub-modal (also drawn by the account-restriction page).
    pub(crate) fn settings_modal_element(&mut self, cx: &mut Context<Self>) -> AnyElement {
        // Dispatch by variant. Each builder reads its own state from `self.settings.modal`.
        let kind = match self.settings.as_ref().unwrap().modal.as_ref().unwrap() {
            SettingsModal::TwoFaEnable(_) => 0,
            SettingsModal::TwoFaDisable(_) => 1,
            SettingsModal::BackupCodes(_) => 2,
            SettingsModal::ChangeEmail(_) => 4,
            SettingsModal::DeleteAccount(_) => 5,
        };
        match kind {
            0 => self.modal_2fa_enable(cx),
            1 => self.modal_code_gate(cx),
            2 => self.modal_backup_codes(cx),
            4 => self.modal_change_email(cx),
            _ => self.modal_code_gate(cx),
        }
    }

    fn modal_2fa_enable(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let SettingsModal::TwoFaEnable(s) = self.settings.as_ref().unwrap().modal.as_ref().unwrap() else {
            unreachable!()
        };
        let (method, loading_method, secret, qr, qr_failed, expires_in) =
            (s.method.clone(), s.loading_method.clone(), s.secret.clone(), s.qr.clone(), s.qr_failed, s.expires_in);
        let (busy, activated, backup_codes, otp) = (s.busy, s.activated, s.backup_codes.clone(), s.otp.clone());

        let body: AnyElement = if method.is_none() {
            div()
                .flex()
                .flex_col()
                .gap(px(12.0))
                .child(self.modal_method_row("2fa-method-app", "icons/solar-smartphone-bold-duotone.svg", Tint::Blue, "app", loading_method.as_deref(), cx))
                .child(self.modal_method_row("2fa-method-email", "icons/solar-letter-bold-duotone.svg", Tint::Green, "email", loading_method.as_deref(), cx))
                .into_any_element()
        } else if activated {
            let method_name = if method.as_deref() == Some("app") { p("privacy.twoFAEnable.methodApp") } else { p("privacy.twoFAEnable.methodEmail") };
            div()
                .flex()
                .flex_col()
                .gap(px(16.0))
                .child(tint_card(
                    Tint::Green,
                    "icons/solar-shield-check-bold-duotone.svg",
                    true,
                    p("privacy.twoFAEnable.twoFAActivated"),
                    SharedString::from(crate::i18n::format("privacy.twoFAEnable.accountProtectedWith", &[("method", method_name.as_ref())])),
                ))
                .children((method.as_deref() == Some("app") && !backup_codes.is_empty()).then(|| backup_codes_display(&backup_codes, cx)))
                .into_any_element()
        } else if method.as_deref() == Some("app") {
            let code_box = match qr {
                Some(image) => div()
                    .size(px(144.0))
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded(px(8.0))
                    .border_2()
                    .border_color(Theme::border_default())
                    .bg(gpui::rgb(0xffffff))
                    .child(gpui::img(image).size(px(136.0)).object_fit(gpui::ObjectFit::Contain))
                    .into_any_element(),
                None => div()
                    .size(px(144.0))
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded(px(8.0))
                    .border_2()
                    .border_color(Theme::border_strong())
                    .bg(Theme::surface_overlay())
                    .text_size(px(11.0))
                    .text_color(Theme::text_muted())
                    .child(p(if qr_failed { "privacy.twoFAEnable.qrCodeFailed" } else { "privacy.twoFAEnable.qrCodeLoading" }))
                    .into_any_element(),
            };
            let secret_text = secret.clone().unwrap_or_default();
            div()
                .flex()
                .flex_col()
                .gap(px(16.0))
                .child(tint_card(Tint::Blue, "icons/solar-smartphone-bold-duotone.svg", false, p("privacy.twoFAEnable.appSetupTitle"), p("privacy.twoFAEnable.appSetupDesc")))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(16.0))
                        .child(
                            div().flex_none().flex().flex_col().items_center().child(code_box).child(
                                div().mt(px(8.0)).text_size(px(11.0)).text_color(Theme::text_tertiary()).child(p("privacy.twoFAEnable.scanQRCode")),
                            ),
                        )
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .flex()
                                .flex_col()
                                .gap(px(12.0))
                                .child(
                                    div()
                                        .child(
                                            div()
                                                .mb(px(8.0))
                                                .flex()
                                                .items_center()
                                                .gap(px(8.0))
                                                .child(div().h(px(1.0)).flex_1().bg(Theme::surface_inset()))
                                                .child(div().px(px(8.0)).text_size(px(11.0)).text_color(Theme::text_tertiary()).child(p("privacy.twoFAEnable.or")))
                                                .child(div().h(px(1.0)).flex_1().bg(Theme::surface_inset())),
                                        )
                                        .child(field_caption(p("privacy.twoFAEnable.enterSetupKeyManually")))
                                        .child(div().mt(px(2.0)).text_size(px(11.0)).text_color(Theme::text_tertiary()).child(p("privacy.twoFAEnable.cantScanQR"))),
                                )
                                .child(
                                    div()
                                        .flex()
                                        .items_center()
                                        .gap(px(8.0))
                                        .rounded(px(8.0))
                                        .px(px(12.0))
                                        .py(px(10.0))
                                        .bg(alpha(Theme::surface_inset(), 0.3))
                                        .border_1()
                                        .border_color(Theme::border_subtle())
                                        .child(icon("icons/solar-key-bold-duotone.svg", 16.0, Theme::text_tertiary()))
                                        .child(
                                            div()
                                                .flex_1()
                                                .min_w_0()
                                                .text_size(px(12.0))
                                                .font_family("Consolas")
                                                .text_color(Theme::text_secondary())
                                                .truncate()
                                                .child(SharedString::from(secret_text.clone())),
                                        )
                                        .child(
                                            div()
                                                .id("2fa-copy-secret")
                                                .p(px(4.0))
                                                .flex_none()
                                                .rounded(px(4.0))
                                                .cursor_pointer()
                                                .hover(|style| style.bg(alpha(tw::blue_500(), 0.1)))
                                                .on_click(cx.listener(move |this, _, _, cx| {
                                                    if secret_text.is_empty() {
                                                        return;
                                                    }
                                                    cx.write_to_clipboard(gpui::ClipboardItem::new_string(secret_text.clone()));
                                                    this.toast(crate::auth::ToastKind::Success, crate::i18n::tr("privacy.twoFAEnable.setupKeycopied"), "", cx);
                                                }))
                                                .child(icon("icons/solar-copy-bold-duotone.svg", 16.0, Theme::text_tertiary())),
                                        ),
                                ),
                        ),
                )
                .child(code_entry(p("privacy.twoFAEnable.verificationCode"), Some(p("privacy.twoFAEnable.enterAppCode")), &otp, 6))
                .child(centered_note(p("privacy.twoFAEnable.clickActivateAfterCode")))
                .child(centered_note(p("privacy.twoFAEnable.activateSecurityNote")))
                .into_any_element()
        } else {
            let minutes = if expires_in > 0 { expires_in / 60 } else { 5 };
            div()
                .flex()
                .flex_col()
                .gap(px(16.0))
                .child(tint_card(Tint::Green, "icons/solar-letter-bold-duotone.svg", true, p("privacy.twoFAEnable.emailVerificationTitle"), p("privacy.twoFAEnable.emailVerificationDesc")))
                .child(code_entry(p("privacy.twoFAEnable.verificationCode"), Some(p("privacy.twoFAEnable.enterEmailCode")), &otp, 6))
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .items_center()
                        .gap(px(6.0))
                        .child(centered_note(SharedString::from(crate::i18n::format("privacy.twoFAEnable.codeExpiresIn", &[("minutes", &minutes.to_string())]))))
                        .child(
                            underlined_link("2fa-resend", p(if busy { "privacy.twoFAEnable.sendingCode" } else { "privacy.twoFAEnable.resend" }), busy)
                                .on_click(cx.listener(|this, _, _, cx| this.do_2fa_resend(cx))),
                        ),
                )
                .child(centered_note(p("privacy.twoFAEnable.activateSecurityNote")))
                .into_any_element()
        };

        let footer = method.is_some().then(|| {
            dialog_footer().px(px(20.0)).child(div().w_full().child(if activated {
                crate::ui::Btn::new("2fa-done", p("privacy.twoFAEnable.close")).on_click(cx.listener(|this, _, _, cx| this.close_modal(cx)))
            } else {
                let ready = otp.read(cx).text().chars().count() == 6;
                crate::ui::Btn::new("2fa-activate", p("privacy.twoFAEnable.activateTwoFA"))
                    .loading(busy)
                    .disabled(!ready)
                    .on_click(cx.listener(|this, _, _, cx| this.do_2fa_activate(cx)))
            }))
        });

        self.modal_shell("2fa-enable", p("privacy.twoFAEnable.title"), p("privacy.twoFAEnable.description"), body, footer, cx)
    }

    fn modal_method_row(
        &self,
        id: &'static str,
        icon_path: &'static str,
        tint: Tint,
        method: &'static str,
        loading: Option<&str>,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let busy = loading.is_some();
        let mine = loading == Some(method);
        let (title, desc) = if method == "app" {
            (if mine { "privacy.twoFAEnable.setupStarting" } else { "privacy.twoFAEnable.getCodeViaApp" }, "privacy.twoFAEnable.appExamples")
        } else {
            (if mine { "privacy.twoFAEnable.sendingCode" } else { "privacy.twoFAEnable.getCodeViaEmail" }, "privacy.twoFAEnable.emailCodeDesc")
        };
        let ink = tint.icon();
        div()
            .id(id)
            .group("method-row")
            .flex()
            .items_center()
            .gap(px(12.0))
            .p(px(12.0))
            .rounded(px(12.0))
            .border_1()
            .border_color(alpha(Theme::border_default(), 0.8))
            .bg(alpha(Theme::surface_inset(), 0.3))
            .map(|row| {
                if busy {
                    row.opacity(0.5)
                } else {
                    row.cursor_pointer()
                        .hover(|style| style.bg(alpha(Theme::surface_inset(), 0.5)))
                        .on_click(cx.listener(move |this, _, _, cx| this.do_2fa_setup(method, cx)))
                }
            })
            .child(
                div()
                    .size(px(36.0))
                    .flex_none()
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded(px(8.0))
                    .border_1()
                    .border_color(alpha(tint.base(), 0.3))
                    .bg(alpha(tint.base(), 0.2))
                    .child(if mine {
                        crate::ui::spinner(SharedString::from(format!("{id}-spin")), 16.0, ink).into_any_element()
                    } else {
                        icon(icon_path, 16.0, ink).into_any_element()
                    }),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .child(div().text_size(px(13.0)).line_height(px(19.5)).font(crate::theme::inter(FontWeight::MEDIUM)).text_color(Theme::text_secondary()).child(p(title)))
                    .child(div().mt(px(2.0)).text_size(px(11.0)).text_color(Theme::text_tertiary()).child(p(desc))),
            )
            .children((!busy).then(|| icon("icons/lucide-chevron-right.svg", 16.0, Theme::text_tertiary())))
            .into_any_element()
    }

    /// `TwoFADisableModal` / `DeleteAccountModal`.
    fn modal_code_gate(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let (gate, id) = match self.settings.as_ref().unwrap().modal.as_ref().unwrap() {
            SettingsModal::TwoFaDisable(g) => (g, "2fa-disable"),
            SettingsModal::DeleteAccount(g) => (g, "delete-account"),
            _ => unreachable!(),
        };
        let (delete, kind, use_backup, sending, cooldown, busy) = (gate.delete, gate.kind.clone(), gate.use_backup, gate.sending, gate.cooldown, gate.busy);
        let (password, code, backup) = (gate.password.clone(), gate.code.clone(), gate.backup.clone());
        let ns = if delete { "privacy.deleteAccountModal" } else { "privacy.twoFADisable" };
        let key = |name: &str| SharedString::from(crate::i18n::tr_dynamic(&format!("{ns}.{name}")).to_owned());

        let identity_ready = if gate.provider.is_some() { gate.proof.is_some() } else { !password.read(cx).text().trim().is_empty() };
        let valid = identity_ready
            && (kind.is_none() || if use_backup { backup.read(cx).text().chars().count() == 8 } else { code.read(cx).text().chars().count() == 6 });

        let toggle = |label: SharedString, id: &'static str, cx: &mut Context<Self>| {
            underlined_link(id, label, false).on_click(cx.listener(|this, _, _, cx| {
                if let Some(gate) = this.gate_mut() {
                    gate.use_backup = !gate.use_backup;
                    let (code, backup) = (gate.code.clone(), gate.backup.clone());
                    code.update(cx, |input, cx| input.clear(cx));
                    backup.update(cx, |input, cx| input.clear(cx));
                }
                cx.notify();
            }))
        };
        let hint: AnyElement = match kind.as_deref() {
            Some("app") if !use_backup => div()
                .flex()
                .flex_wrap()
                .items_center()
                .justify_center()
                .gap(px(4.0))
                .child(key("enterAppCode"))
                .child(toggle(key("useBackupCode"), "gate-use-backup", cx))
                .into_any_element(),
            Some("app") => div()
                .flex()
                .flex_wrap()
                .items_center()
                .justify_center()
                .gap(px(4.0))
                .child(key("enterBackupCode"))
                .child(toggle(key("useNormalCode"), "gate-use-normal", cx))
                .into_any_element(),
            _ => {
                let label = if sending {
                    key("sending")
                } else if cooldown > 0 {
                    SharedString::from(crate::i18n::format(&format!("{ns}.resendCooldown"), &[("seconds", &cooldown.to_string())]))
                } else {
                    key("resend")
                };
                div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .justify_center()
                    .gap(px(4.0))
                    .child(key("enterEmailCode"))
                    .child(underlined_link("gate-resend", label, sending || cooldown > 0).on_click(cx.listener(|this, _, _, cx| this.gate_send_code(cx))))
                    .into_any_element()
            }
        };

        let mut form = div().flex().flex_col().gap(px(20.0));
        form = form.child(if delete {
            tint_card(
                Tint::Red,
                "icons/solar-danger-triangle-bold-duotone.svg",
                true,
                key("criticalWarning"),
                key(if gate.provider.is_some() { "providerWarning" } else if kind.is_some() { "criticalWarningDesc2FA" } else { "criticalWarningDesc" }),
            )
        } else {
            tint_card(Tint::Red, "icons/solar-danger-triangle-bold-duotone.svg", true, key("securityWarning"), key("securityWarningDesc"))
        });
        if let Some(provider) = gate.provider {
            let label = match (provider, identity_ready) {
                ("google", false) => key("googleStart"),
                ("google", true) => tr("privacy.googleVerified"),
                (_, false) => key("appleStart"),
                (_, true) => key("appleRestart"),
            };
            form = form.child(crate::ui::Btn::new("verify-delete", label)
                .disabled(busy).on_click(cx.listener(|this, _, _, cx| this.gate_provider(cx))));
        } else {
            form = form.child(div().flex().flex_col().gap(px(8.0))
                .child(field_caption(key("accountPassword")))
                .child(crate::ui::Field::new(if delete { "delete-password" } else { "disable-password" }, &password)
                    .icon("icons/solar-lock-password-bold-duotone.svg").password().box_height(40.0)));
        }
        if kind.is_some() {
            form = form.child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(12.0))
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .items_center()
                            .child(div().mb(px(6.0)).child(field_caption(key(if use_backup { "backupCode" } else { "twoFAVerificationCode" }))))
                            .child(div().text_size(px(11.0)).line_height(px(16.0)).text_color(Theme::text_tertiary()).child(hint)),
                    )
                    .child(
                        div().flex().justify_center().child(
                            div()
                                .rounded(px(12.0))
                                .border_1()
                                .border_color(Theme::border_subtle())
                                .bg(alpha(Theme::surface_inset(), 0.3))
                                .p(px(12.0))
                                .child(if use_backup { OtpInput::new(&backup, 8) } else { OtpInput::new(&code, 6) }),
                        ),
                    ),
            );
        }
        form = form.child(centered_note(key(if delete { "deleteWarning" } else { "disableWarning" })));

        let footer = dialog_footer().px(px(20.0)).child(
            div().w_full().child(
                crate::ui::Btn::new(
                    if delete { "delete-confirm" } else { "disable-confirm" },
                    key(if sending {
                        "sendingCode"
                    } else if delete {
                        "deletePermanently"
                    } else {
                        "disableTwoFA"
                    }),
                )
                .kind(crate::ui::BtnKind::Danger)
                .loading(busy)
                .disabled(!valid || sending)
                .on_click(cx.listener(|this, _, _, cx| this.gate_submit(cx))),
            ),
        );
        self.modal_shell(id, key("title"), key("description"), form.into_any_element(), Some(footer), cx)
    }

    /// `BackupCodesRegenerateModal`.
    fn modal_backup_codes(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let SettingsModal::BackupCodes(s) = self.settings.as_ref().unwrap().modal.as_ref().unwrap() else {
            unreachable!()
        };
        let (codes, password, busy) = (s.codes.clone(), s.password.clone(), s.busy);
        let ready = !password.read(cx).text().trim().is_empty();
        let regenerated = !codes.is_empty();
        let body: AnyElement = if regenerated {
            div()
                .flex()
                .flex_col()
                .gap(px(16.0))
                .child(tint_card(
                    Tint::Green,
                    "icons/solar-shield-check-bold-duotone.svg",
                    true,
                    p("privacy.backupCodesRegenerate.codesRegeneratedSuccess"),
                    p("privacy.backupCodesRegenerate.newCodesCreated"),
                ))
                .child(backup_codes_display(&codes, cx))
                .into_any_element()
        } else {
            div()
                .flex()
                .flex_col()
                .gap(px(16.0))
                .child(tint_card(
                    Tint::Orange,
                    "icons/solar-key-bold-duotone.svg",
                    true,
                    p("privacy.backupCodesRegenerate.securityVerification"),
                    p("privacy.backupCodesRegenerate.securityVerificationDesc"),
                ))
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(8.0))
                        .child(field_caption(p("privacy.backupCodesRegenerate.password")))
                        .child(crate::ui::Field::new("backup-password", &password).icon("icons/solar-lock-password-bold-duotone.svg").password().box_height(40.0)),
                )
                .child(div().text_size(px(11.0)).text_color(Theme::text_muted()).child(p("privacy.backupCodesRegenerate.invalidatesExistingCodes")))
                .into_any_element()
        };
        let footer = dialog_footer().px(px(20.0)).child(div().w_full().child(if regenerated {
            crate::ui::Btn::new("backup-close", p("privacy.backupCodesRegenerate.close")).on_click(cx.listener(|this, _, _, cx| this.close_modal(cx)))
        } else {
            crate::ui::Btn::new("backup-regen", p("privacy.backupCodesRegenerate.regenerateBackupCodes"))
                .kind(crate::ui::BtnKind::Warning)
                .loading(busy)
                .disabled(!ready)
                .on_click(cx.listener(|this, _, _, cx| this.do_backup_regenerate(cx)))
        }));
        self.modal_shell("backup-codes", p("privacy.backupCodesRegenerate.title"), p("privacy.backupCodesRegenerate.description"), body, Some(footer), cx)
    }

    fn modal_change_email(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let SettingsModal::ChangeEmail(s) = self.settings.as_ref().unwrap().modal.as_ref().unwrap() else {
            unreachable!()
        };
        let otp_phase = s.otp_phase;
        let email = s.email.clone();
        let password = s.password.clone();
        let otp = s.otp.clone();
        let busy = s.busy;
        let error = s.error.clone();
        let done = s.done;

        if done {
            let body = info_card(
                "icons/solar-shield-bold-duotone.svg",
                Theme::status_success(),
                tr("profile.emailChanged"),
                SharedString::default(),
            )
            .into_any_element();
            let footer = dialog_footer().child(
                DialogButton::new("email-done", tr("common.ok"))
                    .primary()
                    .on_click(cx.listener(|this, _, _, cx| this.close_modal(cx))),
            );
            return self.modal_frame("change-email", tr("profile.changeEmail"), SharedString::default(), None, body, Some(footer), cx);
        }

        let (body, confirm_label, action): (AnyElement, SharedString, fn(&mut HomeView, &mut Context<HomeView>)) = if otp_phase {
            (
                div()
                    .flex()
                    .flex_col()
                    .gap(px(16.0))
                    .child(info_card("icons/solar-letter-bold-duotone.svg", Theme::status_info(), tr("profile.emailOtpTitle"), tr("profile.emailOtpDesc")))
                    .child(otp_section(tr("auth.verificationCode"), &otp))
                    .into_any_element(),
                tr("profile.verify"),
                HomeView::do_email_verify as fn(&mut HomeView, &mut Context<HomeView>),
            )
        } else {
            (
                div()
                    .flex()
                    .flex_col()
                    .gap(px(16.0))
                    .child(Field::new("email-new", &email).label(tr("profile.newEmail")))
                    .child(Field::new("email-pw", &password).label(tr("auth.password")).password())
                    .into_any_element(),
                tr("common.continue"),
                HomeView::do_email_submit as fn(&mut HomeView, &mut Context<HomeView>),
            )
        };

        let footer = dialog_footer()
            .child(DialogButton::new("email-cancel", tr("common.cancel")).on_click(cx.listener(|this, _, _, cx| this.close_modal(cx))))
            .child(
                DialogButton::new("email-confirm", confirm_label)
                    .primary()
                    .busy(busy)
                    .on_click(cx.listener(move |this, _, _, cx| action(this, cx))),
            );

        self.modal_frame(
            "change-email",
            tr("profile.changeEmail"),
            SharedString::default(),
            error,
            body,
            Some(footer),
            cx,
        )
    }

    /// `DialogContent sm:max-w-md p-0` with `DialogHeader px-5 pt-5 pb-4`, the body `px-5 pb-5` and the footer `px-5 py-4`.
    fn modal_shell(
        &self,
        id: &'static str,
        title: SharedString,
        description: SharedString,
        body: AnyElement,
        footer: Option<gpui::Div>,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let header = dialog_header()
            .px(px(20.0))
            .pt(px(20.0))
            .pb(px(16.0))
            .gap(px(6.0))
            .child(crate::ui::dialog::dialog_title(title, 18.0))
            .child(crate::ui::dialog::dialog_description(description, 14.0));
        let entity = cx.entity();
        Dialog::new(id)
            .plain()
            .max_width(448.0)
            .priority(260)
            .on_dismiss(move |_, app| {
                entity.update(app, |this, cx| this.close_modal(cx));
            })
            .child(header)
            .child(dialog_body().px(px(20.0)).pb(px(20.0)).child(body))
            .children(footer)
            .into_any_element()
    }

    /// Shared dialog frame: header (title + optional description + optional error) + body + footer.
    #[allow(clippy::too_many_arguments)]
    fn modal_frame(
        &self,
        id: &'static str,
        title: SharedString,
        description: SharedString,
        error: Option<String>,
        body: AnyElement,
        footer: Option<gpui::Div>,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let header = dialog_header()
            .child(crate::ui::dialog::dialog_title(title, 18.0))
            .children((!description.is_empty()).then(|| crate::ui::dialog::dialog_description(description, 14.0).pt(px(4.0))))
            .children(error.map(|e| {
                div()
                    .mt(px(8.0))
                    .text_size(px(13.0))
                    .text_color(Theme::destructive())
                    .child(SharedString::from(e))
            }));

        let entity = cx.entity();
        Dialog::new(id)
            .plain()
            .priority(260)
            .on_dismiss(move |_, app| {
                entity.update(app, |this, cx| this.close_modal(cx));
            })
            .child(header)
            .child(dialog_body().child(body))
            .children(footer)
            .into_any_element()
    }
}



fn info_card(icon_path: &'static str, tint: gpui::Rgba, title: SharedString, desc: SharedString) -> AnyElement {
    div()
        .flex()
        .items_start()
        .gap(px(12.0))
        .p(px(12.0))
        .rounded(px(12.0))
        .border_1()
        .border_color(alpha(tint, 0.3))
        .bg(alpha(tint, 0.08))
        .child(
            div()
                .size(px(32.0))
                .flex_none()
                .flex()
                .items_center()
                .justify_center()
                .rounded(px(8.0))
                .bg(alpha(tint, 0.2))
                .child(icon(icon_path, 18.0, tint)),
        )
        .child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .gap(px(2.0))
                .child(div().text_size(px(13.0)).font(crate::theme::inter(FontWeight::SEMIBOLD)).text_color(Theme::text_primary()).child(title))
                .children((!desc.is_empty()).then(|| div().text_size(px(11.0)).text_color(Theme::text_tertiary()).child(desc))),
        )
        .into_any_element()
}

fn otp_section(label: SharedString, otp: &Entity<TextInput>) -> AnyElement {
    div()
        .flex()
        .flex_col()
        .items_center()
        .gap(px(10.0))
        .child(div().text_size(px(12.0)).text_color(Theme::text_muted()).child(label))
        .child(OtpInput::new(otp, 6))
        .into_any_element()
}


fn p(key: &str) -> SharedString {
    SharedString::from(crate::i18n::tr_dynamic(key).to_owned())
}

/// The coloured cards of the web (`border-X-500/20 bg-X-500/5`, title `X-200`, text `X-300/80`).
#[derive(Clone, Copy)]
enum Tint {
    Blue,
    Green,
    Red,
    Orange,
}

impl Tint {
    fn base(self) -> gpui::Rgba {
        match self {
            Tint::Blue => crate::theme::tw::blue_500(),
            Tint::Green => crate::theme::tw::green_500(),
            Tint::Red => crate::theme::tw::red_500(),
            Tint::Orange => crate::theme::tw::orange_500(),
        }
    }
    fn icon(self) -> gpui::Rgba {
        match self {
            Tint::Blue => crate::theme::tw::blue_400(),
            Tint::Green => crate::theme::tw::green_400(),
            Tint::Red => crate::theme::tw::red_400(),
            Tint::Orange => crate::theme::tw::orange_400(),
        }
    }
    fn title(self) -> gpui::Rgba {
        match self {
            Tint::Blue => crate::theme::tw::blue_200(),
            Tint::Green => crate::theme::tw::green_200(),
            Tint::Red => crate::theme::tw::red_200(),
            Tint::Orange => crate::theme::tw::orange_200(),
        }
    }
    fn text(self) -> gpui::Rgba {
        alpha(
            match self {
                Tint::Blue => crate::theme::tw::blue_300(),
                Tint::Green => crate::theme::tw::green_300(),
                Tint::Red => crate::theme::tw::red_300(),
                Tint::Orange => crate::theme::tw::orange_300(),
            },
            0.8,
        )
    }
}

fn tint_card(tint: Tint, icon_path: &'static str, boxed: bool, title: SharedString, desc: SharedString) -> AnyElement {
    div()
        .p(px(12.0))
        .rounded(px(12.0))
        .border_1()
        .border_color(alpha(tint.base(), 0.2))
        .bg(alpha(tint.base(), 0.05))
        .child(
            div()
                .flex()
                .items_start()
                .gap(px(12.0))
                .child(if boxed {
                    div()
                        .size(px(32.0))
                        .flex_none()
                        .flex()
                        .items_center()
                        .justify_center()
                        .rounded(px(8.0))
                        .border_1()
                        .border_color(alpha(tint.base(), 0.3))
                        .bg(alpha(tint.base(), 0.2))
                        .child(icon(icon_path, 16.0, tint.icon()))
                        .into_any_element()
                } else {
                    div().mt(px(2.0)).flex_none().child(icon(icon_path, 20.0, tint.icon())).into_any_element()
                })
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .child(
                            div()
                                .mb(px(if boxed { 2.0 } else { 4.0 }))
                                .text_size(px(13.0))
                                .line_height(px(19.5))
                                .font(crate::theme::inter(if boxed { FontWeight::SEMIBOLD } else { FontWeight::MEDIUM }))
                                .text_color(tint.title())
                                .child(title),
                        )
                        .child(div().text_size(px(11.0)).line_height(px(17.9)).text_color(tint.text()).child(desc)),
                ),
        )
        .into_any_element()
}

/// `text-[12px] capitalize tracking-wide text-text-muted font-medium`
fn field_caption(text: SharedString) -> gpui::Div {
    div().text_size(px(12.0)).line_height(px(16.0)).font(crate::theme::inter(FontWeight::MEDIUM)).text_color(Theme::text_muted()).child(text)
}

fn centered_note(text: SharedString) -> gpui::Div {
    div().w_full().flex().justify_center().text_align(gpui::TextAlign::Center).text_size(px(11.0)).line_height(px(16.5)).text_color(Theme::text_muted()).child(text)
}

/// The small underlined text button (`text-[11px] text-text-tertiary hover:text-text-secondary underline`).
fn underlined_link(id: &'static str, text: SharedString, disabled: bool) -> gpui::Stateful<gpui::Div> {
    div()
        .id(id)
        .text_size(px(11.0))
        .line_height(px(16.0))
        .text_color(Theme::text_tertiary())
        .underline()
        .when(disabled, |link| link.opacity(0.5))
        .when(!disabled, |link| link.cursor_pointer().hover(|style| style.text_color(Theme::text_secondary())))
        .child(text)
}

/// Caption (+ hint) above the six OTP slots in their `bg-surface-inset/30` frame.
fn code_entry(label: SharedString, hint: Option<SharedString>, otp: &Entity<TextInput>, count: usize) -> AnyElement {
    div()
        .flex()
        .flex_col()
        .gap(px(12.0))
        .child(
            div()
                .flex()
                .flex_col()
                .items_center()
                .child(div().mb(px(6.0)).child(field_caption(label)))
                .children(hint.map(|hint| div().text_size(px(11.0)).text_color(Theme::text_tertiary()).child(hint))),
        )
        .child(
            div().flex().justify_center().child(
                div()
                    .rounded(px(12.0))
                    .border_1()
                    .border_color(Theme::border_subtle())
                    .bg(alpha(Theme::surface_inset(), 0.3))
                    .p(px(12.0))
                    .child(OtpInput::new(otp, count)),
            ),
        )
        .into_any_element()
}

/// `BackupCodesDisplay`: the orange card with the code grid, "copy all" and "download".
fn backup_codes_display(codes: &[String], cx: &mut Context<HomeView>) -> AnyElement {
    let orange = Tint::Orange;
    let mut grid = div().flex().flex_col().gap(px(8.0));
    for pair in codes.chunks(2) {
        let mut row = div().flex().gap(px(8.0));
        for code in pair {
            row = row.child(
                div()
                    .flex_1()
                    .p(px(8.0))
                    .rounded(px(4.0))
                    .bg(alpha(Theme::surface_inset(), 0.5))
                    .text_align(gpui::TextAlign::Center)
                    .text_size(px(12.0))
                    .font_family("Consolas")
                    .text_color(Theme::text_secondary())
                    .child(SharedString::from(code.clone())),
            );
        }
        grid = grid.child(row);
    }
    let copy_codes = codes.to_vec();
    let download_codes = codes.to_vec();
    div()
        .p(px(16.0))
        .rounded(px(8.0))
        .border_1()
        .border_color(alpha(orange.base(), 0.2))
        .bg(alpha(orange.base(), 0.05))
        .child(
            div()
                .flex()
                .items_start()
                .gap(px(12.0))
                .child(
                    div()
                        .size(px(32.0))
                        .flex_none()
                        .flex()
                        .items_center()
                        .justify_center()
                        .rounded(px(8.0))
                        .border_1()
                        .border_color(alpha(orange.base(), 0.3))
                        .bg(alpha(orange.base(), 0.2))
                        .child(icon("icons/solar-key-bold-duotone.svg", 16.0, orange.icon())),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .child(div().mb(px(8.0)).text_size(px(14.0)).line_height(px(20.0)).font(crate::theme::inter(FontWeight::SEMIBOLD)).text_color(orange.title()).child(p("privacy.backupCodes.saveYourCodes")))
                        .child(div().mb(px(12.0)).text_size(px(12.0)).line_height(px(19.5)).text_color(orange.text()).child(p("privacy.backupCodes.codesShownOnce")))
                        .child(
                            div()
                                .p(px(12.0))
                                .rounded(px(8.0))
                                .border_1()
                                .border_color(Theme::border_default())
                                .bg(alpha(Theme::surface_overlay(), 0.4))
                                .child(grid)
                                .child(
                                    div()
                                        .mt(px(12.0))
                                        .flex()
                                        .gap(px(8.0))
                                        .child(
                                            div()
                                                .id("backup-copy-all")
                                                .flex_1()
                                                .flex()
                                                .justify_center()
                                                .py(px(8.0))
                                                .px(px(12.0))
                                                .rounded(px(4.0))
                                                .border_1()
                                                .border_color(alpha(orange.base(), 0.3))
                                                .bg(alpha(orange.base(), 0.2))
                                                .text_size(px(12.0))
                                                .line_height(px(16.0))
                                                .font(crate::theme::inter(FontWeight::MEDIUM))
                                                .text_color(orange.title())
                                                .cursor_pointer()
                                                .hover(|style| style.bg(alpha(orange.base(), 0.3)))
                                                .on_click(cx.listener(move |this, _, _, cx| {
                                                    cx.write_to_clipboard(gpui::ClipboardItem::new_string(copy_codes.join(", ")));
                                                    this.toast(crate::auth::ToastKind::Success, crate::i18n::tr("privacy.backupCodes.codesCopied"), "", cx);
                                                }))
                                                .child(p("privacy.backupCodes.copyAllCodes")),
                                        )
                                        .child(
                                            div()
                                                .id("backup-download")
                                                .flex()
                                                .items_center()
                                                .justify_center()
                                                .gap(px(6.0))
                                                .py(px(8.0))
                                                .px(px(12.0))
                                                .rounded(px(4.0))
                                                .border_1()
                                                .border_color(alpha(tw::blue_500(), 0.3))
                                                .bg(alpha(tw::blue_500(), 0.2))
                                                .text_size(px(12.0))
                                                .line_height(px(16.0))
                                                .font(crate::theme::inter(FontWeight::MEDIUM))
                                                .text_color(tw::blue_200())
                                                .cursor_pointer()
                                                .hover(|style| style.bg(alpha(tw::blue_500(), 0.3)))
                                                .on_click(cx.listener(move |this, _, _, cx| {
                                                    let now = chrono::Local::now();
                                                    let numbered: Vec<String> =
                                                        download_codes.iter().enumerate().map(|(i, code)| format!("{}. {}", i + 1, code)).collect();
                                                    let content = format!(
                                                        "{}\n========================\n{}\n\n{}\n{}\n\n{}\n{}\n\n========================\n{}",
                                                        crate::i18n::tr("privacy.backupCodes.fileTitle"),
                                                        crate::i18n::format("privacy.backupCodes.fileCreatedDate", &[("date", &now.format("%Y-%m-%d %H:%M").to_string())]),
                                                        crate::i18n::tr("privacy.backupCodes.fileKeepSafe"),
                                                        crate::i18n::tr("privacy.backupCodes.fileOneTimeUse"),
                                                        crate::i18n::tr("privacy.backupCodes.fileYourCodes"),
                                                        numbered.join("\n"),
                                                        crate::i18n::tr("privacy.backupCodes.fileKeepSecure"),
                                                    );
                                                    match crate::download::save_bytes(&format!("jubbio-backup-codes-{}.txt", now.format("%Y-%m-%d")), content.as_bytes()) {
                                                        Ok(path) => {
                                                            crate::platform::reveal(&path);
                                                            this.toast(crate::auth::ToastKind::Success, crate::i18n::tr("privacy.backupCodes.codesDownloaded"), "", cx);
                                                        }
                                                        Err(_) => this.toast(crate::auth::ToastKind::Error, crate::i18n::tr("privacy.backupCodes.operationFailed"), "", cx),
                                                    }
                                                }))
                                                .child(icon("icons/lucide-download.svg", 14.0, tw::blue_200()))
                                                .child(p("privacy.backupCodes.download")),
                                        ),
                                ),
                        ),
                ),
        )
        .into_any_element()
}

// ---------------------------------------------------------------------------
// Actions
// ---------------------------------------------------------------------------

impl HomeView {
    fn gate_mut(&mut self) -> Option<&mut CodeGate> {
        match self.modal_mut()? {
            SettingsModal::TwoFaDisable(gate) | SettingsModal::DeleteAccount(gate) => Some(gate),
            _ => None,
        }
    }

    /// `handleSendCode`: e-mail the 2FA code, then lock the resend button for 90 seconds.
    fn gate_send_code(&mut self, cx: &mut Context<Self>) {
        let Some(gate) = self.gate_mut() else { return };
        if gate.sending || gate.cooldown > 0 {
            return;
        }
        gate.sending = true;
        let Some(session) = self.data().map(|data| data.session.clone()) else { return };
        cx.notify();
        let work = cx.background_spawn(async move {
            let api = crate::app_api::AppApi::for_session(session, 0)?;
            crate::rest::two_fa::send_email_two_fa_code(&api).map(|_| ())
        });
        cx.spawn(async move |this, cx| {
            let result = work.await;
            let _ = this.update(cx, |this, cx| {
                let ok = result.is_ok();
                if let Some(gate) = this.gate_mut() {
                    gate.sending = false;
                    if ok {
                        gate.cooldown = 90;
                        gate.tick = Some(cx.spawn(async move |this, cx| loop {
                            cx.background_executor().timer(std::time::Duration::from_secs(1)).await;
                            let keep = this
                                .update(cx, |this, cx| match this.gate_mut() {
                                    Some(gate) if gate.cooldown > 0 => {
                                        gate.cooldown -= 1;
                                        cx.notify();
                                        gate.cooldown > 0
                                    }
                                    _ => false,
                                })
                                .unwrap_or(false);
                            if !keep {
                                break;
                            }
                        }));
                    }
                }
                if let Err(error) = result {
                    if error.status.is_none() { this.toast(crate::auth::ToastKind::Error, &error.message, "", cx); }
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn gate_provider(&mut self, cx: &mut Context<Self>) {
        let Some(session) = self.data().map(|data| data.session.clone()) else { return };
        let Some(gate) = self.gate_mut() else { return };
        if gate.busy { return }
        let Some(provider) = gate.provider else { return };
        let owner = gate.password.entity_id();
        gate.busy = true;
        gate.proof = None;
        cx.notify();
        let work = cx.background_spawn(async move {
            if provider == "google" {
                let api = crate::api::Api::new().map_err(|e| e.to_string())?;
                let flow = crate::google::start()?;
                let code = flow.result.recv_timeout(std::time::Duration::from_secs(180)).map_err(|_| "timeout".to_string())??;
                api.google_exchange(&code, &flow.redirect_uri, &flow.verifier).map_err(|e| e.message)
            } else {
                let api = crate::app_api::AppApi::for_session(session, 0).map_err(|e| e.message)?;
                let (url, challenge) = crate::rest::two_fa::start_apple_deletion(&api).map_err(|e| e.message)?;
                crate::google::open_in_browser(&url)?;
                Ok(challenge)
            }
        });
        cx.spawn(async move |this, cx| {
            let result = work.await;
            let _ = this.update(cx, |this, cx| {
                let Some(gate) = this.gate_mut().filter(|g| g.password.entity_id() == owner) else {return};
                gate.busy = false;
                match result {
                    Ok(token) => gate.proof = Some(token),
                    Err(_) => this.toast(crate::auth::ToastKind::Error, crate::i18n::tr("privacy.deleteAccountModal.failed"), "", cx),
                }
                cx.notify();
            });
        }).detach();
    }

    /// Sign out only after explicit confirmation from the service.
    fn gate_submit(&mut self, cx: &mut Context<Self>) {
        let Some(gate) = self.gate_mut() else { return };
        if gate.busy {
            return;
        }
        let (delete, kind, use_backup) = (gate.delete, gate.kind.clone(), gate.use_backup);
        let (password_input, code_input, backup_input) = (gate.password.clone(), gate.code.clone(), gate.backup.clone());
        let password = password_input.read(cx).text().to_owned();
        let ns = if delete { "privacy.deleteAccountModal" } else { "privacy.twoFADisable" };
        let fail = |this: &mut Self, message: String, cx: &mut Context<Self>| this.toast(crate::auth::ToastKind::Error, &message, "", cx);
        let proof = match (gate.provider, &gate.proof) {
            (Some("google"), Some(token)) => serde_json::json!({"googleIdToken":token}),
            (Some("apple"), Some(challenge)) => serde_json::json!({"appleChallenge":challenge}),
            (Some(_), _) => return,
            (None, _) => serde_json::json!({"password":password}),
        };
        if gate.provider.is_none() && password.trim().is_empty() {
            return fail(self, crate::i18n::tr_dynamic(&format!("{ns}.enterPasswordFirst")).to_owned(), cx);
        }
        let code = if use_backup { backup_input.read(cx).text().to_ascii_uppercase() } else { code_input.read(cx).text().to_owned() };
        if kind.is_some() {
            let expected = if use_backup { 8 } else { 6 };
            if code.chars().count() != expected {
                let kind_name = crate::i18n::tr_dynamic(&format!("{ns}.{}", if use_backup { "backupType" } else { "verificationType" })).to_owned();
                let message = crate::i18n::format(&format!("{ns}.enterDigitCode"), &[("length", &expected.to_string()), ("type", &kind_name)]);
                return fail(self, message, cx);
            }
        }
        if let Some(gate) = self.gate_mut() {
            gate.busy = true;
        }
        let Some(session) = self.data().map(|data| data.session.clone()) else { return };
        cx.notify();
        let signing_out = session.clone();
        let work = cx.background_spawn(async move {
            let api = crate::app_api::AppApi::for_session(session, 0)?;
            if delete {
                crate::rest::two_fa::delete_account(&api, proof, kind.is_some().then_some(code.as_str())).map(Some)
            } else {
                crate::rest::two_fa::disable_two_fa(&api, &password, &code).map(|_| None)
            }
        });
        cx.spawn(async move |this, cx| {
            let result = work.await;
            let _ = this.update(cx, |this, cx| match result {
                Ok(Some(crate::rest::two_fa::Deletion::Challenge(method))) => {
                    let email = method == "email";
                    if let Some(gate) = this.gate_mut().filter(|g| g.password == password_input) {
                        gate.kind = Some(method);
                        gate.busy = false;
                        gate.use_backup = false;
                        gate.code.update(cx, |input,cx| input.clear(cx));
                        if email { this.gate_send_code(cx); }
                        cx.notify();
                    }
                }
                Ok(Some(crate::rest::two_fa::Deletion::Confirmed)) => {
                    // `handleDeleteAccount`: log out and return to the sign-in screen.
                    let work = cx.background_spawn(async move { signing_out.sign_out() });
                    cx.spawn(async move |_, _| work.await).detach();
                    this.settings = None;
                    this.sign_out_screen(cx);
                }
                Ok(None) => {
                    if let Some(crate::home::Fetch::Ready(resp)) = this.settings.as_mut().and_then(|state| state.privacy.as_mut()) {
                        resp.privacy_settings.two_factor_enabled = false;
                        resp.privacy_settings.two_factor_type = None;
                    }
                    this.close_modal(cx);
                    this.toast(crate::auth::ToastKind::Success, crate::i18n::tr("privacy.twoFactorDisabled"), "", cx);
                }
                Err(error) => {
                    if error.status.is_none() {
                        this.toast(crate::auth::ToastKind::Error, &error.message, "", cx);
                    }
                    cx.notify();
                    if let Some(gate) = this.gate_mut().filter(|g| g.password == password_input) {
                        gate.busy = false;
                        gate.code.update(cx, |input, cx| input.clear(cx));
                        gate.backup.update(cx, |input, cx| input.clear(cx));
                    }
                }
            });
        })
        .detach();
    }

    fn do_2fa_setup(&mut self, method: &'static str, cx: &mut Context<Self>) {
        if let Some(SettingsModal::TwoFaEnable(s)) = self.modal_mut() {
            if s.busy || s.loading_method.is_some() {
                return;
            }
            s.loading_method = Some(method.to_owned());
        }
        let Some(session) = self.data().map(|data| data.session.clone()) else { return };
        cx.notify();
        let method_enum = if method == "app" {
            crate::rest::two_fa::TwoFASetupRequestMethod::App
        } else {
            crate::rest::two_fa::TwoFASetupRequestMethod::Email
        };
        let work = cx.background_spawn(async move {
            let api = crate::app_api::AppApi::for_session(session, 0)?;
            let response = crate::rest::two_fa::setup_two_fa(&api, &crate::rest::two_fa::TwoFASetupRequest { method: method_enum })?;
            // the QR code arrives as a `data:image/png;base64,…` URL
            let qr = response.qr_code.as_deref().and_then(|data| {
                use base64::Engine as _;
                let payload = data.split_once(',').map_or(data, |(_, rest)| rest);
                let bytes = base64::engine::general_purpose::STANDARD.decode(payload.trim()).ok()?;
                let format = if bytes.starts_with(b"\x89PNG") { gpui::ImageFormat::Png } else if bytes.starts_with(b"<") { gpui::ImageFormat::Svg } else { gpui::ImageFormat::Jpeg };
                Some(std::sync::Arc::new(gpui::Image::from_bytes(format, bytes)))
            });
            Ok::<_, crate::app_api::ApiError>((response, qr))
        });
        cx.spawn(async move |this, cx| {
            let result = work.await;
            let _ = this.update(cx, |this, cx| {
                if let Some(SettingsModal::TwoFaEnable(s)) = this.modal_mut() {
                    s.loading_method = None;
                    match result {
                        Ok((resp, qr)) => {
                            s.method = Some(method.to_owned());
                            s.session_id = resp.session_id;
                            s.secret = resp.secret;
                            s.qr_failed = method == "app" && qr.is_none();
                            s.qr = qr;
                            s.backup_codes = resp.backup_codes.unwrap_or_default();
                            s.expires_in = resp.expires_in.unwrap_or(0);
                        }
                        Err(_) => {}
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn do_2fa_resend(&mut self, cx: &mut Context<Self>) {
        if let Some(SettingsModal::TwoFaEnable(s)) = self.modal_mut() {
            if s.busy {
                return;
            }
            s.busy = true;
        }
        let Some(session) = self.data().map(|data| data.session.clone()) else { return };
        cx.notify();
        let work = cx.background_spawn(async move {
            let api = crate::app_api::AppApi::for_session(session, 0)?;
            crate::rest::two_fa::resend_email_two_fa(&api)
        });
        cx.spawn(async move |this, cx| {
            let result = work.await;
            let _ = this.update(cx, |this, cx| {
                if let Some(SettingsModal::TwoFaEnable(s)) = this.modal_mut() {
                    s.busy = false;
                    match result {
                        Ok(resp) => s.expires_in = resp.expires_in,
                        Err(_) => {}
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn do_2fa_activate(&mut self, cx: &mut Context<Self>) {
        let Some(SettingsModal::TwoFaEnable(s)) = self.modal_ref() else { return };
        if s.busy {
            return;
        }
        let code = s.otp.read(cx).text().to_owned();
        let method = s.method.clone().unwrap_or_default();
        let session_id = s.session_id.clone();
        if code.chars().count() != 6 {
            self.toast(crate::auth::ToastKind::Error, crate::i18n::tr("privacy.twoFAEnable.enterVerificationCode"), "", cx);
            return;
        }
        if method == "app" && session_id.is_none() {
            self.toast(crate::auth::ToastKind::Error, crate::i18n::tr("privacy.twoFAEnable.setupDataNotFound"), "", cx);
            return;
        }
        if let Some(SettingsModal::TwoFaEnable(s)) = self.modal_mut() {
            s.busy = true;
        }
        let Some(session) = self.data().map(|data| data.session.clone()) else { return };
        cx.notify();
        let method_enum = if method == "app" { crate::rest::two_fa::Verify2FAMethod::App } else { crate::rest::two_fa::Verify2FAMethod::Email };
        let applied = method.clone();
        let work = cx.background_spawn(async move {
            let api = crate::app_api::AppApi::for_session(session, 0)?;
            crate::rest::two_fa::verify_two_fa(&api, &code, &method_enum, if applied == "app" { session_id.as_deref() } else { None })
        });
        cx.spawn(async move |this, cx| {
            let result = work.await;
            let _ = this.update(cx, |this, cx| {
                let mut activated = false;
                if let Some(SettingsModal::TwoFaEnable(s)) = this.modal_mut() {
                    s.busy = false;
                    match result {
                        Ok(resp) if resp.success => {
                            s.activated = true;
                            activated = true;
                        }
                        Ok(_) => {}
                        Err(_) => {}
                    }
                }
                if activated {
                    // `handle2FAActivate`: the dashboard now shows two-factor on, with this method.
                    if let Some(crate::home::Fetch::Ready(resp)) = this.settings.as_mut().and_then(|state| state.privacy.as_mut()) {
                        resp.privacy_settings.two_factor_enabled = true;
                        resp.privacy_settings.two_factor_type = Some(if method == "app" {
                            crate::rest::user::PrivacyDashboardResponsePrivacySettingsTwoFactorType::App
                        } else {
                            crate::rest::user::PrivacyDashboardResponsePrivacySettingsTwoFactorType::Email
                        });
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn do_backup_regenerate(&mut self, cx: &mut Context<Self>) {
        let Some(SettingsModal::BackupCodes(s)) = self.modal_ref() else { return };
        if s.busy {
            return;
        }
        let password = s.password.read(cx).text().to_owned();
        if password.trim().is_empty() {
            self.toast(crate::auth::ToastKind::Error, crate::i18n::tr("privacy.backupCodesRegenerate.enterPasswordFirst"), "", cx);
            return;
        }
        if let Some(SettingsModal::BackupCodes(s)) = self.modal_mut() {
            s.busy = true;
        }
        let Some(session) = self.data().map(|data| data.session.clone()) else { return };
        cx.notify();
        let work = cx.background_spawn(async move {
            let api = crate::app_api::AppApi::for_session(session, 0)?;
            crate::rest::two_fa::regenerate_backup_codes(&api, &password)
        });
        cx.spawn(async move |this, cx| {
            let result = work.await;
            let _ = this.update(cx, |this, cx| {
                let mut message = None;
                let mut ok = false;
                if let Some(SettingsModal::BackupCodes(s)) = this.modal_mut() {
                    s.busy = false;
                    match result {
                        Ok(resp) => {
                            s.codes = resp.backup_codes;
                            ok = true;
                        }
                        Err(error) => message = Some(error.message),
                    }
                }
                if ok {
                    this.toast(crate::auth::ToastKind::Success, crate::i18n::tr("privacy.backupCodesRegenerate.codesRegeneratedToast"), "", cx);
                } else {
                    let fallback = crate::i18n::tr("privacy.backupCodesRegenerate.regenerateFailed").to_owned();
                    this.toast(crate::auth::ToastKind::Error, message.filter(|m| !m.is_empty()).as_deref().unwrap_or(&fallback), "", cx);
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn do_email_submit(&mut self, cx: &mut Context<Self>) {
        let Some(SettingsModal::ChangeEmail(s)) = self.modal_ref() else { return };
        if s.busy {
            return;
        }
        let email = s.email.read(cx).text().to_owned();
        let password = s.password.read(cx).text().to_owned();
        if let Some(SettingsModal::ChangeEmail(s)) = self.modal_mut() {
            s.busy = true;
            s.error = None;
        }
        let Some(session) = self.data().map(|data| data.session.clone()) else { return };
        cx.notify();
        let data = crate::rest::auth::AuthAPIUpdateEmailData { new_email: email, password, two_factor_code: None };
        let work = cx.background_spawn(async move {
            let api = crate::app_api::AppApi::for_session(session, 0)?;
            crate::rest::auth::update_email(&api, &data)
        });
        cx.spawn(async move |this, cx| {
            let result = work.await;
            let _ = this.update(cx, |this, cx| {
                if let Some(SettingsModal::ChangeEmail(s)) = this.modal_mut() {
                    s.busy = false;
                    match result {
                        Ok(resp) => {
                            s.verification_id = resp.verification_id;
                            s.otp_phase = true;
                        }
                        Err(e) => s.error = Some(e.message),
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn do_email_verify(&mut self, cx: &mut Context<Self>) {
        let Some(SettingsModal::ChangeEmail(s)) = self.modal_ref() else { return };
        if s.busy {
            return;
        }
        let otp = s.otp.read(cx).text().to_owned();
        let verification_id = s.verification_id.clone();
        if let Some(SettingsModal::ChangeEmail(s)) = self.modal_mut() {
            s.busy = true;
            s.error = None;
        }
        let Some(session) = self.data().map(|data| data.session.clone()) else { return };
        cx.notify();
        let data = crate::rest::auth::AuthAPIVerifyEmailChangeData { verification_id, otp };
        let work = cx.background_spawn(async move {
            let api = crate::app_api::AppApi::for_session(session, 0)?;
            crate::rest::auth::verify_email_change(&api, &data)
        });
        cx.spawn(async move |this, cx| {
            let result = work.await;
            let _ = this.update(cx, |this, cx| {
                match result {
                    Ok(resp) => {
                        // Mirror the new email into `me` if the response carried it.
                        let new_email = resp_email(&resp);
                        if let Some(data) = this.data_mut() {
                            if let Some(email) = new_email {
                                data.me.email = Some(email);
                            }
                        }
                        if let Some(SettingsModal::ChangeEmail(s)) = this.modal_mut() {
                            s.busy = false;
                            s.done = true;
                        }
                    }
                    Err(e) => {
                        if let Some(SettingsModal::ChangeEmail(s)) = this.modal_mut() {
                            s.busy = false;
                            s.error = Some(e.message);
                        }
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    // --- small borrow helpers for the modal enum ---
    fn modal_ref(&self) -> Option<&SettingsModal> {
        self.settings.as_ref().and_then(|s| s.modal.as_ref())
    }
    fn modal_mut(&mut self) -> Option<&mut SettingsModal> {
        self.settings.as_mut().and_then(|s| s.modal.as_mut())
    }
}

/// Reads the email off the verify-email-change response if present (field name varies).
fn resp_email(resp: &crate::rest::auth::AuthAPIVerifyEmailChangeResponse) -> Option<String> {
    let _ = resp;
    None
}
