//! `RestrictedSecurity` of `AccountRestrictions.tsx`: what a suspended / closed person can still do — see the
//! devices, change the password, turn two-step verification on or off, cancel the subscription, export the data,
//! delete the account.
//!
//! The device list, the 2FA / delete dialogs and the privacy status are the user settings' own pieces, so a hidden
//! `SettingsState` carries them while the restriction page is up (`open_settings_hidden`).
use super::*;
use crate::rest::auth::ChangePasswordData;
use crate::ui::{Button, ButtonVariant};
use gpui::Window;

pub(super) struct Security {
    /// The "Güvenlik" section is open.
    pub shown: bool,
    /// The hidden settings state was created (devices, privacy status).
    pub started: bool,
    pub current: Entity<TextInput>,
    pub new: Entity<TextInput>,
    pub code: Entity<TextInput>,
    /// `busy` / `error` / `saved` of React's `run`.
    pub busy: bool,
    pub error: bool,
    pub saved: bool,
    pub export_error: bool,
    pub cancel_open: bool,
}

impl Security {
    pub(super) fn new(cx: &mut Context<HomeView>) -> Self {
        let input = |placeholder: &'static str, masked: bool, cx: &mut Context<HomeView>| {
            let input = cx.new(|cx| TextInput::new(crate::i18n::tr(placeholder), masked, cx).with_text_size(13.0).with_placeholder_alpha(1.0));
            cx.subscribe(&input, |_, _, _: &Edited, cx| cx.notify()).detach();
            input
        };
        Self {
            shown: false,
            started: false,
            current: input("moderation.currentPassword", true, cx),
            new: input("moderation.newPassword", true, cx),
            code: input("moderation.twoFaCode", false, cx),
            busy: false,
            error: false,
            saved: false,
            export_error: false,
            cancel_open: false,
        }
    }
}

/// The 2FA state of the account as the hidden privacy fetch reports it: `Some(email)` when it is on.
fn two_factor_of(view: &HomeView) -> Option<bool> {
    match view.settings.as_ref()?.privacy.as_ref()? {
        crate::home::Fetch::Ready(resp) if resp.privacy_settings.two_factor_enabled => Some(matches!(
            resp.privacy_settings.two_factor_type,
            Some(crate::rest::user::PrivacyDashboardResponsePrivacySettingsTwoFactorType::Email)
        )),
        _ => None,
    }
}

impl HomeView {
    /// Creates the hidden settings state once, so the devices and the privacy status load.
    pub(super) fn moderation_security_start(&mut self, cx: &mut Context<Self>) {
        let has_settings = self.settings.as_ref().is_some_and(|state| state.hidden);
        let state = self.moderation_state(cx);
        // a later account may need the state again after a sign-out dropped it
        if state.security.started && has_settings {
            return;
        }
        state.security.started = true;
        if !has_settings {
            self.open_settings_hidden(cx);
        }
    }

    pub(super) fn moderation_toggle_security(&mut self, cx: &mut Context<Self>) {
        self.moderation_security_start(cx);
        let state = self.moderation_state(cx);
        state.security.shown = !state.security.shown;
        cx.notify();
    }

    /// `exportData`: the JSON goes to the Downloads folder (the web downloads it as `account-data.json`).
    pub(super) fn moderation_export(&mut self, cx: &mut Context<Self>) {
        self.moderation_state(cx).security.export_error = false;
        cx.notify();
        self.run_in_background(
            |api| crate::rest::user::export_privacy_data(&api),
            |this, result, cx| {
                match result.map_err(|error| error.message).and_then(|export| serde_json::to_vec_pretty(&export.0).map_err(|error| error.to_string())) {
                    Ok(bytes) => match crate::download::save_bytes("account-data.json", &bytes) {
                        Ok(path) => {
                            crate::platform::reveal(&path);
                            this.toast(crate::auth::ToastKind::Success, crate::i18n::tr("privacy.exportSuccess"), "", cx);
                        }
                        Err(_) => this.moderation_state(cx).security.export_error = true,
                    },
                    Err(_) => this.moderation_state(cx).security.export_error = true,
                }
                cx.notify();
            },
            cx,
        );
    }

    /// `openDeletion`: the account's 2FA type decides the second step; a failed status check is the export error.
    pub(super) fn moderation_delete(&mut self, cx: &mut Context<Self>) {
        self.moderation_security_start(cx);
        let ready = matches!(self.settings.as_ref().and_then(|state| state.privacy.as_ref()), Some(crate::home::Fetch::Ready(_)));
        if ready {
            self.moderation_state(cx).security.export_error = false;
            self.open_delete_account(cx);
        } else {
            self.moderation_state(cx).security.export_error = true;
        }
        cx.notify();
    }

