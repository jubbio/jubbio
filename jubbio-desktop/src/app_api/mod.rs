#![allow(dead_code)]
//! REST client for the main app (after login). Ports the web app's `src/api/*.ts` modules
//! (`user.ts`, `guilds.ts`, `channels.ts`, `message.ts`, `dm.ts`, `friends.ts`, `inbox.ts`)
//! to blocking reqwest calls. Base URL, `X-Client-Type: desktop-app` header and Bearer auth
//! follow `src/api.rs`. Each endpoint function in `endpoints.rs` documents the route it calls.

#[cfg(test)]
mod auth_tests;
#[cfg(test)]
pub(crate) use auth_tests::fixture_session;
mod endpoints;
pub mod expr;
mod messaging;
pub mod stickers;
mod models;
pub mod react;

pub use crate::api::ApiError;
#[allow(unused_imports)]
pub use messaging::{ChatScope, OutgoingMessage};
pub use models::*;

use reqwest::blocking::{Client, RequestBuilder};
use reqwest::Method;
use serde::de::DeserializeOwned;
use serde_json::Value;
use std::time::Duration;

pub const CLIENT_TYPE_HEADER: &str = "desktop-app";

/// Authenticated API client. Cheap to clone (the reqwest client is reference counted).
#[derive(Clone)]
pub struct AppApi {
    client: Client,
    base: String,
    token: String,
    session: Option<(crate::C, u64)>,
    feedback_epoch: u64,
    upload_progress: Option<UploadProgress>,
}

pub(crate) type UploadProgress = std::sync::Arc<dyn Fn(u8) + Send + Sync>;

/// Hands a request body to the transport in pieces, reporting how much of it has gone (like axios' `onUploadProgress`).
struct CountedBody {
    body: std::io::Cursor<Vec<u8>>,
    progress: UploadProgress,
}

impl std::io::Read for CountedBody {
    fn read(&mut self, buffer: &mut [u8]) -> std::io::Result<usize> {
        let read = std::io::Read::read(&mut self.body, buffer)?;
        let total = self.body.get_ref().len().max(1) as u64;
        (self.progress)((self.body.position() * 100 / total).min(100) as u8);
        Ok(read)
    }
}

impl AppApi {
    /// A client whose request bodies report their upload progress.
    pub(crate) fn with_upload_progress(&self, progress: UploadProgress) -> Self {
        Self { upload_progress: Some(progress), ..self.clone() }
    }

    pub(crate) fn session_user(&self) -> Result<crate::api::Me, ApiError> {
        let me: crate::api::Me = self.get("/api/v1/auth/me", vec![])?;
        if me.id <= 0 || me.username.trim().is_empty() {
            return Err(ApiError::local(crate::i18n::tr("auth.unexpectedError")));
        }
        Ok(me)
    }
    /// Uses the same gateway as sign-in, including development-only overrides.
    pub fn new(access_token: impl Into<String>) -> Result<Self, ApiError> {
        Self::with_base(crate::api::base_url(), access_token)
    }

    pub fn with_base(base: impl Into<String>, access_token: impl Into<String>) -> Result<Self, ApiError> {
        let client = Client::builder()
            .timeout(Duration::from_secs(20))
            .user_agent(crate::api::user_agent())
            // A 307/308 could otherwise replay the body and installation ID to a different server.
            .redirect(reqwest::redirect::Policy::custom(|attempt| {
                let next = attempt.url();
                if next.username().is_empty()
                    && next.password().is_none()
                    && attempt.previous().first().is_some_and(|first| first.origin() == next.origin())
                {
                    reqwest::redirect::Policy::default().redirect(attempt)
                } else {
                    attempt.stop()
                }
            }))
            .build()
            .map_err(|e| ApiError::local(crate::i18n::format("auth.unexpectedError", &[("e", &(e).to_string())])))?;
        Ok(Self::with_client(client, base.into(), access_token.into()))
    }

    fn with_client(client: Client, base: String, token: String) -> Self {
        Self {
            client,
            base: base.trim_end_matches('/').to_string(),
            token,
            session: None,
            feedback_epoch: crate::api_feedback::epoch(),
            upload_progress: None,
        }
    }

    pub(crate) fn for_session(c: crate::C, generation: u64) -> Result<Self, ApiError> {
        let mut api = if let Some(client) = c.rest_pool().and_then(|slot| slot.get()) {
            Self::with_client(client.clone(), c.base(), String::new())
        } else {
            let api = Self::with_base(c.base(), String::new())?;
            if let Some(slot) = c.rest_pool() {
                let _ = slot.set(api.client.clone());
            }
            api
        };
        api.session = Some((c, generation));
        Ok(api)
    }

