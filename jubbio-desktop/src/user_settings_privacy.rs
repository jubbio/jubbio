//! The Privacy & security page (React `PrivacySettings.tsx`): "Privacy & data" (who may DM, analytics, marketing,
//! download my data), "Security" (password, Google account, two-factor), the session list and the danger zone.
//!
//! The three data settings are a draft saved with the panel's save bar, exactly as the web does (the page reports
//! `dirty` and the bar's Save / Revert call `save` / `reset`). The texts are the web's `privacy` namespace.
use super::*;
use crate::input::TextInput;
use crate::theme::tw;
use crate::ui::{Select, Separator, Switch};
use gpui::{Entity, FontWeight, IntoElement as _};
use std::path::PathBuf;

type Dm = crate::rest::user::PrivacyDashboardResponsePrivacySettingsAllowDirectMessages;
type ReqDm = crate::rest::user::UpdatePrivacySettingsRequestPrivacySettingsAllowDirectMessages;
type TwoFa = crate::rest::user::PrivacyDashboardResponsePrivacySettingsTwoFactorType;

/// The page's working copy of the three saved settings.
#[derive(Clone, PartialEq)]
pub struct PrivacyDraft {
    pub dm: Dm,
    pub analytics: bool,
    pub marketing: bool,
}

/// Everything else the page keeps while it is open: the inline password form and the Google card.
pub struct SecurityForm {
    pub password_open: bool,
    pub current: Entity<TextInput>,
    pub new_pw: Entity<TextInput>,
    pub confirm: Entity<TextInput>,
    pub code: Entity<TextInput>,
    pub google_password: Entity<TextInput>,
    /// A Google identity token proving who is setting the first password.
    pub verified_token: Option<String>,
    /// A Google token waiting for the account password before it is linked.
    pub link_token: Option<String>,
    pub changing: bool,
    pub linking: bool,
    pub unlinking: bool,
    pub verifying: bool,
    pub exporting: bool,
    pub google_error: String,
    pub cancel_google: Option<std::sync::Arc<std::sync::atomic::AtomicBool>>,
}

impl SecurityForm {
    fn new(cx: &mut Context<HomeView>) -> Self {
        let input = |placeholder: SharedString, masked: bool, cx: &mut Context<HomeView>| {
            cx.new(|cx| TextInput::new(placeholder, masked, cx))
        };
        Self {
            password_open: false,
            current: input(tr("privacy.enterCurrentPassword").into(), true, cx),
            new_pw: input(SharedString::default(), true, cx),
            confirm: input(SharedString::default(), true, cx),
            code: input(tr("privacy.twoFAModal.appCodeDesc").into(), false, cx),
            google_password: input(tr("privacy.enterCurrentPassword").into(), true, cx),
            verified_token: None,
            link_token: None,
            changing: false,
            linking: false,
            unlinking: false,
            verifying: false,
            exporting: false,
            google_error: String::new(),
            cancel_google: None,
        }
    }
}

