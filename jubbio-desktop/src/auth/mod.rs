//! Auth screens ported from the React client / the Slint client (`jubbio-native/src/auth`).
//!
//! `mod.rs` holds the state and the flows (login, register, forgot password, OTP, 2FA, Google,
//! saved accounts); `view.rs` the screens; `dialogs.rs` the OTP / 2FA / Google / legal / calendar
//! dialogs. Reset-password and e-mail-verification screens (opened from links) are not ported yet.
mod dialogs;
mod qr;
mod view;

use crate::api::{Api, ApiError, GoogleOutcome, LoginOutcome, RegisterOutcome};
use crate::dates::{self, Ymd};
use crate::home::{load_data, HomeData, HomeView};
use crate::input::{Edited, Submit, TextInput};
use crate::session::{self, RestoreError};
use crate::store;
use gpui::{prelude::*, Context, Entity, Window};
use std::collections::HashSet;
use std::sync::{Arc, atomic::{AtomicBool, Ordering}};
use std::time::{Duration, Instant};

const RESEND_WAIT: Duration = Duration::from_secs(60);
const TWOFA_RESEND_WAIT: Duration = Duration::from_secs(90);

/// Which screen is showing. `Accounts` is the login screen in its saved-accounts mode.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Step {
    Accounts,
    Form,
    Register,
    ForgotPassword,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Field {
    LEmail,
    LPassword,
    Relogin,
    RReferral,
    REmail,
    RDisplay,
    RUsername,
    RPassword,
    FEmail,
    OCode,
    TCode,
    GlPassword,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum OtpPurpose {
    Register,
    Login,
}

struct Otp {
    id: String,
    email: String,
    title: &'static str,
    purpose: OtpPurpose,
    expires_at: Instant,
    resend_at: Instant,
    busy: bool,
    resending: bool,
}

struct TwoFa {
    login_ticket: String,
    user: i64,
    method: String,
    backup: bool,
    resend_at: Option<Instant>,
    busy: bool,
}

struct GBirth {
    message: String,
    date: Option<Ymd>,
    busy: bool,
}

struct GLink {
    user: i64,
    message: String,
    error: String,
    busy: bool,
}

struct Calendar {
    /// 0 = register form, 1 = Google birth-date dialog.
    target: i32,
    view: (i32, u32),
}

pub(crate) use view::password_rules;

/// The toast kinds are the kit's (`jubbio_ui::ToastKind`).
pub(crate) use jubbio_ui::ToastKind;

#[derive(Default, Clone, Copy)]
struct Focus {
    l_email: bool,
    r_email: bool,
    r_display: bool,
    r_username: bool,
    r_password: bool,
}

pub struct AuthUi {
    pub step: Step,
    /// Amber banner when the server expired a live session (not a manual logout).
    pub session_expired: bool,
    accounts: Vec<store::Account>,
    /// Only while adding an account. Back can resume the live session even
    /// when the OS credential store is unavailable or the device is offline.
    add_account_from: Option<Box<(crate::C, crate::api::Me)>>,
    expired: HashSet<i64>,
    busy_account: Option<i64>,
    /// The expired account whose re-login password field is currently shown. Only ONE expired row
    /// reveals the shared `relogin` input at a time, so typing/submitting never bleeds across rows.
    relogin_account: Option<i64>,
    busy: bool,
    google_attempt: Option<Arc<AtomicBool>>,
    qr: qr::Flow,

    l_email: Entity<TextInput>,
    l_password: Entity<TextInput>,
    relogin: Entity<TextInput>,
    r_referral: Entity<TextInput>,
    r_email: Entity<TextInput>,
    r_display: Entity<TextInput>,
    r_username: Entity<TextInput>,
    r_password: Entity<TextInput>,
    f_email: Entity<TextInput>,
    o_code: Entity<TextInput>,
    t_code: Entity<TextInput>,
    gl_password: Entity<TextInput>,

    l_email_error: String,
    r_email_error: String,
    r_username_error: String,
    r_referral_error: String,
    f_submitted: bool,
    hosted: Option<String>,
    newsletter: bool,
    reg_date: Option<Ymd>,
    reg_email: String,
    login_email: String,
    login_password: String,
    google_id_token: Option<String>,

    otp: Option<Otp>,
    tfa: Option<TwoFa>,
    gbirth: Option<GBirth>,
    glink: Option<GLink>,
    legal: Option<(String, String)>,
    calendar: Option<Calendar>,
    /// Sonner (`jubbio_ui::ToastHost`), created on the first toast.
    toast_host: Option<gpui::Entity<jubbio_ui::ToastHost>>,
    /// Whether the window is the active one (a message banner is drawn in the app only then; otherwise the OS shows it).
    pub(crate) window_active: bool,
    focus: Focus,
    focus_next: Option<Field>,
    ticking: bool,
    backdrop: Entity<view::Backdrop>,
}

enum Next {
    Home(Result<HomeData, RestoreError>, Option<NewsletterOptIn>),
    Otp { id: String, ttl: i64, email: String },
    TwoFa { user: i64, method: String, login_ticket: String },
    Failed(ApiError),
}

struct NewsletterOptIn {
    api: Api,
    access_token: String,
    email: String,
    user_id: i64,
}

impl NewsletterOptIn {
    fn submit(self) -> bool {
        if !retry_newsletter(|| self.api.marketing_consent(&self.access_token)) {
            crate::diagnostics::record("Could not record newsletter consent after sign-up");
            return false;
        }
        if !retry_newsletter(|| self.api.marketing_subscribe(&self.access_token, &self.email)) {
            crate::diagnostics::record("Could not subscribe to the newsletter after sign-up");
            return false;
        }
        true
    }
}

fn retry_newsletter(mut request: impl FnMut() -> Result<(), ApiError>) -> bool {
    for backoff in [Some(Duration::from_millis(500)), Some(Duration::from_secs(1)), None] {
        let error = match request() {
            Ok(()) => return true,
            Err(error) => error,
        };
        let Some(backoff) = backoff else { return false };
        if !matches!(error.status, None | Some(429 | 500..=599)) {
            return false;
        }
        let delay = error.retry_after.unwrap_or(backoff);
        if delay > Duration::from_secs(10) {
            return false;
        }
        std::thread::sleep(delay);
    }
    false
}

fn open(api: Api, auth: crate::api::AuthResponse, email: &str, consent: bool) -> Next {
    let me = match api.me(&auth.access_token) {
        Ok(me) => me,
        Err(error) => return Next::Failed(error),
    };
    let newsletter = consent.then(|| NewsletterOptIn {
        api: api.clone(),
        access_token: auth.access_token.clone(),
        email: email.to_owned(),
        user_id: me.id,
    });
    let session = session::from_auth(api, auth, &me, email);
    Next::Home(load_data(session, me), newsletter)
}

fn run_login(email: &str, password: &str) -> Next {
    let Ok(api) = Api::new() else {
        return Next::Failed(ApiError::local(crate::i18n::tr("auth.networkError")));
    };
    match api.login(email, password) {
        Ok(LoginOutcome::Authenticated(auth)) => open(api, auth, email, false),
        Ok(LoginOutcome::Otp {
            verification_id,
            otp_expires_in,
            ..
        }) => Next::Otp {
            id: verification_id,
            ttl: otp_expires_in,
            email: email.to_owned(),
        },
        Ok(LoginOutcome::TwoFactor { user_id, method, login_ticket }) => Next::TwoFa { user: user_id, method, login_ticket },
        Err(error) => Next::Failed(error),
    }
}

fn digits(raw: &str, n: usize) -> String {
    raw.chars().filter(|c| c.is_ascii_digit()).take(n).collect()
}

fn valid_referral(code: &str) -> bool {
    code.len() == 16 && code.chars().all(|c| matches!(c, '0'..='9' | 'A'..='F'))
}

fn ttl(secs: i64) -> Duration {
    Duration::from_secs(secs.max(1) as u64)
}

fn mmss(secs: i64) -> String {
    format!("{}:{:02}", secs / 60, secs % 60)
}

impl AuthUi {
    pub fn new(cx: &mut Context<HomeView>) -> Self {
        let make = |placeholder: &str, masked: bool, cx: &mut Context<HomeView>| {
            let placeholder = placeholder.to_owned();
            cx.new(|cx| TextInput::new(placeholder, masked, cx).with_placeholder_alpha(0.6))
        };
        let l_email = make(crate::i18n::tr("auth.emailPlaceholder"), false, cx);
        let l_password = make("", true, cx);
        let relogin = make(crate::i18n::tr("auth.password"), true, cx);
        let r_referral = cx.new(|cx| {
            TextInput::new("", false, cx)
                .with_max_len(16)
                .with_placeholder_alpha(0.6)
        });
        let r_email = make(crate::i18n::tr("auth.emailPlaceholder"), false, cx);
        let r_display = make(crate::i18n::tr("auth.displayNamePlaceholder"), false, cx);
        let r_username = cx.new(|cx| {
            TextInput::new(crate::i18n::tr("auth.usernamePlaceholder"), false, cx)
                .with_lowercase()
                .with_placeholder_alpha(0.6)
        });
        let r_password = make("", true, cx);
        let f_email = make(crate::i18n::tr("auth.emailPlaceholder"), false, cx);
        let o_code = cx.new(|cx| TextInput::new("", false, cx).with_digits_only().with_max_len(6));
        let t_code = cx.new(|cx| TextInput::new("", false, cx).with_digits_only().with_max_len(6));
        let gl_password = make(crate::i18n::tr("auth.google.linkPasswordPlaceholder"), true, cx);

        let inputs = [
            (&l_email, Field::LEmail),
            (&l_password, Field::LPassword),
            (&relogin, Field::Relogin),
            (&r_referral, Field::RReferral),
            (&r_email, Field::REmail),
            (&r_display, Field::RDisplay),
            (&r_username, Field::RUsername),
            (&r_password, Field::RPassword),
            (&f_email, Field::FEmail),
            (&o_code, Field::OCode),
            (&t_code, Field::TCode),
            (&gl_password, Field::GlPassword),
        ];
        for (input, field) in inputs {
            cx.subscribe(input, move |this, _, _: &Submit, cx| this.auth_enter(field, cx))
                .detach();
            cx.subscribe(input, move |this, _, _: &Edited, cx| this.auth_edited(field, cx))
                .detach();
        }

        Self {
            step: Step::Accounts,
            session_expired: false,
            accounts: Vec::new(),
            add_account_from: None,
            expired: HashSet::new(),
            busy_account: None,
            relogin_account: None,
            busy: false,
            google_attempt: None,
            qr: Default::default(),
            l_email,
            l_password,
            relogin,
            r_referral,
            r_email,
            r_display,
            r_username,
            r_password,
            f_email,
            o_code,
            t_code,
            gl_password,
            l_email_error: String::new(),
            r_email_error: String::new(),
            r_username_error: String::new(),
            r_referral_error: String::new(),
            f_submitted: false,
            hosted: None,
            newsletter: false,
            reg_date: None,
            reg_email: String::new(),
            login_email: String::new(),
            login_password: String::new(),
            google_id_token: None,
            otp: None,
            tfa: None,
            gbirth: None,
            glink: None,
            legal: None,
            calendar: None,
            toast_host: None,
            window_active: true,
            focus: Focus::default(),
            focus_next: None,
            ticking: false,
            backdrop: cx.new(|_| view::Backdrop {
                size: (0.0, 0.0),
                doodles: crate::content::doodles(),
            }),
        }
    }

    /// Returns to the login screen (saved accounts when there are any).
    pub fn show_accounts(&mut self, cx: &mut Context<HomeView>) {
        self.accounts = store::load(&crate::api::base_url());
        self.return_to_accounts(cx);
    }

    fn return_to_accounts(&mut self, cx: &mut Context<HomeView>) {
        self.step = if self.accounts.is_empty() {
            Step::Form
        } else {
            Step::Accounts
        };
        self.busy = false;
        self.focus_next = (self.step == Step::Form).then_some(Field::LEmail);
        self.cancel_google();
        self.busy_account = None;
        self.relogin_account = None;
        self.otp = None;
        self.tfa = None;
        self.gbirth = None;
        self.glink = None;
        self.calendar = None;
        self.legal = None;
        self.f_submitted = false;
        self.login_password.clear();
        self.login_email.clear();
        self.google_id_token = None;
        for input in [
            &self.l_password,
            &self.relogin,
            &self.r_password,
            &self.o_code,
            &self.t_code,
            &self.gl_password,
        ] {
            input.update(cx, |i, cx| i.clear(cx));
        }
    }

    fn open_login_form(&mut self) {
        self.step = Step::Form;
        self.focus_next = Some(Field::LEmail);
    }

    fn cancel_google(&mut self) {
        if let Some(attempt) = self.google_attempt.take() {
            attempt.store(true, Ordering::Relaxed);
        }
    }

    fn is_expired(&self, account: &store::Account) -> bool {
        self.expired.contains(&account.user_id)
            || matches!(
                store::get_refresh(&crate::api::base_url(), account.user_id),
                Err(keyring::Error::NoEntry)
            )
    }

    // ----- derived form state ---------------------------------------------------------------

    fn login_errors(&self, cx: &gpui::App) -> Vec<String> {
        let mut errors = Vec::new();
        if self.l_email.read(cx).text().trim().is_empty() {
            errors.push(crate::i18n::tr("auth.emailRequired").to_owned());
        }
        if self.l_password.read(cx).text().trim().is_empty() {
            errors.push(crate::i18n::tr("auth.passwordRequired").to_owned());
        }
        if !self.l_email_error.is_empty() {
            errors.push(crate::i18n::tr("auth.emailInvalid").to_owned());
        }
        errors
    }

    fn register_errors(&self, cx: &gpui::App) -> (Vec<String>, bool) {
        let email = self.r_email.read(cx).text().to_owned();
        let username = self.r_username.read(cx).text().to_owned();
        let password = self.r_password.read(cx).text().to_owned();
        let mut missing = Vec::new();
        if email.trim().is_empty() {
            missing.push(crate::i18n::tr("auth.emailRequired").to_owned());
        }
        if username.trim().is_empty() {
            missing.push(crate::i18n::tr("auth.usernameRequired").to_owned());
        }
        if password.trim().is_empty() {
            missing.push(crate::i18n::tr("auth.passwordRequired").to_owned());
        }
        if self.reg_date.is_none() {
            missing.push(crate::i18n::tr("auth.birthDateRequired").to_owned());
        }
        let password_error = crate::rules::validate_password(&password);
        let password_valid = password_error.is_none() && !password.is_empty();
        let mut errors = missing.clone();
        errors.extend(password_error);
        if !self.r_email_error.is_empty() {
            errors.push(crate::i18n::tr("auth.emailInvalid").to_owned());
        }
        if !self.r_username_error.is_empty() {
            errors.push(crate::i18n::tr("auth.usernameInvalid").to_owned());
        }
        let date_error = self.reg_date.and_then(dates::birth_error);
        if let Some(error) = date_error.as_ref() {
            errors.push(error.clone());
        }
        let mut seen = HashSet::new();
        errors.retain(|e| seen.insert(e.clone()));
        let disabled = !missing.is_empty()
            || !self.r_email_error.is_empty()
            || !self.r_username_error.is_empty()
            || date_error.is_some()
            || !password_valid;
        (errors, disabled)
    }

    fn forgot_errors(&self, cx: &gpui::App) -> Vec<String> {
        let mut errors = Vec::new();
        if self.f_email.read(cx).text().trim().is_empty() {
            errors.push(crate::i18n::tr("auth.emailRequired").to_owned());
        }
        errors
    }
}

impl HomeView {
    /// A fresh login screen owns one QR challenge, shared by both login views.
    pub(crate) fn show_login(&mut self, cx: &mut Context<Self>) {
        self.auth.show_accounts(cx);
        // Registration and password recovery return to the same add-account form.
        if self.auth.add_account_from.is_some() {
            self.auth.open_login_form();
        }
        self.begin_qr(cx);
    }

    pub(crate) fn open_add_account_login(&mut self, cx: &mut Context<Self>) {
        if self.bench.is_some() || self.user_menu_state.account_busy { return; }
        let Some(current) = self.data() else { return };
        let origin = Box::new((current.session.clone(), current.me.clone()));
        self.sign_out_screen(cx);
        self.auth.add_account_from = Some(origin);
        self.auth.session_expired = false;
        self.auth.l_email.update(cx, |input, cx| input.clear(cx));
        self.auth.l_email_error.clear();
        self.auth.open_login_form();
    }

    pub(crate) fn reauthenticate_menu_account(&mut self, user: i64, cx: &mut Context<Self>) {
        // An expired target must not strand the user outside the active account.
        self.open_add_account_login(cx);
        if let Some(account) = self.auth.accounts.iter().find(|a| a.user_id == user) {
            self.auth.expired.insert(user);
            if !account.email.is_empty() {
                self.auth.l_email.update(cx, |input, cx| input.set_text(&account.email, cx));
                self.auth.focus_next = Some(Field::LPassword);
            }
        }
    }

    fn login_form_back(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.auth.busy { return; }
        self.auth.return_to_accounts(cx);
        if let Some(origin) = self.auth.add_account_from.take() {
            let (session, me) = *origin;
            self.auth.l_email.update(cx, |input, cx| input.clear(cx));
            self.auth.l_email_error.clear();
            self.auth_next(Next::Home(load_data(session, me), None), cx);
        }
        window.focus(&self.focus_handle);
        cx.notify();
    }

    // ----- plumbing ---------------------------------------------------------------------------

    fn auth_bg<T: Send + 'static>(
        &mut self,
        work: impl FnOnce() -> T + Send + 'static,
        done: impl FnOnce(&mut HomeView, T, &mut Context<HomeView>) + 'static,
        cx: &mut Context<Self>,
    ) {
        // The offline benchmark can render the login card, but may not
        // perform account lookups or start an authentication request.
        if self.bench.is_some() { return; }
        let task = cx.background_spawn(async move { work() });
        cx.spawn(async move |this, cx| {
            let value = task.await;
            let _ = this.update(cx, |this, cx| done(this, value, cx));
        })
        .detach();
    }

    pub(crate) fn toast_host(&mut self, cx: &mut Context<Self>) -> gpui::Entity<jubbio_ui::ToastHost> {
        self.auth.toast_host.get_or_insert_with(|| cx.new(|_| jubbio_ui::ToastHost::new())).clone()
    }

    /// Messages use the same desktop notification window in foreground and background.
    pub(crate) fn message_banner(
        &mut self,
        message: &crate::app_api::Message,
        display_name: String,
        username: String,
        server_name: Option<String>,
        avatar_url: Option<String>,
        target: (Option<String>, String),
        cx: &mut Context<Self>,
    ) {
        if !self.room_preview_allowed(target.0.as_deref(), &target.1) { return; }
        let name = if display_name.is_empty() { &username } else { &display_name };
        let mut content: String = message.content.replace(['\n', '\r'], " ").chars().take(140).collect();
        if content.trim().is_empty() || content.starts_with("https://tenor.com") {
            content = crate::chat::messages::notification_labels(message);
        }
        if let Some(data) = self.data() {
            let history_title = server_name.as_ref().map_or_else(|| name.clone(), |server| format!("{server} · {name}"));
            crate::os::notifications::message_history(data.me.id, &message.id, &target, &history_title, &content);
            if crate::os::notifications::sound_enabled(&data.me.settings, self.status) {
                crate::voice::sfx::notification(50.0);
            }
        }
        let home = cx.weak_entity();
        let generation = self.realtime.generation;
        let message = message.clone();
        let preview_target = target.clone();
        let preview = move |cx: &mut gpui::App| {
            home.update(cx, |home, cx| {
                if home.realtime.generation != generation
                    || !home.room_preview_allowed(preview_target.0.as_deref(), &preview_target.1) {
                    return gpui::div().into_any_element();
                }
                home.notification_preview_body(&message, cx)
            }).unwrap_or_else(|_| gpui::div().into_any_element())
        };
        let avatar = avatar_url.as_deref().and_then(|url| self.images.get(url, 36, cx));
        let name = if display_name.is_empty() { username } else { display_name };
        let channel_name = target.0.as_deref()
            .and_then(|guild| self.known_channels(guild))
            .and_then(|groups| groups.into_iter().flat_map(|group| group.channels)
                .find(|channel| channel.id == target.1))
            .map(|channel| channel.name);
        let context = match (channel_name, server_name) {
            (Some(channel), Some(server)) => format!("#{channel} · {server}"),
            (Some(channel), None) => format!("#{channel}"),
            (None, Some(server)) => server,
            (None, None) => crate::i18n::tr(if target.0.is_some() {
                "inbox.community"
            } else {
                "inbox.directMessage"
            }).to_owned(),
        };
        self.desktop_notification(
            jubbio_ui::DesktopNotification::new(name, content, context).avatar_opt(avatar).preview(preview),
            Some(target),
            cx,
        );
    }

    pub(crate) fn desktop_notification(
        &self,
        card: jubbio_ui::DesktopNotification,
        target: Option<crate::os::notifications::Target>,
        cx: &mut Context<Self>,
    ) {
        let generation = self.realtime.generation;
        let home = cx.entity().downgrade();
        cx.defer(move |cx| {
            let Some(home) = home.upgrade() else { return };
            if home.read(cx).realtime.generation != generation { return; }
            let on_open = target.map(|target| {
                std::rc::Rc::new(move |_: &mut gpui::App| {
                    crate::os::notifications::request_open(target.clone());
                    crate::os::tray::restore_main_window();
                }) as std::rc::Rc<dyn Fn(&mut gpui::App)>
            });
            jubbio_ui::DesktopNotificationPopup::show(card, crate::i18n::tr("common.close"), on_open, cx);
        });
    }

    pub(crate) fn toast(&mut self, kind: ToastKind, title: &str, description: &str, cx: &mut Context<Self>) {
        // React views leave API errors to the shared handler (`api_feedback`): never show one twice
        let mut description = description;
        if matches!(kind, ToastKind::Error | ToastKind::Warning) {
            if crate::api_feedback::already_shown(title) { return; }
            if crate::api_feedback::already_shown(description) { description = ""; }
        }
        self.toast_for(kind, title, description, Duration::from_secs(4), cx);
    }

    pub(crate) fn toast_for(&mut self, kind: ToastKind, title: &str, description: &str, duration: Duration, cx: &mut Context<Self>) {
        let host = self.toast_host(cx);
        let (title, description) = (title.to_owned(), description.to_owned());
        host.update(cx, |host, cx| {
            host.push(kind, title, Some(description.into()), Some(duration), cx);
        });
    }

    /// The window lost or regained focus: toast timers stand still while nobody can see them.
    pub(crate) fn set_toasts_active(&mut self, active: bool, cx: &mut Context<Self>) {
        self.auth.window_active = active;
        if let Some(host) = self.auth.toast_host.clone() {
            host.update(cx, |host, cx| host.set_active(active, cx));
        }
    }

    /// Repaints once a second while a countdown (OTP expiry, resend wait) is on screen.
    fn auth_ticker(&mut self, cx: &mut Context<Self>) {
        if self.auth.ticking {
            return;
        }
        self.auth.ticking = true;
        cx.spawn(async move |this, cx| loop {
            cx.background_executor().timer(Duration::from_secs(1)).await;
            let alive = this
                .update(cx, |this, cx| {
                    if this.auth.otp.is_some() || this.auth.tfa.is_some() {
                        cx.notify();
                        true
                    } else {
                        this.auth.ticking = false;
                        false
                    }
                })
                .unwrap_or(false);
            if !alive {
                break;
            }
        })
        .detach();
    }

    /// Focus transitions drive the blur validation of Slint's `focus-changed` callbacks.
    pub(super) fn auth_sync(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(field) = self.auth.focus_next.take() {
            if let Some(input) = self.auth_input(field) {
                input.read(cx).focus(window);
            }
        }
        let now = Focus {
            l_email: self.auth.l_email.read(cx).is_focused(window),
            r_email: self.auth.r_email.read(cx).is_focused(window),
            r_display: self.auth.r_display.read(cx).is_focused(window),
            r_username: self.auth.r_username.read(cx).is_focused(window),
            r_password: self.auth.r_password.read(cx).is_focused(window),
        };
        let before = self.auth.focus;
        if before.l_email && !now.l_email {
            let email = self.auth.l_email.read(cx).text().to_owned();
            self.auth.l_email_error = if !email.is_empty() && !crate::rules::is_valid_email(&email) {
                crate::i18n::tr("auth.invalidEmail").to_owned()
            } else {
                String::new()
            };
        }
        if before.r_email && !now.r_email {
            let email = self.auth.r_email.read(cx).text().to_owned();
            self.auth.r_email_error = if !email.is_empty() && !crate::rules::is_valid_email(&email) {
                crate::i18n::tr("auth.invalidEmail").to_owned()
            } else {
                String::new()
            };
        }
        if before.r_username && !now.r_username {
            let username = self.auth.r_username.read(cx).text().trim().to_owned();
            self.auth.r_username_error = if username.is_empty() {
                String::new()
            } else {
                crate::rules::validate_username(&username).unwrap_or_default()
            };
        }
        self.auth.focus = now;
    }

    fn auth_input(&self, field: Field) -> Option<Entity<TextInput>> {
        let a = &self.auth;
        Some(match field {
            Field::LEmail => a.l_email.clone(),
            Field::LPassword => a.l_password.clone(),
            Field::Relogin => a.relogin.clone(),
            Field::RReferral => a.r_referral.clone(),
            Field::REmail => a.r_email.clone(),
            Field::RDisplay => a.r_display.clone(),
            Field::RUsername => a.r_username.clone(),
            Field::RPassword => a.r_password.clone(),
            Field::FEmail => a.f_email.clone(),
            Field::OCode => a.o_code.clone(),
            Field::TCode => a.t_code.clone(),
            Field::GlPassword => a.gl_password.clone(),
        })
    }

    fn auth_edited(&mut self, field: Field, cx: &mut Context<Self>) {
        match field {
            Field::LEmail => self.auth.l_email_error.clear(),
            Field::REmail => self.auth.r_email_error.clear(),
            Field::RUsername => self.auth.r_username_error.clear(),
            Field::RReferral => {
                let code: String = self
                    .auth
                    .r_referral
                    .read(cx)
                    .text()
                    .trim()
                    .to_uppercase()
                    .chars()
                    .take(16)
                    .collect();
                if self.auth.r_referral.read(cx).text() != code {
                    self.auth.r_referral.update(cx, |i, cx| i.set_text(&code, cx));
                }
                self.auth.r_referral_error.clear();
                if valid_referral(&code) {
                    self.auth.hosted = Some(code);
                }
            }
            _ => {}
        }
        cx.notify();
    }

    fn auth_enter(&mut self, field: Field, cx: &mut Context<Self>) {
        match field {
            Field::LPassword => self.login_submit(cx),
            Field::FEmail => self.forgot_submit(cx),
            Field::Relogin => {
                // the account whose field is open: the clicked one, else the first expired one (as drawn)
                let id = self.auth.relogin_account.or_else(|| {
                    self.auth.accounts.iter().find(|a| self.auth.is_expired(a)).map(|a| a.user_id)
                });
                if let Some(id) = id {
                    self.relogin_submit(id, cx);
                }
            }
            Field::OCode => self.otp_verify(cx),
            Field::TCode => self.tfa_verify(cx),
            Field::GlPassword => self.glink_submit(cx),
            _ => {}
        }
    }

    // ----- results ----------------------------------------------------------------------------

    /// A failed sign-in request is never silent. The shared API handler shows what the server said;
    /// this shows everything it does not see (no network, a timeout) with the error's own message,
    /// and `toast` drops the ones already on screen.
    fn auth_failed(&mut self, message: &str, cx: &mut Context<Self>) {
        let message = if message.trim().is_empty() { crate::i18n::tr("common.error") } else { message };
        self.toast(ToastKind::Error, message, "", cx);
    }

    fn auth_next(&mut self, next: Next, cx: &mut Context<Self>) {
        match next {
            Next::Home(result, newsletter) => {
                self.auth.qr.clear(cx);
                self.auth.add_account_from = None;
                self.auth.login_password.clear();
                self.auth.google_id_token = None;
                self.auth.otp = None;
                self.auth.tfa = None;
                self.auth.gbirth = None;
                self.auth.glink = None;
                self.auth.cancel_google();
                self.auth.busy = false;
                if let Ok(data) = &result {
                    self.auth.expired.remove(&data.me.id);
                }
                self.begin(gpui::Task::ready(result), cx);
                if let Some(newsletter) = newsletter {
                    let user_id = newsletter.user_id;
                    let result = cx.background_executor().spawn(async move { newsletter.submit() });
                    cx.spawn(async move |this, cx| {
                        if !result.await {
                            let _ = this.update(cx, |this, cx| {
                                if matches!(&this.load, crate::home::Load::Ready(data) if data.me.id == user_id) {
                                    this.toast(ToastKind::Warning, crate::i18n::tr("footer.newsletter.subscribeError"), "", cx);
                                }
                            });
                        }
                    }).detach();
                }
            }
            Next::Otp { id, ttl: secs, email } => {
                self.auth.busy = false;
                let purpose = if self.auth.step == Step::Register {
                    OtpPurpose::Register
                } else {
                    OtpPurpose::Login
                };
                self.auth.otp = Some(Otp {
                    id,
                    email,
                    title: if purpose == OtpPurpose::Register {
                        crate::i18n::tr("auth.otp.verifyAccount")
                    } else {
                        crate::i18n::tr("auth.emailVerification")
                    },
                    purpose,
                    expires_at: Instant::now() + ttl(secs),
                    resend_at: Instant::now() + RESEND_WAIT,
                    busy: false,
                    resending: false,
                });
                self.auth.o_code.update(cx, |i, cx| i.clear(cx));
                self.auth.focus_next = Some(Field::OCode);
                self.auth_ticker(cx);
                cx.notify();
            }
            Next::TwoFa { user, method, login_ticket } => {
                self.auth.busy = false;
                self.auth.tfa = Some(TwoFa {
                    login_ticket,
                    user,
                    method,
                    backup: false,
                    resend_at: None,
                    busy: false,
                });
                self.auth.t_code.update(cx, |i, cx| {
                    i.clear(cx);
                    i.set_max_len(Some(6));
                });
                self.auth.focus_next = Some(Field::TCode);
                self.auth_ticker(cx);
                cx.notify();
            }
            Next::Failed(error) => {
                self.auth_failed(&error.message, cx);
                self.auth.busy = false;
                if let Some(o) = &mut self.auth.otp {
                    o.busy = false;
                    o.resending = false;
                }
                if let Some(t) = &mut self.auth.tfa {
                    t.busy = false;
                }
                cx.notify();
            }
        }
    }

    // ----- login ------------------------------------------------------------------------------

    pub(super) fn login_submit(&mut self, cx: &mut Context<Self>) {
        if self.auth.busy || !self.auth.login_errors(cx).is_empty() {
            return;
        }
        let email = self.auth.l_email.read(cx).text().to_owned();
        let password = self.auth.l_password.read(cx).text().to_owned();
        self.auth.cancel_google();
        self.auth.busy = true;
        self.auth.login_email = email.clone();
        self.auth.login_password = password.clone();
        cx.notify();
        self.auth_bg(
            move || run_login(&email, &password),
            |this, next, cx| this.auth_next(next, cx),
            cx,
        );
    }

    /// Opens the re-login password field for ONE expired account (clicking an expired row). Only
    /// this account then shows the shared `relogin` input, so no other row receives the keystrokes
    /// or the submit. Switching to another expired account clears the field first.
    pub(super) fn begin_relogin(&mut self, user: i64, window: &mut Window, cx: &mut Context<Self>) {
        if self.auth.busy {
            return;
        }
        if self.auth.relogin_account != Some(user) {
            self.auth.relogin.update(cx, |i, cx| i.clear(cx));
        }
        self.auth.relogin_account = Some(user);
        self.auth.relogin.read(cx).focus(window);
        cx.notify();
    }

    pub(super) fn relogin_submit(&mut self, id: i64, cx: &mut Context<Self>) {
        let password = self.auth.relogin.read(cx).text().to_owned();
        if self.auth.busy || password.is_empty() {
            return;
        }
        let Some(account) = self.auth.accounts.iter().find(|a| a.user_id == id).cloned() else {
            return;
        };
        self.auth.busy = true;
        self.auth.login_email = account.email.clone();
        self.auth.login_password = password.clone();
        cx.notify();
        self.auth_bg(
            move || run_login(&account.email, &password),
            move |this, next, cx| {
                if matches!(next, Next::Home(..)) {
                    this.auth.expired.remove(&id);
                }
                this.auth_next(next, cx)
            },
            cx,
        );
    }

    pub(super) fn pick_account(&mut self, user: i64, cx: &mut Context<Self>) {
        if self.auth.busy {
            return;
        }
        self.auth.busy = true;
        self.auth.busy_account = Some(user);
        cx.notify();
        self.auth_bg(
            move || session::restore(Some(user)).and_then(|(session, me)| load_data(session, me)),
            move |this, result, cx| {
                this.auth.busy_account = None;
                match result {
                    Ok(data) => {
                        store::activate_account(&data.session.base(), data.me.id);
                        this.auth_next(Next::Home(Ok(data), None), cx);
                    }
                    Err(error) => {
                        this.auth.busy = false;
                        match error {
                            RestoreError::NoSession => {
                                let base = crate::api::base_url();
                                // restore() already removed the token if the server rejected that very token
                                store::clear_active(&base, user);
                                this.auth.expired.insert(user);
                            }
                            RestoreError::Unavailable(_) => {},
                        }
                        this.auth.show_accounts(cx);
                        cx.notify();
                    }
                }
            },
            cx,
        );
    }

    pub(super) fn remove_account(&mut self, user: i64, cx: &mut Context<Self>) {
        if self.auth.busy {
            return;
        }
        let rest = store::remove(&crate::api::base_url(), user);
        self.auth.expired.remove(&user);
        self.auth.accounts = rest;
        if self.auth.accounts.is_empty() {
            self.auth.open_login_form();
        }
        cx.notify();
    }

    // ----- Google -----------------------------------------------------------------------------

    pub(super) fn google_start_or_cancel(&mut self, cx: &mut Context<Self>) {
        if self.bench.is_some() { return; }
        if self.auth.google_attempt.is_some() {
            self.auth.cancel_google();
            cx.notify();
            return;
        }
        if self.auth.busy {
            return;
        }
        let attempt = Arc::new(AtomicBool::new(false));
        self.auth.google_attempt = Some(attempt.clone());
        let cancel = attempt.clone();
        let referral = {
            let code = self.auth.r_referral.read(cx).text().to_uppercase();
            valid_referral(&code).then_some(code)
        };
        cx.notify();
        self.auth_bg(
            move || -> Result<String, String> {
                let api = Api::new().map_err(|e| e.to_string())?;
                let flow = crate::google::start_cancellable(cancel.clone())?;
                let code = flow
                    .result
                    .recv_timeout(Duration::from_secs(3 * 60))
                    .map_err(|_| "timeout".to_string())??;
                if cancel.load(Ordering::Relaxed) {
                    return Err("cancelled".into());
                }
                api.google_exchange(&code, &flow.redirect_uri, &flow.verifier)
                    .map_err(|e| e.message)
            },
            move |this, result, cx| {
                if attempt.load(Ordering::Relaxed) {
                    return;
                }
                match result {
                    Ok(id_token) => this.google_continue(id_token, None, referral, cx),
                    Err(message) => {
                        this.auth_failed(&message, cx);
                        this.auth.cancel_google();
                        cx.notify();
                    }
                }
            },
            cx,
        );
    }

    fn google_continue(
        &mut self,
        id_token: String,
        birth: Option<String>,
        referral: Option<String>,
        cx: &mut Context<Self>,
    ) {
        enum G {
            Authenticated(Api, crate::api::AuthResponse),
            Next(Next),
            Birth(String),
            Link(i64, String),
        }
        let attempt = self.auth.google_attempt.clone();
        let login_token = id_token.clone();
        self.auth_bg(
            move || -> G {
                let Ok(api) = Api::new() else {
                    return G::Next(Next::Failed(ApiError::local(crate::i18n::tr("auth.networkError"))));
                };
                match api.google_auth(&id_token, birth.as_deref(), referral.as_deref()) {
                    Ok(GoogleOutcome::Authenticated(auth)) => G::Authenticated(api, auth),
                    Ok(GoogleOutcome::BirthDateRequired { message }) => G::Birth(message),
                    Ok(GoogleOutcome::LinkRequired { user_id, message }) => G::Link(user_id, message),
                    Err(error) => G::Next(Next::Failed(error)),
                }
            },
            move |this, outcome, cx| {
                if attempt.is_some_and(|cancelled| cancelled.load(Ordering::Relaxed)) {
                    return;
                }
                this.auth.cancel_google();
                match outcome {
                    G::Authenticated(api, auth) => {
                        this.auth.busy = true;
                        this.auth_bg(
                            move || open(api, auth, "", false),
                            |this, next, cx| this.auth_next(next, cx),
                            cx,
                        );
                    }
                    G::Birth(message) => {
                        this.auth.google_id_token = Some(login_token);
                        this.auth.gbirth = Some(GBirth {
                            message,
                            date: None,
                            busy: false,
                        });
                    }
                    G::Link(user, message) => {
                        this.auth.google_id_token = Some(login_token);
                        this.auth.gbirth = None;
                        this.auth.glink = Some(GLink {
                            user,
                            message,
                            error: String::new(),
                            busy: false,
                        });
                        this.auth.gl_password.update(cx, |i, cx| i.clear(cx));
                        this.auth.focus_next = Some(Field::GlPassword);
                    }
                    G::Next(next) => {
                        if let Some(g) = this.auth.gbirth.as_mut() {
                            g.busy = false;
                        }
                        if matches!(&next, Next::Failed(e) if e.status == Some(429)) {
                            cx.notify();
                            return;
                        }
                        this.auth_next(next, cx);
                    }
                }
                cx.notify();
            },
            cx,
        );
    }
}

