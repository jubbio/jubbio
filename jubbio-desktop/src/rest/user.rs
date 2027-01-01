use crate::app_api::react::Target;
use crate::app_api::{ApiError, AppApi};
use crate::rest::{flatten, to_json};
use serde::{Deserialize, Serialize};
use serde_json::Value;

/// `user.controller.js updateUserProfile`: `sendSuccess('PROFILE_UPDATED', { user })`.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct UpdateProfileResponse {
    #[serde(deserialize_with = "crate::rest::lenient::bool")]
    pub success: bool,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub message: String,
    pub user: UpdatedProfileUser,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct UpdatedProfileUser {
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub id: String,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub username: String,
    #[serde(deserialize_with = "crate::rest::lenient::opt_string")]
    pub display_name: Option<String>,
    #[serde(deserialize_with = "crate::rest::lenient::opt_string")]
    pub email: Option<String>,
    #[serde(deserialize_with = "crate::rest::lenient::opt_string")]
    pub avatar_url: Option<String>,
    #[serde(deserialize_with = "crate::rest::lenient::opt_string")]
    pub banner_url: Option<String>,
    #[serde(deserialize_with = "crate::rest::lenient::opt_string")]
    pub bio: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pronouns: Option<String>,
    /// auth-service migration 20260707130000: nullable varchar(100).
    pub profile_theme: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mini_background: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub avatar_effect: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub profile_effect: Option<String>,
}

/// `privacy.controller.js exportUserData`: the whole export file. Its sections are the user's own data
/// tables and vary with what the account has, so they stay keyed JSON.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct PrivacyExport(pub serde_json::Map<String, serde_json::Value>);

/// `user.controller.js updatePresenceStatus`.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct PresenceStatusResponse {
    #[serde(deserialize_with = "crate::rest::lenient::bool")]
    pub success: bool,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub message: String,
    /// 1 online, 2 dnd, 3 idle, 4 invisible
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub presence_status: i64,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub status_name: String,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub updated_at: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct CustomStatusValue {
    #[serde(deserialize_with = "crate::rest::lenient::opt_string")]
    pub text: Option<String>,
    #[serde(deserialize_with = "crate::rest::lenient::opt_string")]
    pub emoji: Option<String>,
}

/// `user.controller.js updateCustomStatus`.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct CustomStatusResponse {
    #[serde(deserialize_with = "crate::rest::lenient::bool")]
    pub success: bool,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub message: String,
    pub custom_status: CustomStatusValue,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub updated_at: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct UserProfileData {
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
    pub username: Option<String>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub email: Option<String>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub bio: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pronouns: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub avatar: Option<crate::rest::Upload>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub banner: Option<crate::rest::Upload>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_bool"
    )]
    pub avatar_removed: Option<bool>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_bool"
    )]
    pub banner_removed: Option<bool>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct UpdateUserProfileJsonData {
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
pub struct PrivacyDashboardResponse {
    #[serde(
        rename = "accountCreated",
        default,
        deserialize_with = "crate::rest::lenient::string"
    )]
    pub account_created: String,
    #[serde(
        rename = "passwordLastChanged",
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub password_last_changed: Option<String>,
    #[serde(
        rename = "privacySettings",
        default,
        deserialize_with = "crate::rest::lenient::or_default"
    )]
    pub privacy_settings: PrivacyDashboardResponsePrivacySettings,
    #[serde(
        rename = "consentHistory",
        default,
        deserialize_with = "crate::rest::lenient::or_default"
    )]
    pub consent_history: Vec<PrivacyDashboardResponseConsentHistory>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct PrivacyDashboardResponsePrivacySettings {
    #[serde(
        rename = "allowDirectMessages",
        default,
        deserialize_with = "crate::rest::lenient::or_default"
    )]
    pub allow_direct_messages: PrivacyDashboardResponsePrivacySettingsAllowDirectMessages,
    #[serde(
        rename = "analyticsEnabled",
        default,
        deserialize_with = "crate::rest::lenient::bool"
    )]
    pub analytics_enabled: bool,
    #[serde(
        rename = "marketingEnabled",
        default,
        deserialize_with = "crate::rest::lenient::bool"
    )]
    pub marketing_enabled: bool,
    #[serde(
        rename = "twoFactorEnabled",
        default,
        deserialize_with = "crate::rest::lenient::bool"
    )]
    pub two_factor_enabled: bool,
    #[serde(rename = "twoFactorType", default, skip_serializing_if = "Option::is_none")]
    pub two_factor_type: Option<PrivacyDashboardResponsePrivacySettingsTwoFactorType>,
}

