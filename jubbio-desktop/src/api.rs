//! Auth API client. Mirrors `src/api/auth.ts` in the Electron/web app:
//! same endpoints, same JSON bodies, same `X-Client-Type: desktop-app` header.

use reqwest::blocking::{Client, RequestBuilder, Response};
use serde::Deserialize;
use serde_json::{json, Value};
use std::time::Duration;

const CLIENT_TYPE_HEADER: &str = "desktop-app";
pub(crate) const DEFAULT_BASE_URL: &str = "https://gateway.jubbio.com";

pub fn base_url() -> String {
    crate::platform::env_endpoint("JUBBIO_API_URL", DEFAULT_BASE_URL)
        .trim_end_matches('/')
        .to_string()
}

#[derive(Clone)]
pub struct Api {
    client: Client,
    pub base: String,
    feedback_epoch: u64,
}

#[derive(Debug, Clone, Deserialize)]
pub struct AuthResponse {
    pub access_token: String,
    #[serde(default, deserialize_with = "token_lifetime")]
    pub expires_in: Option<u64>,
    #[serde(default)]
    pub refresh_token: Option<String>,
}

fn token_lifetime<'de, D: serde::Deserializer<'de>>(deserializer: D) -> Result<Option<u64>, D::Error> {
    let value = Value::deserialize(deserializer)?;
    if value.is_null() {
        return Ok(None);
    }
    value
        .as_u64()
        .or_else(|| value.as_str()?.parse().ok())
        .map(Some)
        .ok_or_else(|| serde::de::Error::custom("invalid token lifetime"))
}

pub type Me = crate::app_api::CurrentUser;

#[derive(Debug, Clone)]
pub enum LoginOutcome {
    Authenticated(AuthResponse),
    Otp {
        verification_id: String,
        otp_expires_in: i64,
    },
    TwoFactor {
        login_ticket: String,
        user_id: i64,
        method: String,
    },
}

#[derive(Debug, Clone)]
pub enum RegisterOutcome {
    Authenticated(AuthResponse),
    Otp {
        verification_id: String,
        otp_expires_in: i64,
    },
}

#[derive(Debug, Clone)]
pub enum GoogleOutcome {
    Authenticated(AuthResponse),
    BirthDateRequired { message: String },
    LinkRequired { user_id: i64, message: String },
}

#[derive(Debug, Clone)]
pub struct ApiError {
    pub status: Option<u16>,
    pub code: Option<String>,
    pub message: String,
    pub retry_after: Option<Duration>,
    /// Structured error fields used by verification and server tier dialogs.
    pub details: Value,
}

impl ApiError {
    pub fn local(message: impl Into<String>) -> Self {
        Self {
            status: None,
            code: None,
            message: message.into(),
            retry_after: None,
            details: Value::Null,
        }
    }

    pub(crate) fn retry_after(body: &Value) -> Option<Duration> {
        let seconds = body.get("retry_after").or_else(|| body.get("retryAfter"))?;
        let seconds = seconds.as_f64().or_else(|| seconds.as_str()?.parse().ok())?;
        (seconds.is_finite() && seconds > 0.0).then(|| Duration::from_secs_f64(seconds.min(86400.0)))
    }

    pub(crate) fn rejected_access_token(&self) -> bool {
        self.status == Some(401)
            || (self.status == Some(403)
                && (matches!(
                    self.code.as_deref(),
                    Some(
                        "TOKEN_EXPIRED"
                            | "INVALID_TOKEN"
                            | "ACCESS_TOKEN_EXPIRED"
                            | "INVALID_ACCESS_TOKEN"
                            | "TOKEN_INVALID"
                    )
                ) || matches!(
                    self.message.trim().trim_end_matches('.').to_lowercase().as_str(),
                    "geçersiz veya süresi dolmuş token" | "invalid or expired token"
                )))
    }
}

impl std::fmt::Display for ApiError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.message)
    }
}

fn network(e: reqwest::Error) -> ApiError {
    ApiError::local(crate::i18n::format("auth.networkError", &[("e", &(e).to_string())]))
}