// ----- register / forgot / otp / 2FA / calendar flows ---------------------------------------------

impl HomeView {
    pub(super) fn register_submit(&mut self, cx: &mut Context<Self>) {
        let (_, disabled) = self.auth.register_errors(cx);
        if disabled || self.auth.busy {
            return;
        }
        let Some(date) = self.auth.reg_date else { return };
        let email = self.auth.r_email.read(cx).text().trim().to_owned();
        let username = self.auth.r_username.read(cx).text().trim().to_owned();
        let password = self.auth.r_password.read(cx).text().to_owned();
        let display = self.auth.r_display.read(cx).text().trim().to_owned();
        let referral = self.auth.r_referral.read(cx).text().to_uppercase();
        let referral = valid_referral(&referral).then_some(referral);
        let newsletter = self.auth.newsletter;
        self.auth.reg_email = email.clone();
        self.auth.cancel_google();
        self.auth.busy = true;
        cx.notify();
        self.auth_bg(
            move || -> Next {
                let Ok(api) = Api::new() else {
                    return Next::Failed(ApiError::local(crate::i18n::tr("auth.networkError")));
                };
                let mut body = serde_json::json!({
                    "email": email,
                    "password": password,
                    "username": username,
                    "birth_date": dates::iso(date),
                });
                if !display.is_empty() {
                    body["display_name"] = serde_json::json!(display);
                }
                if let Some(code) = referral {
                    body["referral_code"] = serde_json::json!(code);
                }
                match api.register(&body) {
                    Ok(RegisterOutcome::Authenticated(auth)) => open(api, auth, &email, newsletter),
                    Ok(RegisterOutcome::Otp {
                        verification_id,
                        otp_expires_in,
                        ..
                    }) => Next::Otp {
                        id: verification_id,
                        ttl: otp_expires_in,
                        email,
                    },
                    Err(error) => Next::Failed(error),
                }
            },
            |this, next, cx| this.auth_next(next, cx),
            cx,
        );
    }

