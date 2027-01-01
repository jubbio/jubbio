use crate::app_api::react::Target;
use crate::app_api::{ApiError, AppApi};
use crate::rest::{flatten, to_json};
use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct RegisterData {
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub referral_code: Option<String>,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub email: String,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub username: String,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub password: String,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub birth_date: String,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub display_name: Option<String>,
    #[serde(
        rename = "turnstileToken",
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub turnstile_token: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct AuthResponse {
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub token_type: String,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub access_token: String,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub session_id: String,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub device_id: String,
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub expires_in: i64,
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub refresh_expires_in: i64,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub refresh_token: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct VerificationPendingResponse {
    #[serde(deserialize_with = "crate::rest::lenient::bool")]
    pub verification_required: bool,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub verification_type: String,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub verification_id: String,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub message: String,
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub otp_expires_in: i64,
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub verification_expires_in: i64,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct AuthAPIRegisterResponse {
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub token_type: Option<String>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub access_token: Option<String>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub session_id: Option<String>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub device_id: Option<String>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_int"
    )]
    pub expires_in: Option<i64>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_int"
    )]
    pub refresh_expires_in: Option<i64>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub refresh_token: Option<String>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_bool"
    )]
    pub verification_required: Option<bool>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub verification_type: Option<String>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub verification_id: Option<String>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub message: Option<String>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_int"
    )]
    pub otp_expires_in: Option<i64>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_int"
    )]
    pub verification_expires_in: Option<i64>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct VerifyOTPRequest {
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub verification_id: String,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub otp: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct ResendOTPResponse {
    #[serde(deserialize_with = "crate::rest::lenient::bool")]
    pub success: bool,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub message: String,
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub otp_expires_in: i64,
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub can_resend_in: i64,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct LoginData {
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub email: String,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub password: String,
    #[serde(
        rename = "turnstileToken",
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub turnstile_token: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Login2FAResponse {
    pub login_ticket: String,
    pub login_ticket_expires_in: i64,
    #[serde(rename = "requires2FA", default, deserialize_with = "crate::rest::lenient::bool")]
    pub requires2_fa: bool,
    #[serde(rename = "userId", default, deserialize_with = "crate::rest::lenient::int")]
    pub user_id: i64,
    #[serde(
        rename = "twoFactorMethod",
        default,
        deserialize_with = "crate::rest::lenient::or_default"
    )]
    pub two_factor_method: Login2FAResponseTwoFactorMethod,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub message: String,
}

/// One of: "app", "email".
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum Login2FAResponseTwoFactorMethod {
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
pub struct AuthAPILoginResponse {
    pub login_ticket: Option<String>,
    pub login_ticket_expires_in: Option<i64>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub token_type: Option<String>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub access_token: Option<String>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub session_id: Option<String>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub device_id: Option<String>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_int"
    )]
    pub expires_in: Option<i64>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_int"
    )]
    pub refresh_expires_in: Option<i64>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub refresh_token: Option<String>,
    #[serde(
        rename = "requires2FA",
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_bool"
    )]
    pub requires2_fa: Option<bool>,
    #[serde(
        rename = "userId",
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_int"
    )]
    pub user_id: Option<i64>,
    #[serde(rename = "twoFactorMethod", default, skip_serializing_if = "Option::is_none")]
    pub two_factor_method: Option<Login2FAResponseTwoFactorMethod>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub message: Option<String>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_bool"
    )]
    pub verification_required: Option<bool>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub verification_type: Option<String>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub verification_id: Option<String>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_int"
    )]
    pub otp_expires_in: Option<i64>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_int"
    )]
    pub verification_expires_in: Option<i64>,
}

/// One of: "app", "email", "backup".
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum AuthAPIComplete2FALoginMethod {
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
pub struct User {
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub id: i64,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub username: String,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub display_name: Option<String>,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub email: String,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub avatar_url: Option<String>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub banner_url: Option<String>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub profile_theme: Option<String>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub name_style: Option<String>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub bio: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pronouns: Option<String>,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub created_at: String,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub role: Option<String>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_bool"
    )]
    pub email_verified: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub auth_provider: Option<UserAuthProvider>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_bool"
    )]
    pub google_linked: Option<bool>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_bool"
    )]
    pub has_password: Option<bool>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_int"
    )]
    pub presence_status: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub custom_status: Option<UserCustomStatus>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub activities: Option<Vec<super::presence::Activity>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub subscription: Option<UserSubscription>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub settings: Option<UserSettings>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_bool"
    )]
    pub apple_linked: Option<bool>,
}