    pub fn base(&self) -> &str {
        &self.base
    }

    /// Builds a request for `path` (must start with `/`). Auth and client headers are added in `exec`.
    fn request(&self, method: Method, path: &str) -> RequestBuilder {
        self.client.request(method, format!("{}{}", self.base, path))
    }

    pub(crate) fn request_json<T: DeserializeOwned>(&self, method: Method, path: &str, body: &Value) -> Result<T, ApiError> {
        self.run(self.json_request(method, path, body))
    }

    fn json_request(&self, method: Method, path: &str, body: &Value) -> RequestBuilder {
        let mut request = self.request(method, path).json(body);
        if let Some(id) = crate::store::installation_id() {
            request = request.header("X-Installation-ID", id);
        }
        request
    }

    /// Unread totals of other saved accounts. Their refresh tokens in the body are the proof the
    /// browser sends as cookies, so neither the request nor an error page may reach user feedback or logs.
    pub(crate) fn accounts_unread(&self, tokens: &[String], timeout: Duration) -> Option<Value> {
        let mut request = self
            .json_request(Method::POST, "/api/v1/auth/accounts/unread/desktop", &serde_json::json!({ "tokens": tokens }))
            .header("X-Client-Type", CLIENT_TYPE_HEADER)
            .header(reqwest::header::CACHE_CONTROL, "no-store")
            .timeout(timeout);
        if !self.token.is_empty() {
            request = request.bearer_auth(&self.token);
        }
        let response = self.send_raw(request, true).ok()?;
        (response.status == reqwest::StatusCode::OK).then(|| serde_json::from_slice(&response.body).ok()).flatten()
    }

    /// For background reads and forms that already handle their own error feedback.
    pub(crate) fn silent_json<T: DeserializeOwned>(&self, method: Method, path: &str, body: Option<&Value>) -> Result<T, ApiError> {
        self.silent_json_with_timeout(method, path, body, None)
    }

    /// Short consent leases must fail closed before the longer general API timeout.
    pub(crate) fn silent_json_with_timeout<T: DeserializeOwned>(&self, method: Method, path: &str, body: Option<&Value>, timeout: Option<Duration>) -> Result<T, ApiError> {
        let request = match body {
            Some(body) => self.json_request(method, path, body),
            None => self.request(method, path),
        };
        let request = match timeout {
            Some(duration) => request.timeout(duration),
            None => request,
        };
        let text = self.exec_with_options(request, crate::api_feedback::Options { skip_toast: true, skip_rate_limit: true })?;
        Self::decode_json(&text)
    }

    pub(crate) fn get<T: DeserializeOwned>(&self, path: &str, query: Vec<(&str, String)>) -> Result<T, ApiError> {
        self.run(self.request(Method::GET, path).query(&query))
    }

    /// Sends the request with `X-Client-Type` and (when set) the Bearer token, returns the body text on 2xx.
    fn exec(&self, req: RequestBuilder) -> Result<String, ApiError> {
        self.exec_with_options(req, Default::default())
    }

    fn exec_with_options(&self, req: RequestBuilder, options: crate::api_feedback::Options) -> Result<String, ApiError> {
        let mut req = req
            .header("X-Client-Type", CLIENT_TYPE_HEADER)
            .header(reqwest::header::ACCEPT_LANGUAGE, crate::i18n::language());
        if !self.token.is_empty() {
            req = req.bearer_auth(&self.token);
        }
        let response = self.send(req, true, options)?;
        let text = String::from_utf8_lossy(&response.body);
        if response.status.is_success() {
            Ok(text.into_owned())
        } else {
            Err(http_error(response.status.as_u16(), &text))
        }
    }

    fn send(&self, request: RequestBuilder, use_session: bool, options: crate::api_feedback::Options) -> Result<react::Response, ApiError> {
        let request = request.build().map_err(network)?;
        let method = request.method().as_str().to_owned();
        let path = request.url().path().to_owned();
        let response = self.send_raw(RequestBuilder::from_parts(self.client.clone(), request), use_session)?;
        let owner = self.session.as_ref().map(|(session,_)| crate::api_feedback::Owner::Session(crate::api_feedback::session_key(session)))
            .unwrap_or(crate::api_feedback::Owner::Scope(self.feedback_epoch));
        crate::api_feedback::response(owner, &method, &path, response.status.as_u16(), &response.body, options);
        Ok(response)
    }