    pub(super) fn forgot_submit(&mut self, cx: &mut Context<Self>) {
        if self.auth.busy || self.auth.f_submitted || !self.auth.forgot_errors(cx).is_empty() {
            return;
        }
        let email = self.auth.f_email.read(cx).text().trim().to_owned();
        if !crate::rules::is_valid_email(&email) {
            self.toast(
                ToastKind::Error,
                crate::i18n::tr("auth.resetEmailError"),
                crate::i18n::tr("auth.invalidEmail"),
                cx,
            );
            return;
        }
        self.auth.busy = true;
        cx.notify();
        self.auth_bg(
            move || {
                Api::new()
                    .map_err(|e| ApiError::local(e.to_string()))
                    .and_then(|api| api.forgot_password(&email))
            },
            |this, result, cx| {
                this.auth.busy = false;
                match result {
                    Ok(_) => {
                        this.auth.f_submitted = true;

                    }
                    Err(error) => this.auth_failed(&error.message, cx),
                }
                cx.notify();
            },
            cx,
        );
    }

    pub(super) fn otp_verify(&mut self, cx: &mut Context<Self>) {
        let code = digits(self.auth.o_code.read(cx).text(), 6);
        let Some(otp) = self.auth.otp.as_mut() else { return };
        if code.len() != 6 || otp.busy || Instant::now() >= otp.expires_at {
            return;
        }
        otp.busy = true;
        let id = otp.id.clone();
        let register = otp.purpose == OtpPurpose::Register;
        let email = if register {
            self.auth.reg_email.clone()
        } else {
            self.auth.login_email.clone()
        };
        let consent = register && self.auth.newsletter;
        cx.notify();
        self.auth_bg(
            move || -> Next {
                let Ok(api) = Api::new() else {
                    return Next::Failed(ApiError::local(crate::i18n::tr("auth.networkError")));
                };
                match api.verify_otp(&id, &code) {
                    Ok(auth) => open(api, auth, &email, consent),
                    Err(error) => Next::Failed(error),
                }
            },
            |this, next, cx| this.auth_next(next, cx),
            cx,
        );
    }