fn tr(key: &'static str) -> &'static str {
    crate::i18n::tr(key)
}

fn t(key: &'static str) -> SharedString {
    SharedString::from(crate::i18n::tr(key).to_owned())
}


/// The two text lines of a row: `text-[15px] font-medium` over `text-[13px] mt-0.5`.
fn lines(title: SharedString, desc: SharedString, title_ink: gpui::Rgba, desc_ink: gpui::Rgba) -> gpui::Div {
    div()
        .flex_1()
        .min_w_0()
        .child(
            div()
                .text_size(px(15.0))
                .line_height(px(22.5))
                .font(crate::theme::inter(FontWeight::MEDIUM))
                .text_color(title_ink)
                .child(title),
        )
        .child(
            div()
                .mt(px(2.0))
                .text_size(px(13.0))
                .line_height(px(19.5))
                .font(crate::theme::inter(FontWeight::NORMAL))
                .text_color(desc_ink)
                .child(desc),
        )
}

/// The `size-8 rounded-lg` icon tile at the start of a row.
fn tile(icon_path: &'static str, background: gpui::Rgba, ink: gpui::Rgba) -> gpui::Div {
    div()
        .size(px(32.0))
        .flex_none()
        .flex()
        .items_center()
        .justify_center()
        .rounded(px(8.0))
        .bg(background)
        .child(icon(icon_path, 16.0, ink))
}

/// `rounded-xl bg-surface-overlay/40 border border-border-default overflow-hidden`
fn surface() -> gpui::Div {
    div()
        .w_full()
        .rounded(px(12.0))
        .border_1()
        .border_color(Theme::border_default())
        .bg(alpha(Theme::surface_overlay(), 0.4))
        .overflow_hidden()
}

fn divider(color: gpui::Rgba) -> gpui::Div {
    div().h(px(1.0)).w_full().bg(color)
}

/// `px-2.5 py-1 text-[11px] font-medium rounded-lg` pill ("Kapat", "Kaldır", "Yenile").
fn action_pill(label: SharedString, ink: gpui::Rgba, background: gpui::Rgba) -> gpui::Div {
    div()
        .flex_none()
        .px(px(10.0))
        .py(px(4.0))
        .rounded(px(8.0))
        .text_size(px(11.0))
        .line_height(px(16.5))
        .font(crate::theme::inter(FontWeight::MEDIUM))
        .text_color(ink)
        .bg(background)
        .child(label)
}

impl HomeView {
    /// Creates the draft and the form entities when the privacy dashboard arrives and reports whether the page
    /// has unsaved changes (the save bar follows).
    pub(super) fn privacy_sync(&mut self, cx: &mut Context<Self>) {
        let snapshot = match self.settings.as_ref().and_then(|state| state.privacy.as_ref()) {
            Some(crate::home::Fetch::Ready(resp)) => Some(PrivacyDraft::from_snapshot(&resp.privacy_settings)),
            _ => None,
        };
        if self.settings.as_ref().is_some_and(|state| state.privacy_form.is_none()) {
            let form = SecurityForm::new(cx);
            if let Some(state) = self.settings.as_mut() {
                state.privacy_form = Some(form);
            }
        }
        let Some(state) = self.settings.as_mut() else { return };
        let Some(saved) = snapshot else { return };
        if state.privacy_draft.is_none() {
            state.privacy_draft = Some(saved.clone());
        }
        state.dirty = state.privacy_draft.as_ref() != Some(&saved);
    }

    /// The save bar's Save: sends only what changed, like `savePrivacySettings`.
    pub(super) fn privacy_save(&mut self, cx: &mut Context<Self>) {
        let Some(session) = self.data().map(|data| data.session.clone()) else { return };
        let Some(state) = self.settings.as_mut() else { return };
        let (Some(draft), Some(crate::home::Fetch::Ready(resp))) = (state.privacy_draft.clone(), state.privacy.as_ref()) else {
            return;
        };
        let saved = PrivacyDraft::from_snapshot(&resp.privacy_settings);
        if draft == saved || state.saving {
            return;
        }
        state.saving = true;
        cx.notify();
        let request = crate::rest::user::UpdatePrivacySettingsRequest {
            privacy_settings: crate::rest::user::UpdatePrivacySettingsRequestPrivacySettings {
                allow_direct_messages: match draft.dm {
                    Dm::All => ReqDm::All,
                    Dm::Friends => ReqDm::Friends,
                    Dm::None => ReqDm::None,
                    Dm::Other => ReqDm::Other,
                },
                analytics_enabled: draft.analytics,
                marketing_enabled: draft.marketing,
            },
        };
        let work = cx.background_spawn(async move {
            let api = crate::app_api::AppApi::for_session(session, 0)?;
            crate::rest::user::update_privacy_settings(&api, &request).map(|_| ())
        });
        cx.spawn(async move |this, cx| {
            let result = work.await;
            let _ = this.update(cx, |this, cx| {
                let failed = result.as_ref().err().map(|error| error.message.clone());
                if let Some(state) = this.settings.as_mut() {
                    state.saving = false;
                    if failed.is_none() {
                        if let Some(crate::home::Fetch::Ready(resp)) = state.privacy.as_mut() {
                            resp.privacy_settings.allow_direct_messages = draft.dm.clone();
                            resp.privacy_settings.analytics_enabled = draft.analytics;
                            resp.privacy_settings.marketing_enabled = draft.marketing;
                        }
                        state.dirty = false;
                    }
                }
                match failed {
                    None => {
                        if let Some(me) = this.data_mut().map(|data| &mut data.me) {
                            me.allow_direct_messages = Some(
                                match draft.dm {
                                    Dm::Friends => "friends",
                                    Dm::None => "none",
                                    _ => "all",
                                }
                                .to_owned(),
                            );
                        }
                    }
                    Some(message) => this.toast(crate::auth::ToastKind::Error, tr("privacy.saveError"), &message, cx),
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// The save bar's Revert.
    pub(super) fn privacy_revert(&mut self) {
        if let Some(state) = self.settings.as_mut() {
            if let Some(crate::home::Fetch::Ready(resp)) = state.privacy.as_ref() {
                state.privacy_draft = Some(PrivacyDraft::from_snapshot(&resp.privacy_settings));
            }
            state.dirty = false;
        }
    }

    fn privacy_draft_mut(&mut self) -> Option<&mut PrivacyDraft> {
        self.settings.as_mut().and_then(|state| state.privacy_draft.as_mut())
    }

    fn security_form_mut(&mut self) -> Option<&mut SecurityForm> {
        self.settings.as_mut().and_then(|state| state.privacy_form.as_mut())
    }

    /// `handleExportData`: the JSON goes to the Downloads folder (the web downloads it as a file).
    fn privacy_export(&mut self, cx: &mut Context<Self>) {
        let Some(user) = self.data().map(|data| data.me.id) else { return };
        let Some(session) = self.data().map(|data| data.session.clone()) else { return };
        let Some(form) = self.security_form_mut() else { return };
        if form.exporting {
            return;
        }
        form.exporting = true;
        cx.notify();
        let work = cx.background_spawn(async move {
            let api = crate::app_api::AppApi::for_session(session, 0).map_err(|error| error.message)?;
            let export = crate::rest::user::export_privacy_data(&api).map_err(|error| error.message)?;
            let stamp = chrono::Utc::now().format("%Y-%m-%dT%H-%M-%S").to_string();
            let bytes = serde_json::to_vec_pretty(&export.0).map_err(|error| error.to_string())?;
            crate::download::save_bytes(&format!("user_data_{user}_{stamp}.json"), &bytes)
        });
        cx.spawn(async move |this, cx| {
            let result: Result<PathBuf, String> = work.await;
            let _ = this.update(cx, |this, cx| {
                if let Some(form) = this.security_form_mut() {
                    form.exporting = false;
                }
                match result {
                    Ok(path) => {
                        crate::platform::reveal(&path);
                        this.toast(crate::auth::ToastKind::Success, tr("privacy.exportSuccess"), "", cx);
                    }
                    Err(message) => this.toast(crate::auth::ToastKind::Error, tr("privacy.exportError"), &message, cx),
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// Opens the browser sign-in and hands back the Google identity token (`GoogleSignInButton`).
    fn privacy_google_token(&mut self, then: impl FnOnce(&mut Self, String, &mut Context<Self>) + 'static, cx: &mut Context<Self>) {
        use std::sync::{atomic::{AtomicBool, Ordering}, Arc};
        let Some(form) = self.security_form_mut() else { return };
        if let Some(running) = form.cancel_google.take() {
            running.store(true, Ordering::Relaxed);
            form.verifying = false;
            form.linking = false;
            cx.notify();
            return;
        }
        let attempt = Arc::new(AtomicBool::new(false));
        form.cancel_google = Some(attempt.clone());
        form.verifying = true;
        cx.notify();
        let cancel = attempt.clone();
        let work = cx.background_spawn(async move {
            let api = crate::api::Api::new().map_err(|error| error.to_string())?;
            let flow = crate::google::start_cancellable(cancel.clone())?;
            let code = flow
                .result
                .recv_timeout(std::time::Duration::from_secs(3 * 60))
                .map_err(|_| "timeout".to_string())??;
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
                if let Some(form) = this.security_form_mut() {
                    form.cancel_google = None;
                    form.verifying = false;
                }
                match result {
                    Ok(token) => then(this, token, cx),
                    Err(_) => cx.notify(),
                }
            });
        })
        .detach();
    }

    /// `handleChangePassword`: the inline form's submit.
    fn privacy_change_password(&mut self, cx: &mut Context<Self>) {
        let has_password = self.data().is_some_and(|data| data.me.has_password.unwrap_or(false));
        let two_factor = self.privacy_two_factor().is_some();
        let Some(form) = self.settings.as_ref().and_then(|state| state.privacy_form.as_ref()) else { return };
        if form.changing {
            return;
        }
        let (current, new_pw, confirm, code) = (
            form.current.read(cx).text().to_owned(),
            form.new_pw.read(cx).text().to_owned(),
            form.confirm.read(cx).text().to_owned(),
            form.code.read(cx).text().trim().to_owned(),
        );
        let token = form.verified_token.clone();
        let problem = if has_password && (current.is_empty() || new_pw.is_empty() || confirm.is_empty()) {
            Some(tr("privacy.fillAllFields"))
        } else if !has_password && token.is_none() {
            Some(tr("privacy.googleVerifyRequired"))
        } else if !has_password && (new_pw.is_empty() || confirm.is_empty()) {
            Some(tr("privacy.fillAllFields"))
        } else if crate::rules::validate_password(&new_pw).is_some() {
            Some(tr("privacy.enterValidPassword"))
        } else if new_pw != confirm {
            Some(tr("privacy.newPasswordsMismatch"))
        } else if has_password && two_factor && code.is_empty() {
            Some(tr("privacy.twoFAModal.enterDigitCode"))
        } else {
            None
        };
        if let Some(message) = problem {
            self.toast(crate::auth::ToastKind::Error, message, "", cx);
            return;
        }
        let Some(session) = self.data().map(|data| data.session.clone()) else { return };
        if let Some(form) = self.security_form_mut() {
            form.changing = true;
        }
        cx.notify();
        let data = crate::rest::auth::ChangePasswordData {
            current_password: has_password.then_some(current),
            new_password: new_pw,
            two_factor_code: (has_password && two_factor).then_some(code),
            google_id_token: if has_password { None } else { token },
        };
        let work = cx.background_spawn(async move {
            let api = crate::app_api::AppApi::for_session(session, 0)?;
            crate::rest::auth::change_password(&api, &data).map(|_| ())
        });
        cx.spawn(async move |this, cx| {
            let result = work.await;
            let _ = this.update(cx, |this, cx| {
                if let Some(form) = this.security_form_mut() {
                    form.changing = false;
                }
                match result {
                    Ok(()) if has_password => {
                        // the web signs out after changing a password
                        this.toast(crate::auth::ToastKind::Success, tr("privacy.passwordChangedRelogin"), "", cx);
                        this.settings = None;
                        this.sign_out(cx);
                    }
                    Ok(()) => {
                        this.toast(crate::auth::ToastKind::Success, tr("privacy.passwordSetSuccess"), "", cx);
                        if let Some(me) = this.data_mut().map(|data| &mut data.me) {
                            me.has_password = Some(true);
                        }
                        if let Some(form) = this.security_form_mut() {
                            form.verified_token = None;
                            form.password_open = false;
                        }
                    }
                    Err(error) => this.toast(crate::auth::ToastKind::Error, tr("privacy.passwordChangeError"), &error.message, cx),
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn privacy_google_unlink(&mut self, cx: &mut Context<Self>) {
        let Some(session) = self.data().map(|data| data.session.clone()) else { return };
        let Some(form) = self.security_form_mut() else { return };
        if form.unlinking {
            return;
        }
        form.unlinking = true;
        cx.notify();
        let work = cx.background_spawn(async move {
            let api = crate::app_api::AppApi::for_session(session, 0)?;
            crate::rest::auth::google_unlink(&api).map(|_| ())
        });
        cx.spawn(async move |this, cx| {
            let result = work.await;
            let _ = this.update(cx, |this, cx| {
                if let Some(form) = this.security_form_mut() {
                    form.unlinking = false;
                }
                match result {
                    Ok(()) => {
                        if let Some(me) = this.data_mut().map(|data| &mut data.me) {
                            me.google_linked = false;
                        }
                        this.toast(crate::auth::ToastKind::Success, tr("privacy.googleUnlinked"), "", cx);
                    }
                    Err(error) => this.toast(crate::auth::ToastKind::Error, tr("privacy.googleUnlinkError"), &error.message, cx),
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn privacy_google_link(&mut self, cx: &mut Context<Self>) {
        let Some(session) = self.data().map(|data| data.session.clone()) else { return };
        let Some(form) = self.settings.as_ref().and_then(|state| state.privacy_form.as_ref()) else { return };
        let (Some(token), false) = (form.link_token.clone(), form.linking) else { return };
        let password = form.google_password.read(cx).text().trim().to_owned();
        if password.is_empty() {
            return;
        }
        if let Some(form) = self.security_form_mut() {
            form.linking = true;
            form.google_error.clear();
        }
        cx.notify();
        let work = cx.background_spawn(async move {
            let api = crate::app_api::AppApi::for_session(session, 0)?;
            crate::rest::auth::google_link(&api, &token, &password).map(|_| ())
        });
        cx.spawn(async move |this, cx| {
            let result = work.await;
            let _ = this.update(cx, |this, cx| {
                match result {
                    Ok(()) => {
                        if let Some(form) = this.security_form_mut() {
                            form.linking = false;
                            form.link_token = None;
                        }
                        if let Some(me) = this.data_mut().map(|data| &mut data.me) {
                            me.google_linked = true;
                        }
                        this.toast(crate::auth::ToastKind::Success, tr("privacy.googleLinked"), "", cx);
                    }
                    Err(error) => {
                        let wrong = error.status == Some(401) || error.status == Some(400);
                        if let Some(form) = this.security_form_mut() {
                            form.linking = false;
                            form.google_error = if wrong { tr("privacy.invalidPassword").to_owned() } else { error.message };
                        }
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// `(two-factor on, method)` from the fetched dashboard.
    fn privacy_two_factor(&self) -> Option<TwoFa> {
        match self.settings.as_ref()?.privacy.as_ref()? {
            crate::home::Fetch::Ready(resp) if resp.privacy_settings.two_factor_enabled => {
                Some(resp.privacy_settings.two_factor_type.clone().unwrap_or(TwoFa::App))
            }
            _ => None,
        }
    }

    pub(super) fn settings_privacy_page(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        self.privacy_sync(cx);
        let Some(state) = self.settings.as_ref() else { return div().into_any_element() };
        let (resp, draft) = match (state.privacy.as_ref(), state.privacy_draft.as_ref()) {
            (Some(crate::home::Fetch::Ready(resp)), Some(draft)) => (resp.clone(), draft.clone()),
            (Some(crate::home::Fetch::Failed(_)), _) => {
                return error_row(SharedString::from(crate::i18n::tr("privacy.loadError"))).into_any_element()
            }
            _ => {
                // `size-8 border-[3px] border-border-default border-t-accent-primary rounded-full animate-spin`
                return div()
                    .flex()
                    .items_center()
                    .justify_center()
                    .py(px(80.0))
                    .child(crate::ui::spinner("privacy-spinner", 32.0, Theme::accent_primary()))
                    .into_any_element();
            }
        };
        let saved = PrivacyDraft::from_snapshot(&resp.privacy_settings);
        let data_dirty = draft.analytics != saved.analytics || draft.marketing != saved.marketing;
        let two_factor = self.privacy_two_factor();
        let me = self.data().map(|data| (data.me.has_password.unwrap_or(false), data.me.google_linked));
        let (has_password, google_linked) = me.unwrap_or((true, false));
        let exporting = state.privacy_form.as_ref().is_some_and(|form| form.exporting);

        // the long page only builds what is on screen (see `cull`)
        let cull = |window: &mut Window, cx: &mut Context<Self>, key: &'static str| super::page::cull(window, cx, key);
        let block = cull(window, cx, "privacy-cull-data");
        let privacy = {
            let body = block.visible.then(|| self.privacy_data_section(&draft, data_dirty, exporting, cx));
            div().relative().child(crate::ui::setting_panel::section_anchor("privacy-data")).child(block.wrap(body)).into_any_element()
        };
        let block = cull(window, cx, "privacy-cull-security");
        let security = {
            let body = block.visible.then(|| self.privacy_security_section(&resp, two_factor.clone(), has_password, google_linked, window, cx));
            div().relative().child(crate::ui::setting_panel::section_anchor("security")).child(block.wrap(body)).into_any_element()
        };
        let block = cull(window, cx, "privacy-cull-sessions");
        let sessions = {
            let body = block.visible.then(|| {
                div()
                    .relative()
                    .child(self.settings_device_page(window, cx))
                    .into_any_element()
            });
            div().relative().child(crate::ui::setting_panel::section_anchor("session-management")).child(block.wrap(body))
        };
        let block = cull(window, cx, "privacy-cull-danger");
        let danger = {
            let body = block.visible.then(|| self.privacy_danger_section(cx));
            block.wrap(body)
        };
        let rule = || Separator::horizontal().color(alpha(Theme::surface_overlay(), 0.7)).into_any_element();

        // profiling aid: `JUBBIO_BENCH_ONLY=data,security,sessions,danger` keeps only those sections
        let only = std::env::var("JUBBIO_BENCH_ONLY").ok();
        let keep = |name: &str| only.as_deref().is_none_or(|list| list.split(',').any(|item| item == name));
        // `space-y-8`: a separator between the sections, 32px around it
        super::page::page()
            .when(keep("data"), |page| page.culled(privacy))
            .child(rule())
            .when(keep("security"), |page| page.culled(security))
            .child(rule())
            .when(keep("sessions"), |page| page.culled(sessions))
            .child(rule())
            .when(keep("danger"), |page| page.culled(danger))
            .into_any_element()
    }

    fn privacy_data_section(&mut self, draft: &PrivacyDraft, data_dirty: bool, exporting: bool, cx: &mut Context<Self>) -> AnyElement {
        let dm_value = SharedString::from(match draft.dm {
            Dm::Friends => "friends",
            Dm::None => "none",
            _ => "everyone",
        });
        let dm_select = Select::new("privacy-dm", Some(dm_value))
            .height(36.0)
            .min_width(140.0)
            .option("everyone", t("privacy.everyone"))
            .option_icon("icons/solar-global-bold-duotone.svg")
            .option("friends", t("privacy.friendsOnly"))
            .option_icon("icons/solar-users-group-rounded-bold-duotone.svg")
            .option("none", t("privacy.nobody"))
            .option_icon("icons/solar-lock-bold-duotone.svg")
            .on_change({
                let view = cx.entity();
                move |value, _, cx| {
                    let dm = match value.as_ref() {
                        "friends" => Dm::Friends,
                        "none" => Dm::None,
                        _ => Dm::All,
                    };
                    view.update(cx, |this, cx| {
                        if let Some(draft) = this.privacy_draft_mut() {
                            draft.dm = dm;
                        }
                        cx.notify();
                    });
                }
            });
        let row = |id: &'static str, title: SharedString, desc: SharedString, checked: bool, toggle: fn(&mut PrivacyDraft)| {
            let flip = cx.listener(move |this, _: &gpui::ClickEvent, _, cx| {
                if let Some(draft) = this.privacy_draft_mut() {
                    toggle(draft);
                }
                cx.notify();
            });
            div()
                .id(id)
                .w_full()
                .flex()
                .items_center()
                .justify_between()
                .px(px(16.0))
                .py(px(12.0))
                .cursor_pointer()
                .hover(|style| style.bg(alpha(Theme::surface_overlay(), 0.5)))
                .on_click(flip)
                .child(lines(title, desc, Theme::text_secondary(), Theme::text_tertiary()).pr(px(12.0)))
                .child(
                    div()
                        .flex_none()
                        // the switch has its own click: a press on it must not toggle twice
                        .on_mouse_down(gpui::MouseButton::Left, |_, _, cx| cx.stop_propagation())
                        .child(Switch::new(SharedString::from(format!("{id}-switch")), checked).on_toggle(cx.listener(
                            move |this, _, _, cx| {
                                if let Some(draft) = this.privacy_draft_mut() {
                                    toggle(draft);
                                }
                                cx.notify();
                            },
                        ))),
                )
                .into_any_element()
        };
        let settings = surface()
            .child(
                div()
                    .w_full()
                    .flex()
                    .items_center()
                    .justify_between()
                    .px(px(16.0))
                    .py(px(12.0))
                    .child(lines(t("privacy.allowDirectMessages"), t("privacy.allowDirectMessagesDesc"), Theme::text_secondary(), Theme::text_tertiary()).pr(px(12.0)))
                    .child(div().flex_none().child(dm_select)),
            )
            .child(divider(Theme::border_default()))
            .child(row("privacy-analytics", t("privacy.analyticsTracking"), t("privacy.analyticsTrackingDesc"), draft.analytics, |draft| {
                draft.analytics = !draft.analytics
            }))
            .child(divider(Theme::border_default()))
            .child(row("privacy-marketing", t("privacy.marketingEmails"), t("privacy.marketingEmailsDesc"), draft.marketing, |draft| {
                draft.marketing = !draft.marketing
            }));
        // "Verilerimi indir"
        let blue = tw::blue_400();
        let download = surface().mt(px(12.0)).child(
            div()
                .id("privacy-export")
                .w_full()
                .flex()
                .items_center()
                .gap(px(12.0))
                .px(px(16.0))
                .py(px(12.0))
                .when(exporting, |button| button.opacity(0.5))
                .when(!exporting, |button| {
                    button
                        .cursor_pointer()
                        .hover(|style| style.bg(Theme::interactive_hover()))
                        .on_click(cx.listener(|this, _, _, cx| this.privacy_export(cx)))
                })
                .child(
                    div()
                        .size(px(32.0))
                        .flex_none()
                        .flex()
                        .items_center()
                        .justify_center()
                        .rounded(px(8.0))
                        .bg(alpha(tw::blue_500(), 0.2))
                        .child(if exporting {
                            crate::ui::spinner("privacy-export-spinner", 16.0, blue).into_any_element()
                        } else {
                            icon("icons/privacy-download.svg", 16.0, blue).into_any_element()
                        }),
                )
                .child(lines(
                    t(if exporting { "privacy.preparing" } else { "privacy.downloadMyData" }),
                    t(if exporting { "privacy.pleaseWait" } else { "privacy.downloadMyDataDesc" }),
                    Theme::text_secondary(),
                    Theme::text_tertiary(),
                )),
        );
        div()
            .relative()
            .child(crate::ui::SectionHeader::new(t("privacy.privacyAndData")).icon("icons/solar-lock-bold-duotone.svg").inks(Theme::text_tertiary(), Theme::text_secondary()).description(t("privacy.privacyAndDataDesc")).mb(24.0).element())
            .when(data_dirty, |section| {
                section.child(
                    div()
                        .mb(px(12.0))
                        .p(px(12.0))
                        .rounded(px(12.0))
                        .border_1()
                        .border_color(alpha(tw::amber_500(), 0.2))
                        .bg(alpha(tw::amber_500(), 0.05))
                        .flex()
                        .items_start()
                        .gap(px(8.0))
                        .child(div().mt(px(2.0)).flex_none().child(icon("icons/solar-danger-triangle-bold-duotone.svg", 16.0, tw::amber_400())))
                        .child(
                            div()
                                .text_size(px(13.0))
                                .line_height(px(19.5))
                                .text_color(if Theme::is_dark() { tw::amber_200() } else { tw::amber_700() })
                                .child(t("privacy.dataPrivacyWarning")),
                        ),
                )
            })
            .child(settings)
            .child(download)
            .into_any_element()
    }

    fn privacy_security_section(
        &mut self,
        resp: &crate::rest::user::PrivacyDashboardResponse,
        two_factor: Option<TwoFa>,
        has_password: bool,
        google_linked: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let password = self.privacy_password_card(resp, has_password, window, cx);
        let google = self.privacy_google_card(has_password, google_linked, cx);
        let enabled = two_factor.is_some();
        let (green_text, green_bg) = (if Theme::is_dark() { tw::green_200() } else { tw::green_700() }, alpha(tw::green_500(), 0.2));
        let green_dim = if Theme::is_dark() { alpha(tw::green_400(), 0.8) } else { alpha(tw::green_600(), 0.8) };
        let mut two = div().w_full().rounded(px(12.0)).overflow_hidden().border_1();
        two = if enabled {
            two.bg(if Theme::is_dark() { alpha(tw::green_900(), 0.2) } else { alpha(tw::green_500(), 0.1) })
                .border_color(if Theme::is_dark() { alpha(tw::green_800(), 0.5) } else { alpha(tw::green_500(), 0.2) })
        } else {
            two.bg(alpha(Theme::surface_overlay(), 0.4)).border_color(Theme::border_default())
        };
        let method = match two_factor {
            Some(TwoFa::Email) => tr("privacy.emailMethod"),
            _ => tr("privacy.app"),
        };
        let title = div()
            .flex()
            .items_baseline()
            .child(
                div()
                    .text_size(px(15.0))
                    .line_height(px(22.5))
                    .font(crate::theme::inter(FontWeight::MEDIUM))
                    .text_color(if enabled { green_text } else { Theme::text_secondary() })
                    .child(t("privacy.twoFactorAuth")),
            )
            .when(enabled, |title| {
                title.child(
                    div()
                        .ml(px(6.0))
                        .text_size(px(11.0))
                        .text_color(green_dim)
                        .child(SharedString::from(format!("({method})"))),
                )
            });
        let two_row = div()
            .id("privacy-2fa")
            .w_full()
            .flex()
            .items_center()
            .gap(px(12.0))
            .px(px(16.0))
            .py(px(12.0))
            .cursor_pointer()
            .hover(|style| style.bg(Theme::interactive_muted()))
            .on_click(cx.listener(move |this, _, _, cx| {
                if enabled {
                    this.open_2fa_disable(cx)
                } else {
                    this.open_2fa_enable(cx)
                }
            }))
            .child(tile(
                "icons/solar-lock-bold-duotone.svg",
                if enabled { green_bg } else { alpha(Theme::surface_overlay(), 0.7) },
                if enabled { tw::green_400() } else { Theme::text_secondary() },
            ))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .child(title)
                    .child(
                        div()
                            .mt(px(2.0))
                            .text_size(px(13.0))
                            .line_height(px(19.5))
                            .text_color(if enabled { green_dim } else { Theme::text_tertiary() })
                            .child(t(if enabled { "privacy.accountProtected" } else { "privacy.protectAccountWithExtraSecurity" })),
                    ),
            )
            .child(if enabled {
                action_pill(t("privacy.turnOff"), if Theme::is_dark() { tw::red_200() } else { tw::red_600() }, alpha(tw::red_500(), 0.2)).into_any_element()
            } else {
                icon("icons/lucide-chevron-right.svg", 16.0, Theme::text_tertiary()).into_any_element()
            });
        two = two.child(two_row);
        if matches!(two_factor, Some(TwoFa::App)) {
            two = two.child(divider(if Theme::is_dark() { alpha(tw::green_800(), 0.3) } else { alpha(tw::green_500(), 0.2) })).child(
                div()
                    .id("privacy-backup")
                    .w_full()
                    .flex()
                    .items_center()
                    .gap(px(12.0))
                    .px(px(16.0))
                    .py(px(12.0))
                    .cursor_pointer()
                    .hover(|style| style.bg(alpha(tw::green_500(), 0.1)))
                    .on_click(cx.listener(|this, _, _, cx| this.open_backup_regenerate(cx)))
                    .child(tile("icons/solar-key-bold-duotone.svg", alpha(tw::orange_500(), 0.2), tw::orange_400()))
                    .child(lines(t("privacy.backupCodesLabel"), t("privacy.regenerateBackupCodes"), Theme::text_secondary(), Theme::text_tertiary()))
                    .child(action_pill(
                        t("privacy.regenerate"),
                        if Theme::is_dark() { tw::orange_400() } else { tw::orange_500() },
                        alpha(tw::orange_500(), 0.2),
                    )),
            );
        }
        div()
            .relative()
            .child(crate::ui::SectionHeader::new(t("privacy.security")).icon("icons/solar-shield-check-bold-duotone.svg").inks(Theme::text_tertiary(), Theme::text_secondary()).description(t("privacy.securityDesc")).mb(24.0).element())
            .child(div().flex().flex_col().gap(px(12.0)).child(password).child(google).child(two))
            .into_any_element()
    }

    /// The collapsible "change password" card.
    fn privacy_password_card(
        &mut self,
        resp: &crate::rest::user::PrivacyDashboardResponse,
        has_password: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let Some(form) = self.settings.as_ref().and_then(|state| state.privacy_form.as_ref()) else {
            return div().into_any_element();
        };
        let open = form.password_open;
        let subtitle = if !has_password {
            tr("privacy.setPasswordDesc").to_owned()
        } else if let Some(changed) = resp.password_last_changed.as_deref().and_then(|value| chrono::DateTime::parse_from_rfc3339(value).ok()) {
            crate::i18n::format("privacy.lastChangedShort", &[("date", &crate::dates::date(&changed.with_timezone(&chrono::Local), crate::dates::DateStyle::Short))])
        } else {
            tr("privacy.enterCurrentPasswordToChange").to_owned()
        };
        let head = div()
            .id("privacy-password-toggle")
            .w_full()
            .flex()
            .items_center()
            .gap(px(12.0))
            .px(px(16.0))
            .py(px(12.0))
            .cursor_pointer()
            .hover(|style| style.bg(Theme::interactive_muted()))
            .on_click(cx.listener(|this, _, _, cx| {
                if let Some(form) = this.security_form_mut() {
                    form.password_open = !form.password_open;
                }
                cx.notify();
            }))
            .child(tile(
                "icons/solar-key-bold-duotone.svg",
                if open { alpha(tw::blue_500(), 0.2) } else { alpha(Theme::surface_overlay(), 0.7) },
                if open { tw::blue_400() } else { Theme::text_secondary() },
            ))
            .child(lines(
                t(if has_password { "privacy.changePassword" } else { "privacy.setPassword" }),
                SharedString::from(subtitle),
                Theme::text_secondary(),
                Theme::text_tertiary(),
            ))
            .child(icon("icons/lucide-chevron-down.svg", 16.0, Theme::text_tertiary()).when(open, |chevron| {
                chevron.with_transformation(gpui::Transformation::rotate(gpui::radians(std::f32::consts::PI)))
            }));
        let mut card = surface().child(head);
        if open {
            card = card.child(self.privacy_password_form(has_password, window, cx));
        }
        card.into_any_element()
    }

    fn privacy_password_form(&mut self, has_password: bool, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let two_factor = self.privacy_two_factor().is_some();
        let Some(form) = self.settings.as_ref().and_then(|state| state.privacy_form.as_ref()) else {
            return div().into_any_element();
        };
        let (current, new_pw, confirm, code) = (form.current.clone(), form.new_pw.clone(), form.confirm.clone(), form.code.clone());
        let (changing, verifying, verified) = (form.changing, form.verifying, form.verified_token.is_some());
        let new_text = new_pw.read(cx).text().to_owned();
        let confirm_text = confirm.read(cx).text().to_owned();
        let current_text = current.read(cx).text().to_owned();
        let mismatch = !new_text.is_empty() && !confirm_text.is_empty() && new_text != confirm_text;
        let valid = !new_text.is_empty() && crate::rules::validate_password(&new_text).is_none();
        let identity_ok = if has_password { !current_text.is_empty() } else { verified };
        let disabled = !identity_ok || new_text.is_empty() || confirm_text.is_empty() || !valid || mismatch;
        let reason = if !has_password && !verified {
            tr("privacy.verifyGoogleFirst")
        } else if has_password && current_text.is_empty() {
            tr("privacy.enterCurrentPasswordFirst")
        } else if new_text.is_empty() {
            tr("privacy.enterNewPassword")
        } else if confirm_text.is_empty() {
            tr("privacy.confirmNewPassword")
        } else if !valid {
            tr("privacy.passwordRequirementsNotMet")
        } else if mismatch {
            tr("privacy.passwordsMustMatch")
        } else {
            ""
        };
        let new_focused = new_pw.read(cx).is_focused(window);
        let confirm_focused = confirm.read(cx).is_focused(window);
        let label = |text: &'static str| {
            div()
                .flex()
                .text_size(px(13.0))
                .line_height(px(19.5))
                .text_color(Theme::text_tertiary())
                .child(t(text))
                .child(div().text_color(alpha(tw::red_500(), 0.9)).child("*"))
        };
        let field = |id: &'static str, input: &Entity<TextInput>| {
            crate::ui::Field::new(id, input).password().box_height(44.0)
        };
        let mut body = div()
            .w_full()
            .flex()
            .flex_col()
            .gap(px(16.0))
            .p(px(16.0))
            .pt(px(12.0))
            .border_t_1()
            .border_color(Theme::border_default());
        body = if has_password {
            body.child(div().flex().flex_col().gap(px(6.0)).child(label("privacy.currentPassword")).child(field("privacy-current", &current)))
        } else {
            body.child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(12.0))
                    .child(div().text_size(px(13.0)).line_height(px(19.5)).text_color(Theme::text_tertiary()).child(t("privacy.googleSetPasswordHint")))
                    .child(if verified {
                        div()
                            .flex()
                            .items_center()
                            .gap(px(10.0))
                            .rounded(px(12.0))
                            .border_1()
                            .border_color(alpha(tw::green_500(), 0.2))
                            .bg(alpha(tw::green_500(), 0.1))
                            .px(px(16.0))
                            .py(px(12.0))
                            .child(
                                div()
                                    .size(px(24.0))
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .rounded_full()
                                    .bg(alpha(tw::green_500(), 0.2))
                                    .child(icon("icons/lucide-check.svg", 14.0, tw::green_400())),
                            )
                            .child(
                                div()
                                    .text_size(px(14.0))
                                    .font(crate::theme::inter(FontWeight::MEDIUM))
                                    .text_color(tw::green_400())
                                    .child(t("privacy.googleVerified")),
                            )
                            .into_any_element()
                    } else {
                        self.privacy_google_button(verifying, cx, |this, token, cx| {
                            if let Some(form) = this.security_form_mut() {
                                form.verified_token = Some(token);
                            }
                            cx.notify();
                        })
                    }),
            )
        };
        body = body
            .child(div().flex().flex_col().gap(px(6.0)).child(label("privacy.newPassword")).child(field("privacy-new", &new_pw))
                .children(new_focused.then(|| crate::auth::password_rules(&new_text))))
            .child(div().flex().flex_col().gap(px(6.0)).child(label("privacy.newPasswordConfirm")).child(field("privacy-confirm", &confirm))
                .children(confirm_focused.then(|| crate::auth::password_rules(&confirm_text))));
        if has_password && two_factor {
            body = body.child(div().flex().flex_col().gap(px(6.0)).child(label("privacy.twoFAModal.twoFAVerification")).child(field("privacy-code", &code).box_height(44.0)));
        }
        if mismatch {
            body = body.child(div().text_size(px(12.0)).text_color(tw::red_400()).child(t("privacy.passwordMismatch")));
        }
        body = body.child(
            crate::ui::Btn::new("privacy-password-submit", tr(if has_password { "privacy.updatePassword" } else { "privacy.setPassword" }))
                .loading(changing)
                .disabled(disabled)
                .on_click(cx.listener(|this, _, _, cx| this.privacy_change_password(cx))),
        );
        let _ = reason;
        body.into_any_element()
    }

    /// `GoogleSignInButton`: the white "Continue with Google" button.
    fn privacy_google_button(
        &mut self,
        busy: bool,
        cx: &mut Context<Self>,
        then: impl Fn(&mut Self, String, &mut Context<Self>) + Clone + 'static,
    ) -> AnyElement {
        div()
            .id("privacy-google-button")
            .w_full()
            .h(px(44.0))
            .flex()
            .items_center()
            .justify_center()
            .gap(px(12.0))
            .rounded(px(12.0))
            .border_1()
            .border_color(Theme::border_default())
            .bg(alpha(Theme::surface_overlay(), 0.5))
            .cursor_pointer()
            .hover(|style| style.bg(Theme::interactive_hover()))
            .when(busy, |button| button.opacity(0.7))
            .on_click(cx.listener(move |this, _, _, cx| this.privacy_google_token(then.clone(), cx)))
            .child(gpui::img("icons/google.svg").size(px(18.0)))
            .child(
                div()
                    .text_size(px(14.0))
                    .font(crate::theme::inter(FontWeight::MEDIUM))
                    .text_color(Theme::text_primary())
                    .child(t(if busy { "privacy.linking" } else { "auth.google.continueWith" })),
            )
            .into_any_element()
    }

    /// The Google account card: linked (blue, "Kaldır") or the link prompt.
    fn privacy_google_card(&mut self, has_password: bool, linked: bool, cx: &mut Context<Self>) -> AnyElement {
        let Some(form) = self.settings.as_ref().and_then(|state| state.privacy_form.as_ref()) else {
            return div().into_any_element();
        };
        let (unlinking, linking, link_token, verifying) = (form.unlinking, form.linking, form.link_token.is_some(), form.verifying);
        let google_password = form.google_password.clone();
        let error = form.google_error.clone();
        let dark = Theme::is_dark();
        if linked {
            let ink = if dark { tw::blue_200() } else { tw::blue_700() };
            let dim = if dark { alpha(tw::blue_400(), 0.8) } else { alpha(tw::blue_600(), 0.8) };
            return div()
                .w_full()
                .rounded(px(12.0))
                .overflow_hidden()
                .border_1()
                .border_color(if dark { alpha(tw::blue_800(), 0.5) } else { alpha(tw::blue_500(), 0.2) })
                .bg(if dark { alpha(tw::blue_900(), 0.2) } else { alpha(tw::blue_500(), 0.1) })
                .child(
                    div()
                        .id("privacy-google-unlink")
                        .w_full()
                        .flex()
                        .items_center()
                        .gap(px(12.0))
                        .px(px(16.0))
                        .py(px(12.0))
                        .when(has_password && !unlinking, |row| {
                            row.cursor_pointer()
                                .hover(|style| style.bg(alpha(tw::blue_500(), 0.1)))
                                .on_click(cx.listener(|this, _, _, cx| this.privacy_google_unlink(cx)))
                        })
                        .when(!has_password, |row| row.opacity(0.7))
                        .child(
                            div()
                                .size(px(32.0))
                                .flex_none()
                                .flex()
                                .items_center()
                                .justify_center()
                                .rounded(px(8.0))
                                .bg(alpha(tw::blue_500(), 0.2))
                                .child(gpui::img("icons/google.svg").size(px(16.0))),
                        )
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .child(
                                    div()
                                        .flex()
                                        .items_baseline()
                                        .child(
                                            div()
                                                .text_size(px(15.0))
                                                .line_height(px(22.5))
                                                .font(crate::theme::inter(FontWeight::MEDIUM))
                                                .text_color(ink)
                                                .child(t("privacy.googleAccount")),
                                        )
                                        .child(
                                            div()
                                                .ml(px(6.0))
                                                .text_size(px(11.0))
                                                .text_color(if dark { tw::blue_400() } else { tw::blue_600() })
                                                .child(SharedString::from(format!("({})", tr("privacy.linked")))),
                                        ),
                                )
                                .child(
                                    div()
                                        .mt(px(2.0))
                                        .text_size(px(13.0))
                                        .line_height(px(19.5))
                                        .text_color(dim)
                                        .child(t(if has_password { "privacy.googleUnlinkDesc" } else { "privacy.googleNeedPasswordFirst" })),
                                ),
                        )
                        .children(has_password.then(|| {
                            if unlinking {
                                crate::ui::spinner("privacy-google-unlinking", 16.0, tw::blue_400()).into_any_element()
                            } else {
                                action_pill(t("privacy.unlink"), if dark { tw::red_200() } else { tw::red_600() }, alpha(tw::red_500(), 0.2)).into_any_element()
                            }
                        })),
                )
                .into_any_element();
        }
        let mut body = div().w_full().px(px(16.0)).py(px(12.0)).child(
            div()
                .flex()
                .items_center()
                .gap(px(12.0))
                .mb(px(12.0))
                .child(
                    div()
                        .size(px(32.0))
                        .flex_none()
                        .flex()
                        .items_center()
                        .justify_center()
                        .rounded(px(8.0))
                        .bg(alpha(Theme::surface_overlay(), 0.7))
                        .child(gpui::img("icons/google.svg").size(px(16.0))),
                )
                .child(lines(t("privacy.googleAccount"), t("privacy.googleLinkDesc"), Theme::text_secondary(), Theme::text_tertiary())),
        );
        body = if link_token {
            let cancel = cx.listener(|this, _, _, cx| {
                if let Some(form) = this.security_form_mut() {
                    form.link_token = None;
                    form.google_error.clear();
                }
                cx.notify();
            });
            body.child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(12.0))
                    .pt(px(8.0))
                    .border_t_1()
                    .border_color(Theme::border_default())
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap(px(8.0))
                            .pt(px(8.0))
                            .child(div().text_size(px(12.0)).text_color(Theme::text_tertiary()).child(t("privacy.confirmPassword")))
                            .child(crate::ui::Field::new("privacy-google-password", &google_password).password().error(error)),
                    )
                    .child(
                        div()
                            .flex()
                            .gap(px(8.0))
                            .child(
                                div()
                                    .id("privacy-google-cancel")
                                    .flex_1()
                                    .h(px(36.0))
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .rounded(px(8.0))
                                    .bg(alpha(Theme::surface_inset(), 0.4))
                                    .text_size(px(14.0))
                                    .font(crate::theme::inter(FontWeight::MEDIUM))
                                    .text_color(Theme::text_secondary())
                                    .cursor_pointer()
                                    .hover(|style| style.bg(Theme::interactive_muted()))
                                    .on_click(cancel)
                                    .child(t("privacy.cancel")),
                            )
                            .child(
                                div()
                                    .id("privacy-google-link")
                                    .flex_1()
                                    .h(px(36.0))
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .rounded(px(8.0))
                                    .border_1()
                                    .border_color(alpha(tw::blue_500(), 0.3))
                                    .bg(alpha(tw::blue_500(), 0.2))
                                    .text_size(px(14.0))
                                    .font(crate::theme::inter(FontWeight::MEDIUM))
                                    .text_color(if dark { tw::blue_200() } else { tw::blue_700() })
                                    .when(linking, |button| button.opacity(0.5))
                                    .when(!linking, |button| {
                                        button
                                            .cursor_pointer()
                                            .hover(|style| style.bg(alpha(tw::blue_500(), 0.3)))
                                            .on_click(cx.listener(|this, _, _, cx| this.privacy_google_link(cx)))
                                    })
                                    .child(t(if linking { "privacy.linking" } else { "privacy.linkGoogle" })),
                            ),
                    ),
            )
        } else {
            body.child(self.privacy_google_button(verifying, cx, |this, token, cx| {
                if let Some(form) = this.security_form_mut() {
                    form.link_token = Some(token);
                    form.google_error.clear();
                }
                cx.notify();
            }))
        };
        surface().child(body).into_any_element()
    }

    fn privacy_danger_section(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let dark = Theme::is_dark();
        let red = if dark { tw::red_400() } else { tw::red_500() };
        div()
            .child(crate::ui::SectionHeader::new(t("privacy.dangerZone")).icon("icons/solar-trash-bin-trash-bold-duotone.svg").inks(red, if dark { tw::red_300() } else { tw::red_600() }).description(t("privacy.dangerZoneDesc")).mb(24.0).element())
            .child(
                div()
                    .w_full()
                    .rounded(px(12.0))
                    .overflow_hidden()
                    .border_1()
                    .border_color(if dark { alpha(tw::red_800(), 0.5) } else { alpha(tw::red_500(), 0.2) })
                    .bg(if dark { alpha(tw::red_900(), 0.2) } else { alpha(tw::red_500(), 0.1) })
                    .child(
                        div()
                            .id("privacy-delete")
                            .w_full()
                            .flex()
                            .items_center()
                            .gap(px(12.0))
                            .px(px(16.0))
                            .py(px(12.0))
                            .cursor_pointer()
                            .hover(|style| style.bg(alpha(tw::red_500(), 0.15)))
                            .on_click(cx.listener(|this, _, _, cx| this.open_delete_account(cx)))
                            .child(tile("icons/solar-trash-bin-trash-bold-duotone.svg", alpha(tw::red_500(), if dark { 0.2 } else { 0.15 }), red))
                            .child(lines(
                                t("privacy.deleteMyAccount"),
                                t("privacy.deleteAccountPermanently"),
                                if dark { tw::red_200() } else { tw::red_700() },
                                red,
                            )),
                    ),
            )
            .into_any_element()
    }
}

impl PrivacyDraft {
    pub fn from_snapshot(settings: &crate::rest::user::PrivacyDashboardResponsePrivacySettings) -> Self {
        Self {
            dm: match settings.allow_direct_messages {
                Dm::Friends => Dm::Friends,
                Dm::None => Dm::None,
                _ => Dm::All,
            },
            analytics: settings.analytics_enabled,
            marketing: settings.marketing_enabled,
        }
    }
}