    /// Read private board bytes or explicitly publish the current PNG. The same
    /// session, gateway and redirect policy as the document API apply to both.
    pub(crate) fn board_binary(
        &self, guild: &str, room: &str, asset: Option<&str>, png: Option<Vec<u8>>,
    ) -> Result<react::Response, ApiError> {
        let reject = || ApiError::local(crate::i18n::tr("roomActivities.failed"));
        let guild = guild.parse::<i64>().ok().filter(|id| *id > 0).ok_or_else(reject)?;
        let room = room.parse::<i64>().ok().filter(|id| *id > 0).ok_or_else(reject)?;
        let path = format!("/api/v1/guilds/{guild}/rooms/{room}/board");
        let request = match (asset, png) {
            (Some(hash), None) if hash.len() == 64 && hash.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b)) =>
                self.request(Method::GET, &path).query(&[("asset", hash)]),
            (None, Some(bytes)) if bytes.len() <= 5 << 20 && bytes.starts_with(b"\x89PNG\r\n\x1a\n") =>
                self.request(Method::POST, &path).query(&[("export", "png")])
                    .header(reqwest::header::CONTENT_TYPE, "image/png").body(bytes),
            _ => return Err(reject()),
        };
        let mut request = request.header("X-Client-Type", CLIENT_TYPE_HEADER)
            .header(reqwest::header::CACHE_CONTROL, "no-store").timeout(Duration::from_secs(25));
        if !self.token.is_empty() {
            request = request.bearer_auth(&self.token);
        }
        self.send_raw(request, true)
    }

    /// Private photos are never URL attachments. Bypass response text, feedback,
    /// disk downloads, the upload queue and all automatic network retries.
    pub(crate) fn private_photo_request(
        &self, channel: &str, message: Option<&str>, upload: Option<(String, Vec<u8>)>,
    ) -> Result<react::Response, ApiError> {
        let reject = || ApiError::local(crate::i18n::tr("dm.operationFailed"));
        let channel = channel.parse::<u64>().ok().filter(|&id| id > 0).ok_or_else(reject)?;
        let request = match (message, upload) {
            (Some(id), None) => {
                let id = id.parse::<u64>().ok().filter(|&id| id > 0).ok_or_else(reject)?;
                self.request(Method::POST, &format!("/api/v1/dm/{channel}/photos/{id}/open"))
                    .header(reqwest::header::ACCEPT, "image/jpeg")
            }
            (None, Some((kind, bytes))) => self.request(Method::POST, &format!("/api/v1/dm/{channel}/photos"))
                .header(reqwest::header::CONTENT_TYPE, kind).body(bytes),
            _ => return Err(reject()),
        };
        let mut request = request.header("X-Client-Type", CLIENT_TYPE_HEADER)
            .header(reqwest::header::CACHE_CONTROL, "no-store");
        // Acquire a current token before sending. Refreshing and replaying this
        // POST after a denial could consume a one-time photo without a new click.
        if let Some((session, generation)) = self.session.as_ref() {
            let access = crate::session_refresh::access(session, *generation)
                .map_err(crate::session_refresh::public_error)?;
            request = request.bearer_auth(access.token);
        } else if !self.token.is_empty() {
            request = request.bearer_auth(&self.token);
        }
        self.send_raw(request, false)
    }

    fn send_raw(&self, request: RequestBuilder, use_session: bool) -> Result<react::Response, ApiError> {
        let progress = self.upload_progress.clone();
        // the body is wrapped per attempt, after the retry copy is taken (a stream cannot be cloned)
        let send_once = |request: RequestBuilder| -> Result<react::Response, ApiError> {
            let (client, built) = request.build_split();
            let mut built = built.map_err(|error| network(error.without_url()))?;
            if let Some(progress) = progress.clone() {
                if let Some(bytes) = built.body().and_then(|body| body.as_bytes()).map(<[u8]>::to_vec) {
                    let length = bytes.len() as u64;
                    let counted = CountedBody { body: std::io::Cursor::new(bytes), progress };
                    *built.body_mut() = Some(reqwest::blocking::Body::sized(counted, length));
                }
            }
            let response = crate::http_log::execute(&client, built).map_err(|error| network(error.without_url()))?;
            Ok(react::Response {
                status: response.status(),
                headers: response.headers().clone(),
                body: response.bytes().map_err(|error| network(error.without_url()))?.to_vec(),
            })
        };

        let Some((c, generation)) = self.session.as_ref().filter(|_| use_session) else {
            return send_once(request);
        };
        let access = crate::session_refresh::access(c, *generation).map_err(crate::session_refresh::public_error)?;
        let retry = request.try_clone();
        let first = send_once(request.bearer_auth(access.token))?;
        let rejected = |response: &react::Response| {
            matches!(response.status.as_u16(), 401 | 403)
                && http_error(response.status.as_u16(), &String::from_utf8_lossy(&response.body))
                    .rejected_access_token()
        };
        if !rejected(&first) {
            return Ok(first);
        }

        let fresh = crate::session_refresh::refresh(c, *generation, access.revision).map_err(crate::session_refresh::public_error)?;
        let retry = retry.ok_or_else(|| ApiError::local(crate::i18n::tr("dm.operationFailed")))?;
        let response = send_once(retry.bearer_auth(fresh.token))?;
        if rejected(&response) {
            return Err(ApiError::local(crate::i18n::tr("dm.operationFailed")));
        }
        Ok(response)
    }

    /// Sends and decodes the JSON body into `T`. An empty body decodes as `null`.
    fn run<T: DeserializeOwned>(&self, req: RequestBuilder) -> Result<T, ApiError> {
        Self::decode_json(&self.exec(req)?)
    }

    fn decode_json<T: DeserializeOwned>(text: &str) -> Result<T, ApiError> {
        let src = if text.trim().is_empty() { "null" } else { text };
        serde_json::from_str(src)
            .map_err(|e| ApiError::local(crate::i18n::format("auth.unexpectedError", &[("e", &(e).to_string())])))
    }

    /// Sends and ignores the response body (for endpoints whose result the app does not use).
    fn run_unit(&self, req: RequestBuilder) -> Result<(), ApiError> {
        self.exec(req).map(|_| ())
    }

    /// `PUT /api/v1/guilds/{id}/ownership` — transfers ownership to `new_owner_id`
    /// (`OwnershipSettings.tsx`, a raw REST call with no gateway op). Password / Google token / 2FA
    /// code are included when present. Returns the raw JSON body so the caller can detect a
    /// `requires2FA` challenge or an error message.
    pub fn transfer_ownership(
        &self,
        guild_id: &str,
        new_owner_id: &str,
        password: Option<&str>,
        google_id_token: Option<&str>,
        two_factor_code: Option<&str>,
    ) -> Result<Value, ApiError> {
        let mut body = serde_json::Map::new();
        body.insert("new_owner_id".into(), Value::String(new_owner_id.to_owned()));
        if let Some(p) = password {
            body.insert("password".into(), Value::String(p.to_owned()));
        }
        if let Some(g) = google_id_token {
            body.insert("google_id_token".into(), Value::String(g.to_owned()));
        }
        if let Some(c) = two_factor_code {
            body.insert("two_factor_code".into(), Value::String(c.to_owned()));
        }
        let path = format!("/api/v1/guilds/{guild_id}/ownership");
        self.run(self.request(Method::PUT, &path).json(&Value::Object(body)))
    }
}