    pub(super) fn otp_resend(&mut self, cx: &mut Context<Self>) {
        let Some(otp) = self.auth.otp.as_mut() else { return };
        if Instant::now() < otp.resend_at || otp.resending {
            return;
        }
        otp.resending = true;
        let id = otp.id.clone();
        cx.notify();
        self.auth_bg(
            move || {
                Api::new()
                    .map_err(|e| ApiError::local(e.to_string()))
                    .and_then(|api| api.resend_otp(&id))
            },
            |this, result, cx| {
                if let Some(otp) = this.auth.otp.as_mut() {
                    otp.resending = false;
                }
                match result {
                    Ok((_, secs)) => {
                        if let Some(otp) = this.auth.otp.as_mut() {
                            otp.expires_at = Instant::now() + ttl(secs);
                            otp.resend_at = Instant::now() + RESEND_WAIT;
                        }
                        this.auth.o_code.update(cx, |i, cx| i.clear(cx));
                    }
                    Err(error) => this.auth_failed(&error.message, cx),
                }
                cx.notify();
            },
            cx,
        );
    }

    pub(super) fn tfa_toggle_backup(&mut self, cx: &mut Context<Self>) {
        let Some(tfa) = self.auth.tfa.as_mut() else { return };
        tfa.backup = !tfa.backup;
        let max = if tfa.backup { 8 } else { 6 };
        self.auth.t_code.update(cx, |i, cx| {
            i.clear(cx);
            i.set_max_len(Some(max));
        });
        self.auth.focus_next = Some(Field::TCode);
        cx.notify();
    }