impl Api {
    pub fn new() -> Result<Self, reqwest::Error> {
        let client = Client::builder()
            .timeout(Duration::from_secs(20))
            .user_agent(user_agent())
            .redirect(reqwest::redirect::Policy::none())
            .build()?;
        Ok(Self {
            client,
            base: base_url(),
            feedback_epoch: crate::api_feedback::epoch(),
        })
    }

    fn url(&self, path: &str) -> String {
        format!("{}{}", self.base, path)
    }

    fn send(&self, req: RequestBuilder) -> Result<Value, ApiError> {
        self.send_with_feedback(req, Some(crate::api_feedback::Owner::Scope(self.feedback_epoch)))
    }

    fn send_with_feedback(&self, mut req: RequestBuilder, feedback: Option<crate::api_feedback::Owner>) -> Result<Value, ApiError> {
        if let Some(id) = crate::store::installation_id() {
            req = req.header("X-Installation-ID", id);
        }
        let request = req.header("X-Client-Type", CLIENT_TYPE_HEADER)
            .header(reqwest::header::ACCEPT_LANGUAGE, crate::i18n::language()).build().map_err(network)?;
        let method = request.method().as_str().to_owned();
        let path = request.url().path().to_owned();
        let resp = crate::http_log::execute(&self.client, request).map_err(network)?;
        read_json(resp, feedback, &method, &path)
    }

    fn post(&self, path: &str, body: &Value) -> Result<Value, ApiError> {
        self.send(self.client.post(self.url(path)).json(body))
    }

    fn post_bearer(&self, path: &str, token: &str, body: &Value) -> Result<Value, ApiError> {
        self.send(self.client.post(self.url(path)).bearer_auth(token).json(body))
    }


    /// Single-use grants are always sent in the body and never in a URL.
    pub(crate) fn qr_request<T: for<'de> Deserialize<'de>>(
        &self, action: &'static str, payload: &impl serde::Serialize,
    ) -> Result<T, ApiError> {
        let url = self.url(&format!("/api/v1/auth/qr/{action}"));
        let request = self.client.post(url).timeout(Duration::from_secs(12)).json(payload);
        from_value(self.send_with_feedback(request, None)?)
    }

    /// `POST /api/v1/auth/login`
    pub fn login(&self, email: &str, password: &str) -> Result<LoginOutcome, ApiError> {
        let v = self.post("/api/v1/auth/login", &json!({ "email": email, "password": password }))?;
        if v.get("verification_required").and_then(Value::as_bool) == Some(true) {
            return Ok(LoginOutcome::Otp {
                verification_id: str_field(&v, "verification_id"),
                otp_expires_in: i64_field(&v, "otp_expires_in", 300),
            });
        }
        if v.get("requires2FA").and_then(Value::as_bool) == Some(true) {
            return Ok(LoginOutcome::TwoFactor {
                login_ticket: str_field(&v, "login_ticket"),
                user_id: i64_field(&v, "userId", 0),
                method: str_field(&v, "twoFactorMethod"),
            });
        }
        Ok(LoginOutcome::Authenticated(from_value(v)?))
    }

    /// `POST /api/v1/auth/register`
    pub fn register(&self, body: &Value) -> Result<RegisterOutcome, ApiError> {
        let v = self.post("/api/v1/auth/register", body)?;
        if v.get("verification_required").and_then(Value::as_bool) == Some(true) {
            return Ok(RegisterOutcome::Otp {
                verification_id: str_field(&v, "verification_id"),
                otp_expires_in: i64_field(&v, "otp_expires_in", 300),
            });
        }
        Ok(RegisterOutcome::Authenticated(from_value(v)?))
    }

    /// `POST /api/v1/auth/verify/otp`
    pub fn verify_otp(&self, verification_id: &str, otp: &str) -> Result<AuthResponse, ApiError> {
        from_value(self.post(
            "/api/v1/auth/verify/otp",
            &json!({ "verification_id": verification_id, "otp": otp }),
        )?)
    }