fn network(e: reqwest::Error) -> ApiError {
    let mut error = ApiError::local(crate::i18n::format("auth.networkError", &[("e", &(e).to_string())]));
    if e.is_timeout() || e.is_connect() || e.is_body() || (e.is_request() && !e.is_builder()) {
        error.code = Some("CLIENT_TRANSPORT_ERROR".into());
    }
    error
}

/// Same error mapping as `crate::api::read_json`: 429 gets a fixed message, otherwise `message` or `error`.
fn http_error(code: u16, text: &str) -> ApiError {
    let body: Value = serde_json::from_str(text).unwrap_or(Value::Null);
    let server_code = body.get("code").or_else(|| body.get("error_code")).and_then(Value::as_str).map(str::to_string);
    let message = match code {
        429 => crate::i18n::tr("template.settings.rateLimited").to_string(),
        _ => body
            .get("message")
            .or_else(|| body.get("error"))
            .and_then(Value::as_str)
            .map(str::to_string)
            .unwrap_or_else(|| crate::i18n::format("dm.operationFailed", &[("code", &(code).to_string())])),
    };
    ApiError {
        status: Some(code),
        code: server_code,
        message,
        retry_after: (code == 429).then(|| ApiError::retry_after(&body)).flatten(),
        details: body,
    }
}
