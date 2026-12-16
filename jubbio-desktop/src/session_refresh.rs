//! Access-token source of the REST client. The Slint client keeps this in its global state; here a
//! `Session` object owns the tokens and refreshes them when the server rejects the access token.
use crate::api::{Api, ApiError, AuthResponse};
use std::time::Duration;
mod coordinator;
pub(crate) use coordinator::validate as validate_auth;
pub(crate) use coordinator::{TokenBackend, TokenCoordinator};

#[derive(Clone)]
pub(crate) struct Access {
    pub token: String,
    pub revision: u64,
}

pub(crate) trait Session: Send + Sync {
    fn base(&self) -> String;
    /// The native session owns the HTTP pool. Headers, tokens and feedback
    /// generations are still attached to individual requests.
    fn rest_pool(&self) -> Option<&std::sync::OnceLock<reqwest::blocking::Client>> { None }
    fn access(&self) -> Result<Access, ApiError>;
    /// Renews the token unless another caller already did (`revision` is the one that was rejected).
    fn refresh(&self, revision: u64) -> Result<Access, ApiError>;
    /// Revokes the login on the server and forgets it on this machine.
    fn sign_out(&self);
    fn renew_if_due(&self) -> Result<Option<Access>, ApiError> {
        Ok(None)
    }
    fn next_refresh_in(&self) -> Duration {
        Duration::from_secs(30)
    }
    fn watch_tokens(&self)->Option<std::sync::mpsc::Receiver<()>>{None}
}

/// Internal refresh diagnostics never become a raw token-error message in a feature UI.
pub(crate) fn public_error(error:ApiError)->ApiError{
    let permanent=rejected_refresh(&error);
    ApiError{status:error.status,code:Some(if permanent{"SESSION_INVALID"}else{"AUTH_REFRESH_UNAVAILABLE"}.into()),message:crate::i18n::tr(if permanent{"auth.sessionExpired"}else{"auth.networkError"}).into(),retry_after:None,details:serde_json::Value::Null}
}

pub(crate) fn access(session: &crate::C, _generation: u64) -> Result<Access, ApiError> {
    session.access()
}

pub(crate) fn refresh(session: &crate::C, _generation: u64, revision: u64) -> Result<Access, ApiError> {
    session.refresh(revision)
}

fn unavailable() -> ApiError {
    ApiError::local(crate::i18n::tr("auth.networkError"))
}

pub(crate) fn rejected_refresh(error: &ApiError) -> bool {
    // Same permanent failures as React's services/authRefresh.ts. In particular,
    // an unclassified 401 can be temporary and must not erase a saved session.
    matches!(error.status, Some(401 | 403 | 404))
        && (matches!(
            error.code.as_deref(),
            Some(
                "REFRESH_TOKEN_NOT_FOUND"
                    | "REFRESH_TOKEN_INVALID"
                    | "INVALID_REFRESH_TOKEN"
                    | "REFRESH_TOKEN_EXPIRED"
                    | "REFRESH_TOKEN_REVOKED"
                    | "SESSION_INVALID"
                    | "SESSION_MISMATCH"
                    | "DEVICE_MISMATCH"
                    | "TOKEN_VERSION_MISMATCH"
                    | "ACCOUNT_DISABLED"
                    | "ACCOUNT_BANNED"
                    | "USER_NOT_FOUND"
                    | "DEVICE_BANNED"
            )
        ) || (error.status == Some(401)
            && error.code.as_deref().is_none_or(str::is_empty)
            && matches!(
                error.message.trim().trim_end_matches('.').to_lowercase().as_str(),
                "yenileme token'ı bulunamadı"
                    | "geçersiz yenileme token'ı"
                    | "oturum süresi dolmuş. lütfen tekrar giriş yapın"
                    | "oturum geçersiz. lütfen tekrar giriş yapın"
                    | "refresh token not found"
                    | "refresh token expired"
                    | "refresh token bulunamadı"
                    | "refresh token geçersiz"
            )))
}

/// Retry transient failures once, including while restoring a saved session.
pub(crate) fn request(api: &Api, token: &str, current: impl Fn() -> bool) -> Result<AuthResponse, ApiError> {
    if !current() {
        return Err(unavailable());
    }
    let result = api.refresh(token);
    if let Err(error) = &result {
        if !rejected_refresh(error)
            && error
                .status
                .is_none_or(|status| matches!(status, 401 | 408 | 429 | 500..=599))
        {
            std::thread::sleep(Duration::from_secs(1));
            if !current() {
                return Err(unavailable());
            }
            return checked_response(api.refresh(token));
        }
    }
    checked_response(result)
}

fn checked_response(result: Result<AuthResponse, ApiError>) -> Result<AuthResponse, ApiError> {
    result.and_then(|auth| {
        if auth.access_token.trim().is_empty() {
            Err(unavailable())
        } else {
            Ok(auth)
        }
    })
}