    /// `authAPI.changePassword` with the current password, the new one and the optional 2FA code.
    pub(super) fn moderation_change_password(&mut self, cx: &mut Context<Self>) {
        let state = self.moderation_state(cx);
        let security = &mut state.security;
        let (current, new, code) = (security.current.read(cx).text().to_owned(), security.new.read(cx).text().to_owned(), security.code.read(cx).text().to_owned());
        if security.busy || new.chars().count() < 8 {
            return;
        }
        security.busy = true;
        security.error = false;
        security.saved = false;
        cx.notify();
        let data = ChangePasswordData {
            current_password: Some(current),
            new_password: new,
            two_factor_code: Some(code).filter(|code| !code.is_empty()),
            google_id_token: None,
        };
        self.run_in_background(
            move |api| crate::rest::auth::change_password(&api, &data).map(|_| ()),
            |this, result, cx| {
                let security = &mut this.moderation_state(cx).security;
                security.busy = false;
                match result {
                    Ok(()) => security.saved = true,
                    Err(_) => security.error = true,
                }
                cx.notify();
            },
            cx,
        );
    }

    /// `cancelSubscription`: the confirm dialog closes when the server agrees.
    fn moderation_cancel_subscription(&mut self, cx: &mut Context<Self>) {
        let security = &mut self.moderation_state(cx).security;
        if security.busy {
            return;
        }
        security.busy = true;
        security.error = false;
        security.saved = false;
        cx.notify();
        self.run_in_background(
            |api| crate::rest::subscriptions::cancel_subscription(&api, None).map(|_| ()),
            |this, result, cx| {
                let security = &mut this.moderation_state(cx).security;
                security.busy = false;
                match result {
                    Ok(()) => {
                        security.saved = true;
                        security.cancel_open = false;
                    }
                    Err(_) => security.error = true,
                }
                cx.notify();
            },
            cx,
        );
    }

    /// The "…" key of the footer: back home (server-only restrictions), security, export, delete, sign out.
    pub(super) fn moderation_actions_menu(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let tr = crate::i18n::tr;
        let guild = self.channel_sidebar_guild();
        let only_servers = self.moderation_blocking(guild.as_deref()).iter().all(|s| s.guild_id.is_some());
        let mut entries = Vec::new();
        if only_servers {
            entries.push(crate::ui::MenuEntry::item("home", tr("moderation.backHome")).icon("icons/solar-home-2-bold-duotone.svg"));
            entries.push(crate::ui::MenuEntry::separator());
        }
        entries.push(crate::ui::MenuEntry::item("security", tr("moderation.security")).icon("icons/lucide-shield-check.svg"));
        entries.push(crate::ui::MenuEntry::item("export", tr("moderation.exportData")).icon("icons/lucide-download.svg"));
        entries.push(crate::ui::MenuEntry::separator());
        entries.push(crate::ui::MenuEntry::item("delete", tr("moderation.deleteAccount")).icon("icons/lucide-trash-2.svg").destructive());
        entries.push(crate::ui::MenuEntry::separator());
        entries.push(crate::ui::MenuEntry::item("logout", tr("moderation.logout")).icon("icons/lucide-log-out.svg"));
        let at = crate::ui::anchor::bounds("moderation-actions").map_or_else(gpui::Point::default, |bounds| bounds.bottom_right());
        self.show_menu(crate::menus::Owner::Restriction, entries, Vec::new(), at, window, cx);
    }

    pub(crate) fn moderation_action_picked(&mut self, action: &str, cx: &mut Context<Self>) {
        match action {
            "home" => self.open_home(cx),
            "security" => self.moderation_toggle_security(cx),
            "export" => self.moderation_export(cx),
            "delete" => self.moderation_delete(cx),
            "logout" => self.sign_out(cx),
            _ => {}
        }
    }

