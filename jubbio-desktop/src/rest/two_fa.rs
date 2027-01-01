use crate::app_api::react::Target;
use crate::app_api::{ApiError, AppApi};
use crate::rest::{flatten, to_json};
use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct TwoFASetupRequest {
    #[serde(deserialize_with = "crate::rest::lenient::or_default")]
    pub method: TwoFASetupRequestMethod,
}

/// One of: "app", "email".
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum TwoFASetupRequestMethod {
    #[serde(rename = "app")]
    App,
    #[serde(rename = "email")]
    Email,
    /// A value this client does not know.
    #[default]
    #[serde(other)]
    Other,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct TwoFASetupAppResponse {
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub message: String,
    #[serde(rename = "sessionId", default, deserialize_with = "crate::rest::lenient::string")]
    pub session_id: String,
    #[serde(rename = "qrCode", default, deserialize_with = "crate::rest::lenient::string")]
    pub qr_code: String,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub secret: String,
    #[serde(
        rename = "backupCodes",
        default,
        deserialize_with = "crate::rest::lenient::or_default"
    )]
    pub backup_codes: Vec<String>,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub method: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct TwoFASetupEmailResponse {
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub message: String,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub method: String,
    #[serde(rename = "expiresIn", default, deserialize_with = "crate::rest::lenient::int")]
    pub expires_in: i64,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct TwoFASetupResponseVariant {
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub message: String,
    #[serde(
        rename = "sessionId",
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub session_id: Option<String>,
    #[serde(
        rename = "qrCode",
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub qr_code: Option<String>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub secret: Option<String>,
    #[serde(rename = "backupCodes", default, skip_serializing_if = "Option::is_none")]
    pub backup_codes: Option<Vec<String>>,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub method: String,
    #[serde(
        rename = "expiresIn",
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_int"
    )]
    pub expires_in: Option<i64>,
}

pub type TwoFASetupResponse = TwoFASetupResponseVariant;