    pub(super) fn tfa_verify(&mut self, cx: &mut Context<Self>) {
        let Some(tfa) = self.auth.tfa.as_mut() else { return };
        let need = if tfa.backup { 8 } else { 6 };
        let code = digits(self.auth.t_code.read(cx).text(), need);
        if code.len() != need || tfa.busy {
            return;
        }
        tfa.busy = true;
        let user = tfa.user;
        let login_ticket = tfa.login_ticket.clone();
        let email = self.auth.login_email.clone();
        cx.notify();
        self.auth_bg(
            move || -> Next {
                let Ok(api) = Api::new() else {
                    return Next::Failed(ApiError::local(crate::i18n::tr("auth.networkError")));
                };
                match api.verify_2fa(user, &code, &login_ticket) {
                    Ok(auth) => open(api, auth, &email, false),
                    Err(error) => Next::Failed(error),
                }
            },
            |this, next, cx| this.auth_next(next, cx),
            cx,
        );
    }

    pub(super) fn tfa_resend(&mut self, cx: &mut Context<Self>) {
        let (email, password) = (self.auth.login_email.clone(), self.auth.login_password.clone());
        self.auth_bg(
            move || run_login(&email, &password),
            |this, next, cx| match next {
                Next::TwoFa { user, method, login_ticket } => {
                    if let Some(tfa) = this.auth.tfa.as_mut() {
                        tfa.user = user;
                        tfa.login_ticket = login_ticket;
                        tfa.method = method;
                        tfa.resend_at = Some(Instant::now() + TWOFA_RESEND_WAIT);
                    }
                    cx.notify();
                }
                other => this.auth_next(other, cx),
            },
            cx,
        );
    }

