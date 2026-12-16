//! Account-scoped credentials. Tokens are coordinated in memory; refresh tokens
//! are persisted in the system credential store, never accounts.json.
use crate::api::{Api, ApiError, AuthResponse, Me};
use crate::session_refresh::{self, Access, Session, TokenBackend, TokenCoordinator};
use crate::store;
use std::{sync::Arc, time::Duration};

struct NativeTokens {
    api: Api,
    user: i64,
}
impl TokenBackend for NativeTokens {
    fn renew(&self, refresh: &str, current: &dyn Fn() -> bool) -> Result<AuthResponse, ApiError> {
        session_refresh::request(&self.api, refresh, current)
    }
    fn rotate(&self, previous: &str, next: &str) {
        store::replace_refresh_if_current(&self.api.base, self.user, previous, next);
    }
    fn forget(&self, refresh: &str) {
        store::clear_refresh_if_current(&self.api.base, self.user, refresh);
    }
    fn revoke(&self, access: &str, refresh: &str) {
        self.api.logout(access, refresh);
    }
}
pub struct AppSession {
    api: Api,
    tokens: TokenCoordinator,
    rest_pool: std::sync::OnceLock<reqwest::blocking::Client>,
}
impl AppSession {
    fn new(api: Api, auth: AuthResponse, user: i64) -> Self {
        let backend = Arc::new(NativeTokens { api: api.clone(), user });
        Self {
            api,
            tokens: TokenCoordinator::new(auth, user, backend),
            rest_pool: Default::default(),
        }
    }
}
impl Session for AppSession {
    fn rest_pool(&self) -> Option<&std::sync::OnceLock<reqwest::blocking::Client>> {
        Some(&self.rest_pool)
    }
    fn base(&self) -> String {
        self.api.base.clone()
    }
    fn access(&self) -> Result<Access, ApiError> {
        self.tokens.access()
    }
    fn refresh(&self, revision: u64) -> Result<Access, ApiError> {
        self.tokens.refresh(revision)
    }
    fn sign_out(&self) {
        self.tokens.sign_out();
    }
    fn renew_if_due(&self) -> Result<Option<Access>, ApiError> {
        self.tokens.renew_if_due()
    }
    fn next_refresh_in(&self) -> Duration {
        self.tokens.next_refresh_in()
    }
    fn watch_tokens(&self)->Option<std::sync::mpsc::Receiver<()>>{Some(self.tokens.watch())}
}
#[derive(Debug)]
pub enum RestoreError {
    NoSession,
    Unavailable(String),
}

pub fn restore(user: Option<i64>) -> Result<(Arc<dyn Session>, Me), RestoreError> {
    restore_with(user, |_, _| {}, |_| {})
}

pub(crate) fn restore_with(
    user: Option<i64>,
    local: impl FnOnce(&str, &store::Account),
    before_profile: impl FnOnce(&crate::app_api::AppApi),
) -> Result<(Arc<dyn Session>, Me), RestoreError> {
    let base = crate::api::base_url();
    let account = match user {
        Some(id) => store::load(&base).into_iter().find(|account| account.user_id == id),
        None => store::active_account(&base),
    }
    .ok_or(RestoreError::NoSession)?;
    let token = store::get_refresh(&base, account.user_id).map_err(|error| match error {
        keyring::Error::NoEntry => RestoreError::NoSession,
        other => RestoreError::Unavailable(other.to_string()),
    })?;
    local(&base, &account);
    let api = Api::new().map_err(|error| RestoreError::Unavailable(error.to_string()))?;
    if api.base != base {
        return Err(RestoreError::NoSession);
    }
    let mut auth = session_refresh::request(&api, &token, || true).map_err(|error| {
        if session_refresh::rejected_refresh(&error) {
            store::clear_refresh_if_current(&api.base, account.user_id, &token);
            RestoreError::NoSession
        } else {
            RestoreError::Unavailable(session_refresh::public_error(error).message)
        }
    })?;
    session_refresh::validate_auth(&auth, account.user_id).map_err(|error| {
        if session_refresh::rejected_refresh(&error) {
            RestoreError::NoSession
        } else {
            RestoreError::Unavailable(error.message)
        }
    })?;
    // Rotation is committed before profile loading; a profile/network failure must
    // not leave the now-invalid previous refresh token in secure storage.
    if let Some(next) = auth.refresh_token.as_deref().filter(|value| !value.is_empty()) {
        store::replace_refresh_if_current(&api.base, account.user_id, &token, next);
    } else {
        auth.refresh_token = Some(token);
    }
    let session: Arc<dyn Session> = Arc::new(AppSession::new(api, auth, account.user_id));
    let me = crate::app_api::AppApi::for_session(session.clone(), 0)
        .and_then(|api| {
            before_profile(&api);
            api.session_user()
        })
        .map_err(|error| {
            if session_refresh::rejected_refresh(&error) {
                RestoreError::NoSession
            } else {
                RestoreError::Unavailable(error.message)
            }
        })?;
    if me.id != account.user_id {
        return Err(RestoreError::NoSession);
    }
    Ok((session, me))
}
fn now_millis() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|time| time.as_millis() as i64)
        .unwrap_or(0)
}
pub fn from_auth(api: Api, mut auth: AuthResponse, me: &Me, login_email: &str) -> Arc<dyn Session> {
    let email = me
        .email
        .clone()
        .filter(|email| !email.is_empty())
        .unwrap_or_else(|| login_email.to_owned());
    let display = me.display_name.clone().filter(|name| !name.trim().is_empty());
    auth.refresh_token = auth.refresh_token.filter(|token| !token.is_empty());
    let remember = match &auth.refresh_token {
        Some(token) => store::set_refresh(&api.base, me.id, token),
        None => {
            store::delete_refresh(&api.base, me.id);
            false
        }
    };
    store::upsert(
        &api.base,
        store::Account {
            user_id: me.id,
            username: me.username.clone(),
            email,
            display_name: display,
            avatar_url: me.avatar_url.clone(),
            added_at: now_millis(),
        },
        remember,
    );
    Arc::new(AppSession::new(api, auth, me.id))
}