/// One of: "all", "friends", "none".
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum PrivacyDashboardResponsePrivacySettingsAllowDirectMessages {
    #[serde(rename = "all")]
    All,
    #[serde(rename = "friends")]
    Friends,
    #[serde(rename = "none")]
    None,
    /// A value this client does not know.
    #[default]
    #[serde(other)]
    Other,
}

/// One of: "app", "email".
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum PrivacyDashboardResponsePrivacySettingsTwoFactorType {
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
pub struct PrivacyDashboardResponseConsentHistory {
    #[serde(rename = "consentType", default, deserialize_with = "crate::rest::lenient::string")]
    pub consent_type: String,
    #[serde(deserialize_with = "crate::rest::lenient::bool")]
    pub granted: bool,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub purpose: String,
    #[serde(rename = "updatedAt", default, deserialize_with = "crate::rest::lenient::string")]
    pub updated_at: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct UpdatePrivacySettingsRequest {
    #[serde(
        rename = "privacySettings",
        default,
        deserialize_with = "crate::rest::lenient::or_default"
    )]
    pub privacy_settings: UpdatePrivacySettingsRequestPrivacySettings,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct UpdatePrivacySettingsRequestPrivacySettings {
    #[serde(deserialize_with = "crate::rest::lenient::or_default")]
    pub allow_direct_messages: UpdatePrivacySettingsRequestPrivacySettingsAllowDirectMessages,
    #[serde(deserialize_with = "crate::rest::lenient::bool")]
    pub analytics_enabled: bool,
    #[serde(deserialize_with = "crate::rest::lenient::bool")]
    pub marketing_enabled: bool,
}

/// One of: "all", "friends", "none".
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum UpdatePrivacySettingsRequestPrivacySettingsAllowDirectMessages {
    #[serde(rename = "all")]
    All,
    #[serde(rename = "friends")]
    Friends,
    #[serde(rename = "none")]
    None,
    /// A value this client does not know.
    #[default]
    #[serde(other)]
    Other,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct UpdatePrivacySettingsResponse {
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub message: String,
    #[serde(
        rename = "privacySettings",
        default,
        deserialize_with = "crate::rest::lenient::or_default"
    )]
    pub privacy_settings: UpdatePrivacySettingsResponsePrivacySettings,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct UpdatePrivacySettingsResponsePrivacySettings {
    #[serde(
        rename = "allowDirectMessages",
        default,
        deserialize_with = "crate::rest::lenient::or_default"
    )]
    pub allow_direct_messages: UpdatePrivacySettingsResponsePrivacySettingsAllowDirectMessages,
    #[serde(
        rename = "analyticsEnabled",
        default,
        deserialize_with = "crate::rest::lenient::bool"
    )]
    pub analytics_enabled: bool,
    #[serde(
        rename = "marketingEnabled",
        default,
        deserialize_with = "crate::rest::lenient::bool"
    )]
    pub marketing_enabled: bool,
}

/// One of: "all", "friends", "none".
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum UpdatePrivacySettingsResponsePrivacySettingsAllowDirectMessages {
    #[serde(rename = "all")]
    All,
    #[serde(rename = "friends")]
    Friends,
    #[serde(rename = "none")]
    None,
    /// A value this client does not know.
    #[default]
    #[serde(other)]
    Other,
}