/// One of: "email", "google".
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum UserAuthProvider {
    #[serde(rename = "email")]
    Email,
    #[serde(rename = "google")]
    Google,
    #[serde(rename = "apple")]
    Apple,
    /// A value this client does not know.
    #[default]
    #[serde(other)]
    Other,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct UserCustomStatus {
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub text: String,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub emoji: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct UserSubscription {
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub id: i64,
    #[serde(deserialize_with = "crate::rest::lenient::or_default")]
    pub plan: UserSubscriptionPlan,
    #[serde(deserialize_with = "crate::rest::lenient::or_default")]
    pub status: UserSubscriptionStatus,
    #[serde(deserialize_with = "crate::rest::lenient::or_default")]
    pub source: UserSubscriptionSource,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub current_period_start: String,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub current_period_end: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct UserSubscriptionPlan {
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub id: i64,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub name: String,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub slug: String,
}

/// One of: "active", "cancelled", "expired", "paused", "past_due".
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum UserSubscriptionStatus {
    #[serde(rename = "active")]
    Active,
    #[serde(rename = "cancelled")]
    Cancelled,
    #[serde(rename = "expired")]
    Expired,
    #[serde(rename = "paused")]
    Paused,
    #[serde(rename = "past_due")]
    PastDue,
    /// A value this client does not know.
    #[default]
    #[serde(other)]
    Other,
}

/// One of: "iyzico", "gift".
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum UserSubscriptionSource {
    #[serde(rename = "iyzico")]
    Iyzico,
    #[serde(rename = "gift")]
    Gift,
    /// A value this client does not know.
    #[default]
    #[serde(other)]
    Other,
}

/// Shared settings document returned by auth-service /me.
pub type UserSettings = super::settings_model::UserSettingsPatch;

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct RefreshResponse {
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub session_id: Option<String>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub device_id: Option<String>,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub token_type: String,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub access_token: String,
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub expires_in: i64,
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub refresh_expires_in: i64,
    /// Only native clients get the refresh token in the body (the web client gets a cookie).
    #[serde(deserialize_with = "crate::rest::lenient::opt_string")]
    pub refresh_token: Option<String>,
}

/// `POST /auth/switch-account`: a refresh answer plus the account that is now active (same shape as `/me`).
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct SwitchAccountResponse {
    #[serde(flatten)]
    pub tokens: RefreshResponse,
    pub user: User,
}

/// One entry of `GET /auth/accounts` (`getLinkedAccounts`).
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct LinkedAccount {
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub user_id: String,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub username: String,
    #[serde(deserialize_with = "crate::rest::lenient::opt_string")]
    pub display_name: Option<String>,
    #[serde(deserialize_with = "crate::rest::lenient::opt_string")]
    pub avatar_url: Option<String>,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub email: String,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub session_id: String,
    /// `web`, `mobile` or `desktop`.
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub session_type: String,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub last_activity: String,
    #[serde(deserialize_with = "crate::rest::lenient::bool")]
    pub is_current: bool,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct LinkedAccountsResponse {
    #[serde(deserialize_with = "crate::rest::lenient::or_default")]
    pub accounts: Vec<LinkedAccount>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct ForgotPasswordData {
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub email: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct AuthAPIForgotPasswordResponse {
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub message: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct AuthAPIVerifyResetTokenResponse {
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub message: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct ResetPasswordData {
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub token: String,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub password: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct AuthAPIResetPasswordResponse {
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub message: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct ChangePasswordData {
    #[serde(
        rename = "currentPassword",
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub current_password: Option<String>,
    #[serde(rename = "newPassword", default, deserialize_with = "crate::rest::lenient::string")]
    pub new_password: String,
    #[serde(
        rename = "twoFactorCode",
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub two_factor_code: Option<String>,
    #[serde(
        rename = "googleIdToken",
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub google_id_token: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct ChangePasswordResponse {
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub message: String,
    #[serde(deserialize_with = "crate::rest::lenient::bool")]
    pub success: bool,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct AuthAPIGetMetadataResponse {
    #[serde(deserialize_with = "crate::rest::lenient::or_default")]
    pub metadata: UserMetadata,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct UserMetadata {
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub bio: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pronouns: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub social_links: Option<UserMetadataSocialLinks>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub profile_picture: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct UserMetadataSocialLinks {
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub twitter: Option<String>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub instagram: Option<String>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub linkedin: Option<String>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub github: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct AuthAPIUpdateMetadataResponse {
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub message: String,
    #[serde(deserialize_with = "crate::rest::lenient::or_default")]
    pub metadata: UserMetadata,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct AuthAPIUpdateProfileFormDataData {
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub display_name: Option<String>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub bio: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pronouns: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub avatar_url: Option<ProfileMedia>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub banner_url: Option<ProfileMedia>,
    #[serde(default, skip_serializing_if = "super::settings_model::Patch::is_unset")]
    pub profile_theme: super::settings_model::Patch<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mini_background: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub avatar_effect: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub profile_effect: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(untagged)]
pub enum ProfileMedia {
    File(crate::rest::Upload),
    Text(String),
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct AuthAPIUpdateProfileFormDataResponse {
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub message: String,
    #[serde(deserialize_with = "crate::rest::lenient::or_default")]
    pub user: User,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct AuthAPIUpdateProfileJsonData {
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub display_name: Option<String>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub bio: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pronouns: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct UserPreferences {
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub theme: Option<String>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub language: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub notifications: Option<UserPreferencesNotifications>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct UserPreferencesNotifications {
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_bool"
    )]
    pub email: Option<bool>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_bool"
    )]
    pub push: Option<bool>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct AuthAPIUpdatePreferencesResponse {
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub message: String,
    #[serde(deserialize_with = "crate::rest::lenient::or_default")]
    pub preferences: UserPreferences,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct AuthAPIGetSessionsResponse {
    #[serde(deserialize_with = "crate::rest::lenient::or_default")]
    pub sessions: Vec<Session>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Session {
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub id: String,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub device_id: String,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub ip_address: String,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub user_agent: String,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub session_type: String,
    #[serde(deserialize_with = "crate::rest::lenient::bool")]
    pub is_active: bool,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub created_at: String,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub last_activity: String,
    #[serde(deserialize_with = "crate::rest::lenient::or_default")]
    pub session_data: std::collections::HashMap<String, serde_json::Value>,
    #[serde(deserialize_with = "crate::rest::lenient::or_default")]
    pub security_context: std::collections::HashMap<String, serde_json::Value>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct AuthAPIEndSessionResponse {
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub message: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct AuthAPITestSmtpConnectionResponse {
    #[serde(deserialize_with = "crate::rest::lenient::bool")]
    pub success: bool,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub message: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct AuthAPIPrivacyConsentData {
    #[serde(rename = "consentType", default, deserialize_with = "crate::rest::lenient::string")]
    pub consent_type: String,
    #[serde(deserialize_with = "crate::rest::lenient::bool")]
    pub granted: bool,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub purpose: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct AuthAPIPrivacyConsentResponse {
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub message: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct AuthAPICheckUsernameResponse {
    #[serde(deserialize_with = "crate::rest::lenient::bool")]
    pub available: bool,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub username: String,
    #[serde(deserialize_with = "crate::rest::lenient::or_default")]
    pub suggestions: Vec<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct AuthAPIUpdateUsernameData {
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub username: String,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub password: Option<String>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub google_id_token: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct AuthAPIUpdateUsernameResponse {
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub message: String,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub username: String,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub note: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct AuthAPIUpdateEmailData {
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub new_email: String,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub password: String,
    #[serde(
        rename = "twoFactorCode",
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub two_factor_code: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct AuthAPIUpdateEmailResponse {
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub message: String,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub verification_id: String,
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub expires_in: i64,
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub can_resend_in: i64,
    #[serde(
        rename = "requires2FA",
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_bool"
    )]
    pub requires2_fa: Option<bool>,
    #[serde(rename = "twoFactorMethod", default, skip_serializing_if = "Option::is_none")]
    pub two_factor_method: Option<AuthAPIUpdateEmailResponseTwoFactorMethod>,
}

/// One of: "totp", "email".
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum AuthAPIUpdateEmailResponseTwoFactorMethod {
    #[serde(rename = "totp")]
    Totp,
    #[serde(rename = "email")]
    Email,
    /// A value this client does not know.
    #[default]
    #[serde(other)]
    Other,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct AuthAPIVerifyEmailChangeData {
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub verification_id: String,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub otp: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct AuthAPIVerifyEmailChangeResponse {
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub message: String,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub email: String,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub note: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct AuthAPISendEmailVerificationResponse {
    #[serde(deserialize_with = "crate::rest::lenient::bool")]
    pub success: bool,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub message: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct AuthAPIVerifyEmailResponse {
    #[serde(deserialize_with = "crate::rest::lenient::bool")]
    pub success: bool,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub message: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct AuthAPIBlockUserResponse {
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub message: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct BlockedUsersResponse {
    #[serde(deserialize_with = "crate::rest::lenient::or_default")]
    pub data: Vec<BlockedUserItem>,
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub page: i64,
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub per_page: i64,
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub total: i64,
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub total_pages: i64,
    #[serde(deserialize_with = "crate::rest::lenient::bool")]
    pub has_next: bool,
    #[serde(deserialize_with = "crate::rest::lenient::bool")]
    pub has_prev: bool,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct BlockedUserItem {
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub blocked_user_id: String,
    #[serde(deserialize_with = "crate::rest::lenient::or_default")]
    pub blocked_user_metadata: BlockedUserMetadata,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub created_at: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct BlockedUserMetadata {
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub id: String,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub username: String,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub display_name: String,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub avatar_url: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct AuthAPIUnblockUserResponse {
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub message: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct GoogleLoginResponse {
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub token_type: String,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub access_token: String,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub session_id: String,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub device_id: String,
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub expires_in: i64,
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub refresh_expires_in: i64,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub refresh_token: Option<String>,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub action: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct GoogleRegisterResponse {
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub token_type: String,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub access_token: String,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub session_id: String,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub device_id: String,
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub expires_in: i64,
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub refresh_expires_in: i64,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub refresh_token: Option<String>,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub action: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct GoogleBirthDateRequiredResponse {
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub action: String,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub message: String,
    #[serde(deserialize_with = "crate::rest::lenient::bool")]
    pub id_token_valid: bool,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct GoogleLinkRequiredResponse {
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub action: String,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub message: String,
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub user_id: i64,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub google_id: String,
    #[serde(deserialize_with = "crate::rest::lenient::bool")]
    pub has_password: bool,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct GoogleAuthResponseVariant {
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub token_type: Option<String>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub access_token: Option<String>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub session_id: Option<String>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub device_id: Option<String>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_int"
    )]
    pub expires_in: Option<i64>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_int"
    )]
    pub refresh_expires_in: Option<i64>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub refresh_token: Option<String>,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub action: String,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub message: Option<String>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_bool"
    )]
    pub id_token_valid: Option<bool>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_int"
    )]
    pub user_id: Option<i64>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub google_id: Option<String>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_bool"
    )]
    pub has_password: Option<bool>,
}

pub type GoogleAuthResponse = GoogleAuthResponseVariant;

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct GoogleLinkConfirmRequest {
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub user_id: i64,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub id_token: String,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub password: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct GoogleLinkedResponse {
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub token_type: String,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub access_token: String,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub session_id: String,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub device_id: String,
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub expires_in: i64,
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub refresh_expires_in: i64,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub refresh_token: Option<String>,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub action: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct AuthAPIGoogleUnlinkResponse {
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub message: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct MarketingAPISubscribeData {
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub email: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct MarketingAPISubscribeResponse {
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub message: String,
}

/// `POST /api/v1/auth/register`
pub fn register(api: &AppApi, data: &RegisterData) -> Result<AuthAPIRegisterResponse, ApiError> {
    let mut args = serde_json::Map::new();
    args.insert("data".into(), to_json(&data));
    let response = api.execute_args_body("auth.AuthAPI.register#1", &Value::Object(args), Target::Gateway, None)?;
    response.json()
}

/// `POST /api/v1/auth/verify/otp`
pub fn verify_otp(api: &AppApi, data: &VerifyOTPRequest) -> Result<AuthResponse, ApiError> {
    let mut args = serde_json::Map::new();
    args.insert("data".into(), to_json(&data));
    let response = api.execute_args_body("auth.AuthAPI.verifyOTP#1", &Value::Object(args), Target::Gateway, None)?;
    response.json()
}

/// `POST /api/v1/auth/verify/resend`
pub fn resend_otp(api: &AppApi, verification_id: &str) -> Result<ResendOTPResponse, ApiError> {
    let mut args = serde_json::Map::new();
    args.insert("verificationId".into(), to_json(&verification_id));
    let response = api.execute_args_body("auth.AuthAPI.resendOTP#1", &Value::Object(args), Target::Gateway, None)?;
    response.json()
}

/// `POST /api/v1/auth/login`
pub fn login(api: &AppApi, data: &LoginData) -> Result<AuthAPILoginResponse, ApiError> {
    let mut args = serde_json::Map::new();
    args.insert("data".into(), to_json(&data));
    let response = api.execute_args_body("auth.AuthAPI.login#1", &Value::Object(args), Target::Gateway, None)?;
    response.json()
}

/// `POST /api/v1/auth/2fa/verify-login`
pub fn complete_two_fa_login(
    api: &AppApi,
    user_id: i64,
    code: &str,
    method: &AuthAPIComplete2FALoginMethod,
    login_ticket: &str,
) -> Result<AuthResponse, ApiError> {
    api.execute_args_body(
        "auth.AuthAPI.complete2FALogin#1",
        &serde_json::json!({"userId": user_id, "code": code, "method": method, "loginTicket": login_ticket}),
        Target::Gateway,
        None,
    )?
    .json()
}

/// `POST /api/v1/auth/2fa/verify-login`
pub fn verify_two_fa_login(api: &AppApi, user_id: i64, code: &str, login_ticket: &str) -> Result<AuthResponse, ApiError> {
    api.execute_args_body(
        "auth.AuthAPI.verify2FALogin#1",
        &serde_json::json!({"userId": user_id, "code": code, "loginTicket": login_ticket}),
        Target::Gateway,
        None,
    )?
    .json()
}

/// `GET /api/v1/auth/me`
pub fn get_me(api: &AppApi, retry_count: Option<i64>, access_token: Option<&str>) -> Result<User, ApiError> {
    let mut args = serde_json::Map::new();
    if let Some(value) = retry_count {
        args.insert("retryCount".into(), to_json(&value));
    }
    if let Some(value) = access_token {
        args.insert("accessToken".into(), to_json(&value));
    }
    let response = api.execute_args_body("auth.AuthAPI.getMe#1", &Value::Object(args), Target::Gateway, None)?;
    response.json()
}

/// `POST /api/v1/auth/refresh`
pub fn refresh_token(api: &AppApi, refresh_token: &str) -> Result<RefreshResponse, ApiError> {
    let mut args = serde_json::Map::new();
    args.insert("refreshToken".into(), to_json(&refresh_token));
    let response = api.execute_args_body(
        "auth.AuthAPI.refreshToken#1",
        &Value::Object(args),
        Target::Gateway,
        None,
    )?;
    response.json()
}

/// `POST /api/v1/auth/logout`
pub fn logout(api: &AppApi, refresh_token: &str) -> Result<(), ApiError> {
    let mut args = serde_json::Map::new();
    args.insert("refreshToken".into(), to_json(&refresh_token));
    let response = api.execute_args_body("auth.AuthAPI.logout#1", &Value::Object(args), Target::Gateway, None)?;
    response.json::<serde_json::Value>().map(|_| ())
}

/// `POST /api/v1/auth/forgot-password`
pub fn forgot_password(api: &AppApi, data: &ForgotPasswordData) -> Result<AuthAPIForgotPasswordResponse, ApiError> {
    let mut args = serde_json::Map::new();
    args.insert("data".into(), to_json(&data));
    let response = api.execute_args_body(
        "auth.AuthAPI.forgotPassword#1",
        &Value::Object(args),
        Target::Gateway,
        None,
    )?;
    response.json()
}

/// `GET /api/v1/auth/reset-password?token={token}`
pub fn verify_reset_token(api: &AppApi, token: &str) -> Result<AuthAPIVerifyResetTokenResponse, ApiError> {
    let mut args = serde_json::Map::new();
    args.insert("token".into(), to_json(&token));
    let response = api.execute_args_body(
        "auth.AuthAPI.verifyResetToken#1",
        &Value::Object(args),
        Target::Gateway,
        None,
    )?;
    response.json()
}

/// `POST /api/v1/auth/reset-password`
pub fn reset_password(api: &AppApi, data: &ResetPasswordData) -> Result<AuthAPIResetPasswordResponse, ApiError> {
    let mut args = serde_json::Map::new();
    args.insert("data".into(), to_json(&data));
    let response = api.execute_args_body(
        "auth.AuthAPI.resetPassword#1",
        &Value::Object(args),
        Target::Gateway,
        None,
    )?;
    response.json()
}

/// `POST /api/v1/auth/change-password`
pub fn change_password(api: &AppApi, data: &ChangePasswordData) -> Result<ChangePasswordResponse, ApiError> {
    let mut args = serde_json::Map::new();
    args.insert("data".into(), to_json(&data));
    let response = api.execute_args_body(
        "auth.AuthAPI.changePassword#1",
        &Value::Object(args),
        Target::Gateway,
        None,
    )?;
    response.json()
}

/// `GET /api/v1/auth/me/metadata`
pub fn get_metadata(api: &AppApi) -> Result<AuthAPIGetMetadataResponse, ApiError> {
    let mut args = serde_json::Map::new();
    let response = api.execute_args_body(
        "auth.AuthAPI.getMetadata#1",
        &Value::Object(args),
        Target::Gateway,
        None,
    )?;
    response.json()
}

/// `PATCH /api/v1/auth/me/metadata`
pub fn update_metadata(api: &AppApi, metadata: &UserMetadata) -> Result<AuthAPIUpdateMetadataResponse, ApiError> {
    let mut args = serde_json::Map::new();
    args.insert("metadata".into(), to_json(&metadata));
    let response = api.execute_args_body(
        "auth.AuthAPI.updateMetadata#1",
        &Value::Object(args),
        Target::Gateway,
        None,
    )?;
    response.json()
}

/// `PATCH /api/v1/auth/me/profile`
pub fn update_profile_form_data(
    api: &AppApi,
    data: &AuthAPIUpdateProfileFormDataData,
) -> Result<crate::rest::user::UpdateProfileResponse, ApiError> {
    let mut form = crate::rest::Multipart::new()
        .optional_text("display_name", data.display_name.as_ref())
        .optional_text("bio", data.bio.as_ref())
        .optional_text("pronouns", data.pronouns.as_ref())
        .optional_text("mini_background", data.mini_background.as_ref())
        .optional_text("avatar_effect", data.avatar_effect.as_ref())
        .optional_text("profile_effect", data.profile_effect.as_ref());
    match &data.avatar_url {
        Some(ProfileMedia::File(file)) => form = form.file("avatar_url", file.clone()),
        Some(ProfileMedia::Text(value)) if value.is_empty() => form = form.text("avatar_url", ""),
        _ => {}
    }
    match &data.banner_url {
        Some(ProfileMedia::File(file)) => form = form.file("banner_url", file.clone()),
        Some(ProfileMedia::Text(value)) => form = form.text("banner_url", value),
        _ => {}
    }
    if let super::settings_model::Patch::Set(value) = &data.profile_theme {
        form = form.text("profile_theme", value.as_deref().unwrap_or_default());
    }
    let mut args = serde_json::Map::new();
    args.insert("data".into(), to_json(&data));
    let response = api.execute_args_body(
        "auth.AuthAPI.updateProfileFormData#1",
        &Value::Object(args),
        Target::Gateway,
        Some(form.body()),
    )?;
    response.json()
}

/// `PATCH /api/v1/auth/me/profile`
pub fn update_profile_json(
    api: &AppApi,
    data: &AuthAPIUpdateProfileJsonData,
) -> Result<crate::rest::user::UpdateProfileResponse, ApiError> {
    let mut args = serde_json::Map::new();
    args.insert("data".into(), to_json(&data));
    let response = api.execute_args_body(
        "auth.AuthAPI.updateProfileJson#1",
        &Value::Object(args),
        Target::Gateway,
        None,
    )?;
    response.json()
}

/// `PATCH /api/v1/auth/me/preferences`
pub fn update_preferences(
    api: &AppApi,
    preferences: &UserPreferences,
) -> Result<AuthAPIUpdatePreferencesResponse, ApiError> {
    let mut args = serde_json::Map::new();
    args.insert("preferences".into(), to_json(&preferences));
    let response = api.execute_args_body(
        "auth.AuthAPI.updatePreferences#1",
        &Value::Object(args),
        Target::Gateway,
        None,
    )?;
    response.json()
}

/// `GET /api/v1/auth/sessions`
pub fn get_sessions(api: &AppApi) -> Result<AuthAPIGetSessionsResponse, ApiError> {
    let mut args = serde_json::Map::new();
    let response = api.execute_args_body(
        "auth.AuthAPI.getSessions#1",
        &Value::Object(args),
        Target::Gateway,
        None,
    )?;
    response.json()
}

/// `DELETE /api/v1/auth/sessions/{sessionId}`
pub fn end_session(api: &AppApi, session_id: &str) -> Result<AuthAPIEndSessionResponse, ApiError> {
    let mut args = serde_json::Map::new();
    args.insert("sessionId".into(), to_json(&session_id));
    let response = api.execute_args_body("auth.AuthAPI.endSession#1", &Value::Object(args), Target::Gateway, None)?;
    response.json()
}

/// `POST /api/v1/auth/smtp/test`
pub fn test_smtp_connection(api: &AppApi) -> Result<AuthAPITestSmtpConnectionResponse, ApiError> {
    let mut args = serde_json::Map::new();
    let response = api.execute_args_body(
        "auth.AuthAPI.testSmtpConnection#1",
        &Value::Object(args),
        Target::Gateway,
        None,
    )?;
    response.json()
}

/// `PUT /api/v1/auth/privacy/consent`
pub fn privacy_consent(api: &AppApi, data: &AuthAPIPrivacyConsentData) -> Result<PrivacyConsentSaved, ApiError> {
    let mut args = serde_json::Map::new();
    args.insert("data".into(), to_json(&data));
    let response = api.execute_args_body(
        "auth.AuthAPI.privacyConsent#1",
        &Value::Object(args),
        Target::Gateway,
        None,
    )?;
    response.json()
}

/// `GET /api/v1/auth/check-username?username={username}`
pub fn check_username(api: &AppApi, username: &str) -> Result<AuthAPICheckUsernameResponse, ApiError> {
    let mut args = serde_json::Map::new();
    args.insert("username".into(), to_json(&username));
    let response = api.execute_args_body(
        "auth.AuthAPI.checkUsername#1",
        &Value::Object(args),
        Target::Gateway,
        None,
    )?;
    response.json()
}

/// `PATCH /api/v1/auth/me/username`
pub fn update_username(
    api: &AppApi,
    data: &AuthAPIUpdateUsernameData,
) -> Result<AuthAPIUpdateUsernameResponse, ApiError> {
    let mut args = serde_json::Map::new();
    args.insert("data".into(), to_json(&data));
    let response = api.execute_args_body(
        "auth.AuthAPI.updateUsername#1",
        &Value::Object(args),
        Target::Gateway,
        None,
    )?;
    response.json()
}

/// `PATCH /api/v1/auth/me/email`
pub fn update_email(api: &AppApi, data: &AuthAPIUpdateEmailData) -> Result<AuthAPIUpdateEmailResponse, ApiError> {
    let mut args = serde_json::Map::new();
    args.insert("data".into(), to_json(&data));
    let response = api.execute_args_body(
        "auth.AuthAPI.updateEmail#1",
        &Value::Object(args),
        Target::Gateway,
        None,
    )?;
    response.json()
}

/// `POST /api/v1/auth/me/email/verify`
pub fn verify_email_change(
    api: &AppApi,
    data: &AuthAPIVerifyEmailChangeData,
) -> Result<AuthAPIVerifyEmailChangeResponse, ApiError> {
    let mut args = serde_json::Map::new();
    args.insert("data".into(), to_json(&data));
    let response = api.execute_args_body(
        "auth.AuthAPI.verifyEmailChange#1",
        &Value::Object(args),
        Target::Gateway,
        None,
    )?;
    response.json()
}

/// `POST /api/v1/auth/email/send-verification`
pub fn send_email_verification(api: &AppApi) -> Result<AuthAPISendEmailVerificationResponse, ApiError> {
    let mut args = serde_json::Map::new();
    let response = api.execute_args_body(
        "auth.AuthAPI.sendEmailVerification#1",
        &Value::Object(args),
        Target::Gateway,
        None,
    )?;
    response.json()
}

/// `GET /api/v1/auth/email/verify?token={token}`
pub fn verify_email(api: &AppApi, token: &str) -> Result<AuthAPIVerifyEmailResponse, ApiError> {
    let mut args = serde_json::Map::new();
    args.insert("token".into(), to_json(&token));
    let response = api.execute_args_body(
        "auth.AuthAPI.verifyEmail#1",
        &Value::Object(args),
        Target::Gateway,
        None,
    )?;
    response.json()
}

/// `POST /api/v1/auth/blocks`
pub fn block_user(api: &AppApi, user_id: i64) -> Result<BlockResult, ApiError> {
    let mut args = serde_json::Map::new();
    args.insert("userId".into(), to_json(&user_id));
    let response = api.execute_args_body("auth.AuthAPI.blockUser#1", &Value::Object(args), Target::Gateway, None)?;
    response.json()
}

/// `GET /api/v1/auth/blocks`
pub fn get_blocked_users(
    api: &AppApi,
    page: Option<i64>,
    per_page: Option<i64>,
) -> Result<BlockedUsersResponse, ApiError> {
    let mut args = serde_json::Map::new();
    if let Some(value) = page {
        args.insert("page".into(), to_json(&value));
    }
    if let Some(value) = per_page {
        args.insert("perPage".into(), to_json(&value));
    }
    let response = api.execute_args_body(
        "auth.AuthAPI.getBlockedUsers#1",
        &Value::Object(args),
        Target::Gateway,
        None,
    )?;
    response.json()
}

/// `DELETE /api/v1/auth/blocks/{userId}`
pub fn unblock_user(api: &AppApi, user_id: i64) -> Result<BlockResult, ApiError> {
    let mut args = serde_json::Map::new();
    args.insert("userId".into(), to_json(&user_id));
    let response = api.execute_args_body(
        "auth.AuthAPI.unblockUser#1",
        &Value::Object(args),
        Target::Gateway,
        None,
    )?;
    response.json()
}

/// `POST /api/v1/auth/google`
pub fn google_auth(
    api: &AppApi,
    id_token: &str,
    birth_date: Option<&str>,
    turnstile_token: Option<&str>,
    referral_code: Option<&str>,
) -> Result<GoogleAuthResponseVariant, ApiError> {
    let mut args = serde_json::Map::new();
    args.insert("idToken".into(), to_json(&id_token));
    if let Some(value) = birth_date {
        args.insert("birthDate".into(), to_json(&value));
    }
    if let Some(value) = turnstile_token {
        args.insert("turnstileToken".into(), to_json(&value));
    }
    if let Some(value) = referral_code {
        args.insert("referralCode".into(), to_json(&value));
    }
    let response = api.execute_args_body("auth.AuthAPI.googleAuth#1", &Value::Object(args), Target::Gateway, None)?;
    response.json()
}

/// `POST /api/v1/auth/google/link-confirm`
pub fn google_link_confirm(api: &AppApi, data: &GoogleLinkConfirmRequest) -> Result<GoogleLinkedResponse, ApiError> {
    let mut args = serde_json::Map::new();
    args.insert("data".into(), to_json(&data));
    let response = api.execute_args_body(
        "auth.AuthAPI.googleLinkConfirm#1",
        &Value::Object(args),
        Target::Gateway,
        None,
    )?;
    response.json()
}

/// `POST /api/v1/auth/google/link`
pub fn google_link(api: &AppApi, id_token: &str, password: &str) -> Result<GoogleLinkedResponse, ApiError> {
    let mut args = serde_json::Map::new();
    args.insert("idToken".into(), to_json(&id_token));
    args.insert("password".into(), to_json(&password));
    let response = api.execute_args_body("auth.AuthAPI.googleLink#1", &Value::Object(args), Target::Gateway, None)?;
    response.json()
}

/// `DELETE /api/v1/auth/google/link`
pub fn google_unlink(api: &AppApi) -> Result<AuthAPIGoogleUnlinkResponse, ApiError> {
    let mut args = serde_json::Map::new();
    let response = api.execute_args_body(
        "auth.AuthAPI.googleUnlink#1",
        &Value::Object(args),
        Target::Gateway,
        None,
    )?;
    response.json()
}

/// `POST /api/v1/marketing/subscribe`
pub fn subscribe(api: &AppApi, data: &MarketingAPISubscribeData) -> Result<MarketingAPISubscribeResponse, ApiError> {
    let mut args = serde_json::Map::new();
    args.insert("data".into(), to_json(&data));
    let response = api.execute_args_body(
        "auth.MarketingAPI.subscribe#1",
        &Value::Object(args),
        Target::Gateway,
        None,
    )?;
    response.json()
}

/// `block.controller.js blockUser / unblockUser`.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct BlockResult {
    #[serde(deserialize_with = "crate::rest::lenient::bool")]
    pub success: bool,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub message: String,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub blocked_user_id: String,
}

/// gdpr.service updateUserConsent
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct ConsentRecord {
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub user_id: i64,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub consent_type: String,
    #[serde(deserialize_with = "crate::rest::lenient::bool")]
    pub granted: bool,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub purpose: Option<String>,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub timestamp: String,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub ip_address: Option<String>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub user_agent: Option<String>,
}

/// privacy.controller.js updateConsent
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct PrivacyConsentSaved {
    #[serde(deserialize_with = "crate::rest::lenient::bool")]
    pub success: bool,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub message: String,
    #[serde(deserialize_with = "crate::rest::lenient::or_default")]
    pub consent: ConsentRecord,
}