/// One of: "app", "email", "backup".
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum Verify2FAMethod {
    #[serde(rename = "app")]
    App,
    #[serde(rename = "email")]
    Email,
    #[serde(rename = "backup")]
    Backup,
    /// A value this client does not know.
    #[default]
    #[serde(other)]
    Other,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Verify2FAResponse {
    #[serde(deserialize_with = "crate::rest::lenient::bool")]
    pub success: bool,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub message: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Activate2FAResponse {
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub message: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct ResendEmail2FAResponse {
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub message: String,
    #[serde(rename = "expiresIn", default, deserialize_with = "crate::rest::lenient::int")]
    pub expires_in: i64,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct SendEmail2FACodeResponse {
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub message: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Disable2FAResponse {
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub message: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct RegenerateBackupCodesResponse {
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub message: String,
    #[serde(
        rename = "backupCodes",
        default,
        deserialize_with = "crate::rest::lenient::or_default"
    )]
    pub backup_codes: Vec<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DeleteAccountResponse {
    success: bool,
    deletion_date: Option<String>,
    audit_trail_kept: Option<bool>,
    #[serde(rename = "requires2FA")]
    requires_2fa: Option<bool>,
    two_factor_method: Option<String>,
}

#[derive(Debug, PartialEq)]
pub enum Deletion {
    Confirmed,
    Challenge(String),
}

impl DeleteAccountResponse {
    fn outcome(self) -> Result<Deletion, ApiError> {
        if self.success && self.deletion_date.is_some_and(|date| !date.is_empty()) && self.audit_trail_kept.is_some() {
            return Ok(Deletion::Confirmed)
        }
        if !self.success && self.requires_2fa == Some(true) {
            if let Some(method) = self.two_factor_method.filter(|s| matches!(s.as_str(), "email" | "app")) {
                return Ok(Deletion::Challenge(method))
            }
        }
        Err(ApiError::local(crate::i18n::tr("privacy.deleteAccountModal.failed")))
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Check2FAStatusResponse {
    #[serde(
        rename = "twoFactorEnabled",
        default,
        deserialize_with = "crate::rest::lenient::bool"
    )]
    pub two_factor_enabled: bool,
    #[serde(rename = "twoFactorMethod", default, skip_serializing_if = "Option::is_none")]
    pub two_factor_method: Option<Check2FAStatusResponseTwoFactorMethod>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_bool"
    )]
    pub enabled: Option<bool>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub method: Option<String>,
    #[serde(
        rename = "enabledAt",
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub enabled_at: Option<String>,
    #[serde(
        rename = "hasBackupCodes",
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_bool"
    )]
    pub has_backup_codes: Option<bool>,
}

/// One of: "totp", "email".
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum Check2FAStatusResponseTwoFactorMethod {
    #[serde(rename = "totp")]
    Totp,
    #[serde(rename = "email")]
    Email,
    /// A value this client does not know.
    #[default]
    #[serde(other)]
    Other,
}

/// `POST {url}`
pub fn post<T: serde::de::DeserializeOwned>(
    api: &AppApi,
    url: &str,
    body: Option<&serde_json::Value>,
) -> Result<T, ApiError> {
    let mut args = serde_json::Map::new();
    args.insert("url".into(), to_json(&url));
    if let Some(value) = body {
        args.insert("body".into(), to_json(&value));
    }
    let response = api.execute_args_body("2fa.post#1", &Value::Object(args), Target::Gateway, None)?;
    response.json()
}

/// `POST /api/v1/auth/2fa/setup`
pub fn setup_two_fa(api: &AppApi, data: &TwoFASetupRequest) -> Result<TwoFASetupResponseVariant, ApiError> {
    let mut args = serde_json::Map::new();
    args.insert("data".into(), to_json(&data));
    let response = api.execute_args_body("2fa.setup2FA#1", &Value::Object(args), Target::Gateway, None)?;
    response.json()
}

/// `POST /api/v1/auth/2fa/verify`
pub fn verify_two_fa(
    api: &AppApi,
    code: &str,
    method: &Verify2FAMethod,
    session_id: Option<&str>,
) -> Result<Verify2FAResponse, ApiError> {
    let mut args = serde_json::Map::new();
    args.insert("code".into(), to_json(&code));
    args.insert("method".into(), to_json(&method));
    if let Some(value) = session_id {
        args.insert("sessionId".into(), to_json(&value));
    }
    let response = api.execute_args_body("2fa.verify2FA#1", &Value::Object(args), Target::Gateway, None)?;
    response.json()
}

/// `POST /api/v1/auth/2fa/activate`
pub fn activate_two_fa(api: &AppApi, session_id: &str, otp_code: &str) -> Result<Activate2FAResponse, ApiError> {
    let mut args = serde_json::Map::new();
    args.insert("sessionId".into(), to_json(&session_id));
    args.insert("otpCode".into(), to_json(&otp_code));
    let response = api.execute_args_body("2fa.activate2FA#1", &Value::Object(args), Target::Gateway, None)?;
    response.json()
}

/// `POST /api/v1/auth/2fa/resend-email`
pub fn resend_email_two_fa(api: &AppApi) -> Result<ResendEmail2FAResponse, ApiError> {
    let mut args = serde_json::Map::new();
    let response = api.execute_args_body("2fa.resendEmail2FA#1", &Value::Object(args), Target::Gateway, None)?;
    response.json()
}

/// `POST /api/v1/auth/2fa/send-code`
pub fn send_email_two_fa_code(api: &AppApi) -> Result<SendEmail2FACodeResponse, ApiError> {
    let mut args = serde_json::Map::new();
    let response = api.execute_args_body("2fa.sendEmail2FACode#1", &Value::Object(args), Target::Gateway, None)?;
    response.json()
}

/// `POST /api/v1/auth/2fa/disable`
pub fn disable_two_fa(api: &AppApi, password: &str, two_factor_code: &str) -> Result<Disable2FAResponse, ApiError> {
    let mut args = serde_json::Map::new();
    args.insert("password".into(), to_json(&password));
    args.insert("twoFactorCode".into(), to_json(&two_factor_code));
    let response = api.execute_args_body("2fa.disable2FA#1", &Value::Object(args), Target::Gateway, None)?;
    response.json()
}

/// `POST /api/v1/auth/2fa/regenerate-backup`
pub fn regenerate_backup_codes(api: &AppApi, password: &str) -> Result<RegenerateBackupCodesResponse, ApiError> {
    let mut args = serde_json::Map::new();
    args.insert("password".into(), to_json(&password));
    let response = api.execute_args_body(
        "2fa.regenerateBackupCodes#1",
        &Value::Object(args),
        Target::Gateway,
        None,
    )?;
    response.json()
}

/// `POST /api/v1/auth/privacy/delete-account`
pub fn delete_account(api: &AppApi, proof: Value, two_factor_code: Option<&str>) -> Result<Deletion, ApiError> {
    let mut body = proof;
    if let Some(code) = two_factor_code {
        body["twoFactorCode"] = Value::String(code.to_ascii_uppercase());
    }
    let response = api.execute_react(
        "2fa.deleteAccount#1",
        crate::app_api::react::Request {
            body: Some(crate::app_api::react::RequestBody::Json(body)),
            ..Default::default()
        },
    )?;
    response.json::<DeleteAccountResponse>()?.outcome()
}

pub fn start_apple_deletion(api: &AppApi) -> Result<(String,String),ApiError> {
    let data: Value = api.request_json(reqwest::Method::POST, "/api/v1/auth/privacy/apple/start", &serde_json::json!({}))?;
    let url = data["url"].as_str().unwrap_or_default();
    let challenge = data["challenge"].as_str().unwrap_or_default();
    if !url.starts_with("https://appleid.apple.com/auth/authorize?") || challenge.is_empty() {
        return Err(ApiError::local(crate::i18n::tr("privacy.deleteAccountModal.failed")));
    }
    Ok((url.to_owned(),challenge.to_owned()))
}

#[cfg(test)]
mod deletion_tests {
    use super::*;
    use serde_json::json;
    #[test]
    fn deletion_needs_explicit_confirmation() {
        let decode = |data| serde_json::from_value::<DeleteAccountResponse>(data).unwrap().outcome();
        assert_eq!(decode(json!({"success":false,"requires2FA":true,"twoFactorMethod":"email"})).unwrap(),Deletion::Challenge("email".to_owned()));
        assert!(decode(json!({"success":false,"deletionDate":"date","auditTrailKept":true})).is_err());
        assert!(decode(json!({"success":true})).is_err());
        assert_eq!(decode(json!({"success":true,"deletionDate":"date","auditTrailKept":true})).unwrap(),Deletion::Confirmed);
    }
}

/// `GET /api/v1/auth/2fa/status`
pub fn check_two_fa_status(api: &AppApi) -> Result<Check2FAStatusResponse, ApiError> {
    let mut args = serde_json::Map::new();
    let response = api.execute_args_body("2fa.check2FAStatus#1", &Value::Object(args), Target::Gateway, None)?;
    response.json()
}