    pub(super) fn glink_submit(&mut self, cx: &mut Context<Self>) {
        let password = self.auth.gl_password.read(cx).text().to_owned();
        let Some(link) = self.auth.glink.as_mut() else { return };
        let Some(token) = self.auth.google_id_token.clone() else {
            return;
        };
        if password.trim().is_empty() || link.busy {
            return;
        }
        link.busy = true;
        link.error.clear();
        let user = link.user;
        cx.notify();
        self.auth_bg(
            move || -> Result<Next, ApiError> {
                let api = Api::new().map_err(|e| ApiError::local(e.to_string()))?;
                let auth = api.google_link_confirm(user, &token, &password)?;
                Ok(open(api, auth, "", false))
            },
            |this, result, cx| match result {
                Ok(next) => this.auth_next(next, cx),
                Err(error) => {
                    if let Some(link) = this.auth.glink.as_mut() {
                        link.busy = false;
                        if error.status == Some(401) || error.status == Some(400) {
                            link.error = crate::i18n::tr("auth.google.invalidPassword").to_owned();
                        }
                    }
                    cx.notify();
                }
            },
            cx,
        );
    }

    pub(super) fn gbirth_submit(&mut self, cx: &mut Context<Self>) {
        let Some(token) = self.auth.google_id_token.clone() else {
            return;
        };
        let Some(birth) = self.auth.gbirth.as_mut() else { return };
        let Some(date) = birth.date else { return };
        if birth.busy || dates::birth_error(date).is_some() {
            return;
        }
        birth.busy = true;
        let referral = {
            let code = self.auth.r_referral.read(cx).text().to_uppercase();
            valid_referral(&code).then_some(code)
        };
        self.google_continue(token, Some(dates::iso(date)), referral, cx);
    }