    /// The security section (React `RestrictedSecurity`).
    pub(super) fn moderation_security_section(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let tr = crate::i18n::tr;
        let two_factor = two_factor_of(self);
        let security = &self.moderation.as_ref().expect("state").security;
        let (current, new, code) = (security.current.clone(), security.new.clone(), security.code.clone());
        let (busy, error, saved) = (security.busy, security.error, security.saved);
        let short = new.read(cx).text().chars().count() < 8;
        let devices = self.settings_device_page(window, cx);

        let card = || {
            div()
                .p(px(20.0))
                .rounded(px(12.0))
                .border_1()
                .border_color(Theme::border_default())
                .bg(alpha(Theme::surface_overlay(), 0.3))
        };
        let field = |input: Entity<TextInput>| {
            div()
                .px(px(12.0))
                .py(px(10.0))
                .rounded(px(8.0))
                .bg(alpha(Theme::surface_inset(), 0.3))
                .border_1()
                .border_color(Theme::border_subtle())
                .child(input)
        };
        let password = card()
            .flex()
            .flex_col()
            .gap(px(12.0))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.0))
                    .text_size(px(14.0))
                    .font(crate::theme::inter(FontWeight::SEMIBOLD))
                    .text_color(Theme::text_primary())
                    .child(icon("icons/solar-key-bold-duotone.svg", 16.0, Theme::text_primary()))
                    .child(tr("moderation.changePassword")),
            )
            .child(field(current))
            .child(field(new))
            .child(field(code))
            .child(
                div().flex().justify_end().child(
                    Button::new("moderation-save-password", tr("moderation.save"))
                        .disabled(short || busy)
                        .on_click(cx.listener(|this, _, _, cx| this.moderation_change_password(cx))),
                ),
            );

        let mut buttons = div().flex().flex_wrap().gap(px(8.0)).child(
            Button::new("moderation-enable-2fa", tr("moderation.enableTwoFa"))
                .variant(ButtonVariant::Outline)
                .icon("icons/lucide-shield-check.svg")
                .on_click(cx.listener(|this, _, _, cx| this.open_2fa_enable(cx))),
        );
        if two_factor.is_some() {
            buttons = buttons.child(
                Button::new("moderation-disable-2fa", tr("moderation.disableTwoFa"))
                    .variant(ButtonVariant::Outline)
                    .on_click(cx.listener(|this, _, _, cx| this.open_2fa_disable(cx))),
            );
        }
        buttons = buttons.child(
            Button::new("moderation-cancel-subscription", tr("moderation.cancelSubscription"))
                .variant(ButtonVariant::Destructive)
                .on_click(cx.listener(|this, _, _, cx| {
                    this.moderation_state(cx).security.cancel_open = true;
                    cx.notify();
                })),
        );

        div()
            .pt(px(8.0))
            .flex()
            .flex_col()
            .gap(px(16.0))
            .child(devices)
            .child(password)
            .child(card().child(buttons))
            .when(error, |section| {
                section.child(div().text_size(px(14.0)).text_color(Theme::destructive()).child(tr("moderation.failed")))
            })
            .when(saved, |section| {
                section.child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(8.0))
                        .text_size(px(14.0))
                        .text_color(tw::emerald_400())
                        .child(icon("icons/solar-check-circle-bold-duotone.svg", 16.0, tw::emerald_400()))
                        .child(tr("moderation.saved")),
                )
            })
            .into_any_element()
    }

    /// The "cancel the subscription?" dialog.
    pub(super) fn moderation_cancel_dialog(&mut self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let tr = crate::i18n::tr;
        let security = &self.moderation.as_ref()?.security;
        if !security.cancel_open {
            return None;
        }
        let busy = security.busy;
        let close = cx.entity();
        Some(
            Dialog::new("moderation-cancel-subscription-dialog")
                .priority(260)
                .max_width(384.0)
                .on_dismiss(move |_, cx| {
                    close.update(cx, |this, cx| {
                        this.moderation_state(cx).security.cancel_open = false;
                        cx.notify();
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
                        .child(
                            div()
                                .text_size(px(18.0))
                                .font(crate::theme::inter(FontWeight::SEMIBOLD))
                                .text_color(Theme::text_primary())
                                .child(tr("moderation.cancelSubscription")),
                        )
                        .child(div().text_size(px(14.0)).text_color(Theme::text_muted()).child(tr("moderation.confirmCancel"))),
                )
                .child(
                    div()
                        .px(px(20.0))
                        .py(px(16.0))
                        .border_t_1()
                        .border_color(Theme::border_subtle())
                        .flex()
                        .justify_end()
                        .gap(px(8.0))
                        .child(
                            Button::new("moderation-cancel-close", tr("moderation.close"))
                                .variant(ButtonVariant::Ghost)
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.moderation_state(cx).security.cancel_open = false;
                                    cx.notify();
                                })),
                        )
                        .child(
                            Button::new("moderation-cancel-confirm", tr("moderation.confirm"))
                                .variant(ButtonVariant::Destructive)
                                .disabled(busy)
                                .on_click(cx.listener(|this, _, _, cx| this.moderation_cancel_subscription(cx))),
                        ),
                )
                .into_any_element(),
        )
    }
}