/// `PATCH /api/v1/auth/me/profile`
pub fn update_user_profile(api: &AppApi, data: &UserProfileData) -> Result<UpdateProfileResponse, ApiError> {
    let form = crate::rest::Multipart::new()
        .optional_text("display_name", data.display_name.as_ref())
        .optional_text("username", data.username.as_ref())
        .optional_text("email", data.email.as_ref())
        .optional_text("bio", data.bio.as_ref())
        .optional_text("pronouns", data.pronouns.as_ref())
        .optional_file("avatar", data.avatar.as_ref())
        .optional_file("banner", data.banner.as_ref())
        .optional_text(
            "avatar_url",
            (data.avatar.is_none() && data.avatar_removed == Some(true)).then_some(""),
        )
        .optional_text(
            "banner_url",
            (data.banner.is_none() && data.banner_removed == Some(true)).then_some(""),
        );
    let mut args = serde_json::Map::new();
    args.insert("data".into(), to_json(&data));
    let response = api.execute_args_body(
        "user.updateUserProfile#1",
        &Value::Object(args),
        Target::Gateway,
        Some(form.body()),
    )?;
    response.json()
}

/// `PATCH /api/v1/auth/me/profile`
pub fn update_user_profile_json(
    api: &AppApi,
    data: &UpdateUserProfileJsonData,
) -> Result<UpdateProfileResponse, ApiError> {
    let mut args = serde_json::Map::new();
    args.insert("data".into(), to_json(&data));
    let response = api.execute_args_body(
        "user.updateUserProfileJson#1",
        &Value::Object(args),
        Target::Gateway,
        None,
    )?;
    response.json()
}

/// `GET /api/v1/auth/privacy-settings`
pub fn get_privacy_settings(api: &AppApi) -> Result<PrivacyDashboardResponse, ApiError> {
    let mut args = serde_json::Map::new();
    let response = api.execute_args_body("user.getPrivacySettings#1", &Value::Object(args), Target::Gateway, None)?;
    response.json()
}

/// `PATCH /api/v1/auth/privacy-settings`
pub fn update_privacy_settings(
    api: &AppApi,
    data: &UpdatePrivacySettingsRequest,
) -> Result<UpdatePrivacySettingsResponse, ApiError> {
    let mut args = serde_json::Map::new();
    args.insert("data".into(), to_json(&data));
    let response = api.execute_args_body(
        "user.updatePrivacySettings#1",
        &Value::Object(args),
        Target::Gateway,
        None,
    )?;
    response.json()
}

/// `GET /api/v1/auth/privacy/export`
pub fn export_privacy_data(api: &AppApi) -> Result<PrivacyExport, ApiError> {
    let mut args = serde_json::Map::new();
    let response = api.execute_args_body("user.exportPrivacyData#1", &Value::Object(args), Target::Gateway, None)?;
    response.json()
}

/// `PATCH /api/v1/auth/me/presence-status`
pub fn update_presence_status(api: &AppApi, status: i64) -> Result<PresenceStatusResponse, ApiError> {
    let mut args = serde_json::Map::new();
    args.insert("status".into(), to_json(&status));
    let response = api.execute_args_body(
        "user.updatePresenceStatus#1",
        &Value::Object(args),
        Target::Gateway,
        None,
    )?;
    response.json()
}

/// `PATCH /api/v1/auth/me/custom-status`
pub fn set_custom_status(api: &AppApi, text: &str, emoji: &str) -> Result<CustomStatusResponse, ApiError> {
    let mut args = serde_json::Map::new();
    args.insert("text".into(), to_json(&text));
    args.insert("emoji".into(), to_json(&emoji));
    let response = api.execute_args_body("user.setCustomStatus#1", &Value::Object(args), Target::Gateway, None)?;
    response.json()
}

/// `DELETE /api/v1/auth/me/custom-status`
pub fn clear_custom_status(api: &AppApi) -> Result<crate::rest::Ack, ApiError> {
    let mut args = serde_json::Map::new();
    let response = api.execute_args_body("user.clearCustomStatus#1", &Value::Object(args), Target::Gateway, None)?;
    response.json()
}