    pub(super) fn open_calendar(&mut self, target: i32, cx: &mut Context<Self>) {
        let selected = if target == 0 {
            self.auth.reg_date
        } else {
            self.auth.gbirth.as_ref().and_then(|g| g.date)
        };
        let view = selected.map(|d| (d.y, d.m)).unwrap_or_else(|| {
            let m = dates::max_birth_date();
            (m.y, m.m)
        });
        self.auth.calendar = Some(Calendar { target, view });
        cx.notify();
    }

    pub(super) fn shift_month(&mut self, months: i32, cx: &mut Context<Self>) {
        if let Some(cal) = self.auth.calendar.as_mut() {
            let min = dates::min_birth_date();
            let max = dates::max_birth_date();
            let total = cal.view.0 * 12 + (cal.view.1 as i32 - 1) + months;
            let next = (total.div_euclid(12), (total.rem_euclid(12) + 1) as u32);
            cal.view = next.max((min.y, min.m)).min((max.y, max.m));
        }
        cx.notify();
    }

    pub(super) fn pick_date(&mut self, year: i32, month: u32, day: u32, cx: &mut Context<Self>) {
        let Some(cal) = self.auth.calendar.take() else { return };
        let date = Ymd { y: year, m: month, d: day };
        if cal.target == 0 {
            self.auth.reg_date = Some(date);
        } else if let Some(g) = self.auth.gbirth.as_mut() {
            g.date = Some(date);
        }
        cx.notify();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn register_and_google_share_the_utc_fifteenth_birthday() {
        use chrono::Datelike;
        let now = chrono::Utc::now().date_naive();
        let oldest_allowed = now.checked_sub_months(chrono::Months::new(15 * 12)).unwrap();
        let ymd = |d: chrono::NaiveDate| dates::Ymd { y: d.year(), m: d.month(), d: d.day() };
        assert_eq!(dates::max_birth_date(), ymd(oldest_allowed));
        assert_eq!(dates::birth_error(ymd(oldest_allowed)), None);
        assert!(dates::birth_error(ymd(oldest_allowed.succ_opt().unwrap())).is_some());
    }

    #[gpui::test]
    fn registration_recomputes_age_even_if_the_date_did_not_come_from_the_picker(cx: &mut gpui::TestAppContext) {
        cx.update(|app| {
            jubbio_ui::init(app);
            crate::input::bind_keys(app);
            let home = app.new(|cx| HomeView::create(cx, false));
            home.update(app, |view, cx| {
                let limit = dates::max_birth_date();
                view.auth.reg_date = Some(dates::Ymd { y: limit.y + 1, m: 1, d: 1 });
                let (errors, disabled) = view.auth.register_errors(cx);
                assert!(disabled);
                assert!(errors.iter().any(|s| s == crate::i18n::tr("auth.ageRestriction")));
                view.auth.reg_date = Some(limit);
                let (errors, _) = view.auth.register_errors(cx);
                assert!(errors.iter().all(|s| s != crate::i18n::tr("auth.ageRestriction")));
            });
        });
    }

    #[gpui::test]
    fn add_account_back_resumes_live_session_without_a_saved_account(cx: &mut gpui::TestAppContext) {
        cx.update(|app| {
            jubbio_ui::init(app);
            crate::input::bind_keys(app);
        });
        let session: crate::C = Arc::new(crate::bench::OfflineSession);
        let (home, cx) = cx.add_window_view(|_, cx| {
            let mut home = HomeView::create(cx, false);
            home.load = crate::home::Load::SignedOut;
            let me = crate::api::Me { id: 42, username: "previous".into(), ..Default::default() };
            home.auth.add_account_from = Some(Box::new((session.clone(), me)));
            home.auth.open_login_form();
            home.auth.l_email.update(cx, |input, cx| input.set_text("other@example.test", cx));
            home.auth.l_password.update(cx, |input, cx| input.set_text("test-only", cx));
            home
        });
        cx.simulate_resize(gpui::size(gpui::px(1200.), gpui::px(800.)));
        cx.update(|window, app| window.draw(app).clear());
        cx.simulate_keystrokes("shift-tab");
        cx.simulate_event(gpui::KeyUpEvent { keystroke: gpui::Keystroke::parse("enter").unwrap() });
        cx.run_until_parked();
        home.read_with(cx, |home, app| {
            let data = home.data().expect("Back should resume the previous account");
            assert_eq!(data.me.id, 42);
            assert!(Arc::ptr_eq(&data.session, &session));
            assert!(home.auth.add_account_from.is_none());
            assert!(home.auth.l_email.read(app).text().is_empty());
            assert!(home.auth.l_password.read(app).text().is_empty());
        });
    }

    #[gpui::test]
    fn signed_out_login_tabs_between_email_and_password(cx: &mut gpui::TestAppContext) {
        cx.update(|app| {
            jubbio_ui::init(app);
            crate::input::bind_keys(app);
        });
        let (home, cx) = cx.add_window_view(|_, cx| {
            let mut home = HomeView::create(cx, false);
            home.load = crate::home::Load::SignedOut;
            home.auth.accounts.push(store::Account {
                user_id: 42,
                username: "saved-account".into(),
                email: String::new(),
                display_name: None,
                avatar_url: None,
                added_at: 0,
            });
            home.auth.expired.insert(42);
            home.auth.open_login_form();
            home
        });
        cx.simulate_resize(gpui::size(gpui::px(1200.0), gpui::px(800.0)));
        cx.update(|window, app| window.draw(app).clear());

        cx.simulate_keystrokes("tab");
        cx.update(|window, app| assert!(home.read(app).auth.l_password.read(app).is_focused(window)));

        cx.simulate_keystrokes("shift-tab");
        cx.update(|window, app| assert!(home.read(app).auth.l_email.read(app).is_focused(window)));

        cx.simulate_keystrokes("shift-tab");
        cx.simulate_event(gpui::KeyUpEvent { keystroke: gpui::Keystroke::parse("enter").unwrap() });
        cx.update(|_, app| assert!(home.read(app).auth.step == Step::Accounts));
    }
}


#[cfg(test)]
mod newsletter_tests {
    use super::*;

    #[test]
    fn retries_temporary_failures_but_not_an_invalid_request() {
        let mut attempts = 0;
        assert!(retry_newsletter(|| {
            attempts += 1;
            if attempts == 1 {
                let mut error = ApiError::local("temporary");
                error.status = Some(503);
                Err(error)
            } else {
                Ok(())
            }
        }));
        assert_eq!(attempts, 2);

        let mut attempts = 0;
        assert!(!retry_newsletter(|| {
            attempts += 1;
            let mut error = ApiError::local("permanent");
            error.status = Some(400);
            Err(error)
        }));
        assert_eq!(attempts, 1);
    }
}