    /// `POST /api/v1/auth/verify/resend` → (message, otp_expires_in)
    pub fn resend_otp(&self, verification_id: &str) -> Result<(String, i64), ApiError> {
        let v = self.post(
            "/api/v1/auth/verify/resend",
            &json!({ "verification_id": verification_id }),
        )?;
        Ok((str_field(&v, "message"), i64_field(&v, "otp_expires_in", 300)))
    }

    /// `POST /api/v1/auth/2fa/verify-login`
    pub fn verify_2fa(&self, user_id: i64, code: &str, login_ticket: &str) -> Result<AuthResponse, ApiError> {
        from_value(self.post(
            "/api/v1/auth/2fa/verify-login",
            &json!({ "userId": user_id, "code": code, "login_ticket": login_ticket }),
        )?)
    }

    /// `POST /api/v1/auth/refresh` with the stored refresh token (native clients send it in the body).
    pub fn refresh(&self, refresh_token: &str) -> Result<AuthResponse, ApiError> {
        let request = self
            .client
            .post(self.url("/api/v1/auth/refresh"))
            .timeout(Duration::from_secs(10))
            .json(&json!({ "refresh_token": refresh_token }));
        from_value(self.send(request)?)
    }

    /// `GET /api/v1/auth/me`
    pub fn me(&self, access_token: &str) -> Result<Me, ApiError> {
        let v = self.send(self.client.get(self.url("/api/v1/auth/me")).bearer_auth(access_token))?;
        let me: Me = from_value(v)?;
        if me.id <= 0 || me.username.trim().is_empty() {
            return Err(ApiError::local(crate::i18n::tr("auth.unexpectedError")));
        }
        Ok(me)
    }

    /// `POST /api/v1/auth/logout` (refresh token in the body)
    pub fn logout(&self, access_token: &str, refresh_token: &str) {
        let _ = self.post_bearer(
            "/api/v1/auth/logout",
            access_token,
            &json!({ "refresh_token": refresh_token }),
        );
    }

    /// `POST /api/v1/auth/forgot-password`
    pub fn forgot_password(&self, email: &str) -> Result<String, ApiError> {
        let v = self.post("/api/v1/auth/forgot-password", &json!({ "email": email }))?;
        Ok(str_field(&v, "message"))
    }




    /// `POST /api/v1/auth/google/exchange` → id_token
    pub fn google_exchange(&self, code: &str, redirect_uri: &str, code_verifier: &str) -> Result<String, ApiError> {
        let v = self.post(
            "/api/v1/auth/google/exchange",
            &json!({ "code": code, "redirect_uri": redirect_uri, "code_verifier": code_verifier }),
        )?;
        let id = str_field(&v, "id_token");
        if id.is_empty() {
            return Err(ApiError::local(crate::i18n::tr("auth.google.error")));
        }
        Ok(id)
    }

    /// `POST /api/v1/auth/google`
    pub fn google_auth(
        &self,
        id_token: &str,
        birth_date: Option<&str>,
        referral: Option<&str>,
    ) -> Result<GoogleOutcome, ApiError> {
        let mut body = json!({ "id_token": id_token });
        if let Some(b) = birth_date {
            body["birth_date"] = json!(b);
        }
        if let Some(r) = referral {
            body["referral_code"] = json!(r);
        }
        let v = self.post("/api/v1/auth/google", &body)?;
        match v.get("action").and_then(Value::as_str) {
            Some("birth_date_required") => Ok(GoogleOutcome::BirthDateRequired {
                message: str_field(&v, "message"),
            }),
            Some("link_required") => Ok(GoogleOutcome::LinkRequired {
                user_id: i64_field(&v, "user_id", 0),
                message: str_field(&v, "message"),
            }),
            _ => Ok(GoogleOutcome::Authenticated(from_value(v)?)),
        }
    }

    /// `POST /api/v1/auth/google/link-confirm`
    pub fn google_link_confirm(&self, user_id: i64, id_token: &str, password: &str) -> Result<AuthResponse, ApiError> {
        from_value(self.post(
            "/api/v1/auth/google/link-confirm",
            &json!({ "user_id": user_id, "id_token": id_token, "password": password }),
        )?)
    }

    /// `PUT /api/v1/auth/privacy/consent` (authenticated)
    pub fn marketing_consent(&self, access_token: &str) -> Result<(), ApiError> {
        let body = json!({ "consentType": "marketing", "granted": true, "purpose": crate::i18n::tr("auth.email") });
        self.send_with_feedback(
            self.client
                .put(self.url("/api/v1/auth/privacy/consent"))
                .bearer_auth(access_token)
                .json(&body),
            None,
        )
        .map(|_| ())
    }

    /// `POST /api/v1/marketing/subscribe`
    pub fn marketing_subscribe(&self, access_token: &str, email: &str) -> Result<(), ApiError> {
        match self.send_with_feedback(
            self.client
                .post(self.url("/api/v1/marketing/subscribe"))
                .bearer_auth(access_token)
                .json(&json!({ "email": email })),
            None,
        ) {
            // This endpoint returns 409 when the email is already subscribed.
            Ok(_) | Err(ApiError { status: Some(409), .. }) => Ok(()),
            Err(error) => Err(error),
        }
    }
}


fn str_field(v: &Value, key: &str) -> String {
    v.get(key).and_then(Value::as_str).unwrap_or_default().to_string()
}

fn i64_field(v: &Value, key: &str, default: i64) -> i64 {
    v.get(key).and_then(Value::as_i64).unwrap_or(default)
}

fn from_value<T: for<'de> Deserialize<'de>>(v: Value) -> Result<T, ApiError> {
    serde_json::from_value(v)
        .map_err(|e| ApiError::local(crate::i18n::format("auth.unexpectedError", &[("e", &(e).to_string())])))
}

/// Reads the body. Non-2xx responses become `ApiError` with the server's message and code.
fn read_json(resp: Response, owner: Option<crate::api_feedback::Owner>, method: &str, path: &str) -> Result<Value, ApiError> {
    let status = resp.status();
    let text = resp.text().map_err(network)?;
    if let Some(owner) = owner {
        crate::api_feedback::response(owner, method, path, status.as_u16(), text.as_bytes(), Default::default());
    }
    let body: Value = serde_json::from_str(&text).unwrap_or(Value::Null);
    if status.is_success() {
        return Ok(body);
    }
    let code = status.as_u16();
    let server_code = body.get("code").and_then(Value::as_str).map(str::to_string);
    let message = match code {
        429 => crate::i18n::tr("template.settings.rateLimited").to_string(),
        _ => body
            .get("message")
            .or_else(|| body.get("error"))
            .and_then(Value::as_str)
            .map(str::to_string)
            .unwrap_or_else(|| crate::i18n::format("dm.operationFailed", &[("code", &(code).to_string())])),
    };
    Err(ApiError {
        status: Some(code),
        code: server_code,
        message,
        retry_after: (code == 429).then(|| ApiError::retry_after(&body)).flatten(),
        details: body,
    })
}

/// The `User-Agent` of every request. The backend reads the operating system out of it for the device and session lists
/// (`Windows NT`, `Mac OS X`, `Linux`), so the product token is followed by the platform in the usual comment form.
pub(crate) fn user_agent() -> &'static str {
    static AGENT: std::sync::OnceLock<String> = std::sync::OnceLock::new();
    AGENT.get_or_init(|| {
        let platform = if cfg!(windows) {
            "Windows NT 10.0; Win64; x64".to_owned()
        } else if cfg!(target_os = "macos") {
            // browsers freeze the macOS version in the string and report Intel on Apple silicon too
            "Macintosh; Intel Mac OS X 10_15_7".to_owned()
        } else {
            format!("X11; Linux {}", std::env::consts::ARCH)
        };
        format!("Jubbio-Native/{} ({platform})", env!("CARGO_PKG_VERSION"))
    })
}

#[cfg(test)]
mod user_agent_tests {
    #[test]
    fn names_the_operating_system_the_backend_looks_for() {
        let agent = super::user_agent();
        assert!(agent.starts_with("Jubbio-Native/"));
        assert!(["Windows NT", "Mac OS X", "Linux"].iter().any(|os| agent.contains(os)), "{agent}");
    }
}
