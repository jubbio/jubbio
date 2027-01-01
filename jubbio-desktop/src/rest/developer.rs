use crate::app_api::react::Target;
use crate::app_api::{ApiError, AppApi};
use crate::rest::{flatten, to_json};
use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct GetApplicationsResponse {
    #[serde(deserialize_with = "crate::rest::lenient::or_default")]
    pub applications: Vec<ApplicationListItem>,
    #[serde(deserialize_with = "crate::rest::lenient::or_default")]
    pub pagination: PaginationResponse,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct ApplicationListItem {
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub id: String,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub name: String,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub avatar_url: Option<String>,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub created_at: String,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_bool"
    )]
    pub gui_enabled: Option<bool>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct PaginationResponse {
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub total: i64,
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub limit: i64,
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub current_page: i64,
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub total_pages: i64,
    #[serde(deserialize_with = "crate::rest::lenient::bool")]
    pub has_next: bool,
    #[serde(deserialize_with = "crate::rest::lenient::bool")]
    pub has_prev: bool,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct ApplicationResponse {
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub bot_user_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub listing_test_instructions: Option<StoreReviewInstructions>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub store_hidden_at: Option<String>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub store_last_healthy_at: Option<String>,
    #[serde(deserialize_with = "crate::rest::lenient::bool")]
    pub gui_enabled: bool,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub id: String,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub name: String,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub description: String,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub avatar_url: Option<String>,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub client_id: String,
    #[serde(deserialize_with = "crate::rest::lenient::or_default")]
    pub redirect_uris: Vec<String>,
    #[serde(deserialize_with = "crate::rest::lenient::bool")]
    pub is_public: bool,
    #[serde(deserialize_with = "crate::rest::lenient::bool")]
    pub is_active: bool,
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub token_version: i64,
    #[serde(deserialize_with = "crate::rest::lenient::bool")]
    pub bot_public: bool,
    #[serde(deserialize_with = "crate::rest::lenient::bool")]
    pub bot_require_code_grant: bool,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub verify_key: String,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub interactions_endpoint_url: Option<String>,
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub flags: i64,
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub privileged_intents_flags: i64,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub terms_of_service_url: Option<String>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub privacy_policy_url: Option<String>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub custom_install_url: Option<String>,
    #[serde(deserialize_with = "crate::rest::lenient::or_default")]
    pub install_params: std::collections::HashMap<String, serde_json::Value>,
    #[serde(deserialize_with = "crate::rest::lenient::or_default")]
    pub tags: Vec<String>,
    #[serde(deserialize_with = "crate::rest::lenient::or_default")]
    pub metadata: std::collections::HashMap<String, serde_json::Value>,
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub guild_count: i64,
    #[serde(deserialize_with = "crate::rest::lenient::or_default")]
    pub listing_status: ApplicationResponseListingStatus,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub listing_submitted_at: Option<String>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub listing_reviewed_at: Option<String>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub listing_rejection_reason: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub listing_review_thread: Option<Vec<ApplicationResponseListingReviewThread>>,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub created_at: String,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub updated_at: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct StoreReviewInstructions {
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub server_invite: String,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub steps: String,
}

/// One of: "none", "pending", "info_requested", "approved", "rejected".
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum ApplicationResponseListingStatus {
    #[serde(rename = "none")]
    None,
    #[serde(rename = "pending")]
    Pending,
    #[serde(rename = "info_requested")]
    InfoRequested,
    #[serde(rename = "approved")]
    Approved,
    #[serde(rename = "rejected")]
    Rejected,
    /// A value this client does not know.
    #[default]
    #[serde(other)]
    Other,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct ApplicationResponseListingReviewThread {
    #[serde(deserialize_with = "crate::rest::lenient::or_default")]
    pub from: ApplicationResponseListingReviewThreadFrom,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub message: String,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub at: String,
}

/// One of: "admin", "developer".
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum ApplicationResponseListingReviewThreadFrom {
    #[serde(rename = "admin")]
    Admin,
    #[serde(rename = "developer")]
    Developer,
    /// A value this client does not know.
    #[default]
    #[serde(other)]
    Other,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct UpdateApplicationPayload {
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub name: Option<String>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub description: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tags: Option<Vec<String>>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub terms_of_service_url: Option<String>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub privacy_policy_url: Option<String>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_bool"
    )]
    pub is_public: Option<bool>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_bool"
    )]
    pub is_active: Option<bool>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_bool"
    )]
    pub delete_icon: Option<bool>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct UpdateApplicationResponse {
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub message: String,
    #[serde(deserialize_with = "crate::rest::lenient::or_default")]
    pub application: ApplicationResponse,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct DeleteApplicationPayload {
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
pub struct DeleteApplicationResponse {
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub message: String,
    #[serde(
        rename = "requires2FA",
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_bool"
    )]
    pub requires2_fa: Option<bool>,
    #[serde(rename = "twoFactorMethod", default, skip_serializing_if = "Option::is_none")]
    pub two_factor_method: Option<DeleteApplicationResponseTwoFactorMethod>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_bool"
    )]
    pub verified: Option<bool>,
}

/// One of: "totp", "email".
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum DeleteApplicationResponseTwoFactorMethod {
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
pub struct OAuth2SettingsResponse {
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub client_id: String,
    #[serde(deserialize_with = "crate::rest::lenient::or_default")]
    pub redirect_uris: Vec<String>,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub created_at: String,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub updated_at: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct ResetClientSecretResponse {
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub message: String,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub client_secret: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct UpdateOAuth2SettingsPayload {
    #[serde(deserialize_with = "crate::rest::lenient::or_default")]
    pub redirect_uris: Vec<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct UpdateOAuth2SettingsResponse {
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub message: String,
    #[serde(deserialize_with = "crate::rest::lenient::or_default")]
    pub settings: OAuth2SettingsResponse,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct BotSettingsResponse {
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub id: String,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub name: String,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub bot_user_id: String,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub bot_username: String,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub bot_display_name: Option<String>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub bot_avatar_url: Option<String>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub bot_banner_url: Option<String>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub bot_bio: Option<String>,
    #[serde(deserialize_with = "crate::rest::lenient::bool")]
    pub bot_public: bool,
    #[serde(deserialize_with = "crate::rest::lenient::bool")]
    pub bot_require_code_grant: bool,
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub privileged_intents_flags: i64,
    #[serde(deserialize_with = "crate::rest::lenient::or_default")]
    pub privileged_intents: BotSettingsResponsePrivilegedIntents,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct BotSettingsResponsePrivilegedIntents {
    #[serde(deserialize_with = "crate::rest::lenient::bool")]
    pub guild_members: bool,
    #[serde(deserialize_with = "crate::rest::lenient::bool")]
    pub guild_presences: bool,
    #[serde(deserialize_with = "crate::rest::lenient::bool")]
    pub message_content: bool,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct UpdateBotSettingsPayload {
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub bot_username: Option<String>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub bot_display_name: Option<String>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub bot_bio: Option<String>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_bool"
    )]
    pub bot_public: Option<bool>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_bool"
    )]
    pub bot_require_code_grant: Option<bool>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_bool"
    )]
    pub delete_avatar: Option<bool>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_bool"
    )]
    pub delete_banner: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub privileged_intents: Option<UpdateBotSettingsPayloadPrivilegedIntents>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct UpdateBotSettingsPayloadPrivilegedIntents {
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_bool"
    )]
    pub guild_members: Option<bool>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_bool"
    )]
    pub guild_presences: Option<bool>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_bool"
    )]
    pub message_content: Option<bool>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct UpdateBotSettingsResponse {
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub message: String,
    #[serde(deserialize_with = "crate::rest::lenient::or_default")]
    pub settings: BotSettingsResponse,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct ResetBotTokenResponse {
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub message: String,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub token: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct SlashCommand {
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub id: String,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub application_id: String,
    #[serde(default, skip_serializing_if = "Option::is_none", deserialize_with = "crate::rest::lenient::opt_string")]
    pub bot_name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none", deserialize_with = "crate::rest::lenient::opt_string")]
    pub bot_avatar_url: Option<String>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub guild_id: Option<String>,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub name: String,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub description: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub options: Option<Vec<SlashCommandOption>>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub default_member_permissions: Option<String>,
    #[serde(deserialize_with = "crate::rest::lenient::bool")]
    pub dm_permission: bool,
    #[serde(deserialize_with = "crate::rest::lenient::bool")]
    pub nsfw: bool,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub icon_url: Option<String>,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub version: String,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub created_at: String,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub updated_at: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct SlashCommandOption {
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub r#type: i64,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub name: String,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub description: String,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_bool"
    )]
    pub required: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub choices: Option<Vec<SlashCommandOptionChoices>>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_bool"
    )]
    pub autocomplete: Option<bool>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_float"
    )]
    pub min_value: Option<f64>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_float"
    )]
    pub max_value: Option<f64>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_int"
    )]
    pub min_length: Option<i64>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_int"
    )]
    pub max_length: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub channel_types: Option<Vec<i64>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub options: Option<Vec<SlashCommandOption>>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct SlashCommandOptionChoices {
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub name: String,
    pub value: SlashCommandChoiceValue,
}

/// community-service/internal/interaction/models/command.go: CommandChoice.Value.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(untagged)]
pub enum SlashCommandChoiceValue {
    Text(String),
    Number(serde_json::Number),
}
impl Default for SlashCommandChoiceValue {
    fn default() -> Self {
        Self::Text(String::new())
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct CreateSlashCommandPayload {
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub name: String,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub description: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub options: Option<Vec<SlashCommandOption>>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub default_member_permissions: Option<String>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_bool"
    )]
    pub dm_permission: Option<bool>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_bool"
    )]
    pub nsfw: Option<bool>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub icon_url: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct UpdateSlashCommandPayload {
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub name: Option<String>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub description: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub options: Option<Vec<SlashCommandOption>>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub default_member_permissions: Option<String>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_bool"
    )]
    pub dm_permission: Option<bool>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_bool"
    )]
    pub nsfw: Option<bool>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub icon_url: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct InteractionEndpointSettings {
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub interactions_endpoint_url: Option<String>,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub verify_key: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct ConfigureInteractionEndpointResponse {
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub interactions_endpoint_url: Option<String>,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub verify_key: String,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub message: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct GetPublicApplicationsParams {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub r#type: Option<GetPublicApplicationsParamsType>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_int"
    )]
    pub limit: Option<i64>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub cursor: Option<String>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub tag: Option<String>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub search: Option<String>,
}

/// One of: "bot", "gui".
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum GetPublicApplicationsParamsType {
    #[serde(rename = "bot")]
    Bot,
    #[serde(rename = "gui")]
    Gui,
    /// A value this client does not know.
    #[default]
    #[serde(other)]
    Other,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct GetPublicApplicationsResponse {
    #[serde(deserialize_with = "crate::rest::lenient::or_default")]
    pub applications: Vec<PublicApplication>,
    #[serde(deserialize_with = "crate::rest::lenient::or_default")]
    pub cursors: PublicApplicationsCursors,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct PublicApplication {
    #[serde(default, deserialize_with = "crate::rest::lenient::opt_bool")]
    pub bot_verified: Option<bool>,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub id: String,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub client_id: Option<String>,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub name: String,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub description: String,
    #[serde(deserialize_with = "crate::rest::lenient::or_default")]
    pub tags: Vec<String>,
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub guild_count: i64,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub privacy_policy_url: Option<String>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub terms_of_service_url: Option<String>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub custom_install_url: Option<String>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub avatar_url: Option<String>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_bool"
    )]
    pub gui_enabled: Option<bool>,
    /// Marked by an admin: shown under "Jubbio apps" in the store instead of the community grid.
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_bool"
    )]
    pub is_official: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub bot: Option<PublicApplicationBot>,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub created_at: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct PublicApplicationBot {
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
    pub bio: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct PublicApplicationsCursors {
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub next: Option<String>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub prev: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct PublicApplicationCommand {
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub id: String,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub name: String,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub description: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub options: Option<Vec<PublicApplicationCommandOptions>>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct PublicApplicationCommandOptions {
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub r#type: i64,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub name: String,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub description: String,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_bool"
    )]
    pub required: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub options: Option<Vec<PublicApplicationCommandOptionsOptions>>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct PublicApplicationCommandOptionsOptions {
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub r#type: i64,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub name: String,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub description: String,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_bool"
    )]
    pub required: Option<bool>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct ReportApplicationPayload {
    #[serde(deserialize_with = "crate::rest::lenient::or_default")]
    pub reason: ItemAppReportReason,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub description: Option<String>,
}

/// One of: "spam", "harassment", "hate_speech", "nsfw", "malicious", "misleading", "other".
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum ItemAppReportReason {
    #[serde(rename = "spam")]
    Spam,
    #[serde(rename = "harassment")]
    Harassment,
    #[serde(rename = "hate_speech")]
    HateSpeech,
    #[serde(rename = "nsfw")]
    Nsfw,
    #[serde(rename = "malicious")]
    Malicious,
    #[serde(rename = "misleading")]
    Misleading,
    #[serde(rename = "other")]
    Other2,
    /// A value this client does not know.
    #[default]
    #[serde(other)]
    Other,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct OAuth2AuthorizeInfo {
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub id: String,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub client_id: String,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub name: String,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub description: Option<String>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub icon_url: Option<String>,
    #[serde(deserialize_with = "crate::rest::lenient::or_default")]
    pub tags: Vec<String>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub terms_of_service_url: Option<String>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub privacy_policy_url: Option<String>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub custom_install_url: Option<String>,
    #[serde(deserialize_with = "crate::rest::lenient::or_default")]
    pub redirect_uris: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub bot: Option<OAuth2AuthorizeInfoBot>,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub created_at: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct OAuth2AuthorizeInfoBot {
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub id: String,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub username: String,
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
    pub bio: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct OAuth2AuthorizeRequest {
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub client_id: String,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub redirect_uri: Option<String>,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub scope: String,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub state: Option<String>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub guild_id: Option<String>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub permissions: Option<String>,
    #[serde(deserialize_with = "crate::rest::lenient::or_default")]
    pub action: OAuth2AuthorizeRequestAction,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub response_type: Option<String>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub code_challenge: Option<String>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub code_challenge_method: Option<String>,
}

/// One of: "approve", "deny".
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum OAuth2AuthorizeRequestAction {
    #[serde(rename = "approve")]
    Approve,
    #[serde(rename = "deny")]
    Deny,
    /// A value this client does not know.
    #[default]
    #[serde(other)]
    Other,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct OAuth2AuthorizeResponse {
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_bool"
    )]
    pub success: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub application: Option<OAuth2AuthorizeResponseApplication>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub guild_id: Option<String>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub redirect_url: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct OAuth2AuthorizeResponseApplication {
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub id: String,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub name: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct StoreListingEligibility {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub listing_test_instructions: Option<StoreReviewInstructions>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub store_hidden_at: Option<String>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub store_last_healthy_at: Option<String>,
    #[serde(deserialize_with = "crate::rest::lenient::bool")]
    pub eligible: bool,
    #[serde(deserialize_with = "crate::rest::lenient::or_default")]
    pub listing_status: StoreListingEligibilityListingStatus,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub listing_rejection_reason: Option<String>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub listing_submitted_at: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub listing_review_thread: Option<Vec<StoreListingEligibilityListingReviewThread>>,
    #[serde(deserialize_with = "crate::rest::lenient::or_default")]
    pub checks: StoreListingEligibilityChecks,
}

/// One of: "none", "pending", "info_requested", "approved", "rejected".
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum StoreListingEligibilityListingStatus {
    #[serde(rename = "none")]
    None,
    #[serde(rename = "pending")]
    Pending,
    #[serde(rename = "info_requested")]
    InfoRequested,
    #[serde(rename = "approved")]
    Approved,
    #[serde(rename = "rejected")]
    Rejected,
    /// A value this client does not know.
    #[default]
    #[serde(other)]
    Other,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct StoreListingEligibilityListingReviewThread {
    #[serde(deserialize_with = "crate::rest::lenient::or_default")]
    pub from: StoreListingEligibilityListingReviewThreadFrom,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub message: String,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub at: String,
}

/// One of: "admin", "developer".
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum StoreListingEligibilityListingReviewThreadFrom {
    #[serde(rename = "admin")]
    Admin,
    #[serde(rename = "developer")]
    Developer,
    /// A value this client does not know.
    #[default]
    #[serde(other)]
    Other,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct StoreListingEligibilityChecks {
    #[serde(deserialize_with = "crate::rest::lenient::or_default")]
    pub has_description: StoreListingCheck,
    #[serde(deserialize_with = "crate::rest::lenient::or_default")]
    pub has_avatar: StoreListingCheck,
    #[serde(deserialize_with = "crate::rest::lenient::or_default")]
    pub has_tags: StoreListingCheck,
    #[serde(deserialize_with = "crate::rest::lenient::or_default")]
    pub has_privacy_policy: StoreListingCheck,
    #[serde(deserialize_with = "crate::rest::lenient::or_default")]
    pub has_terms_of_service: StoreListingCheck,
    #[serde(deserialize_with = "crate::rest::lenient::or_default")]
    pub has_min_guilds: StoreListingCheck,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub has_published_gui: Option<StoreListingCheck>,
    #[serde(deserialize_with = "crate::rest::lenient::or_default")]
    pub is_active: StoreListingCheck,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct StoreListingCheck {
    #[serde(deserialize_with = "crate::rest::lenient::bool")]
    pub passed: bool,
    #[serde(deserialize_with = "crate::rest::lenient::bool")]
    pub required: bool,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub detail: String,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_int"
    )]
    pub current: Option<i64>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct StoreListingRequestResponse {
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub message: String,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub listing_status: String,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub listing_submitted_at: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct RespondToListingInfoResponse {
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub message: String,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub listing_status: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct StoreListingCancelResponse {
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub message: String,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub listing_status: String,
}

/// `GET /api/v1/applications`
pub fn get_applications(
    api: &AppApi,
    page: Option<i64>,
    limit: Option<i64>,
) -> Result<GetApplicationsResponse, ApiError> {
    let mut args = serde_json::Map::new();
    if let Some(value) = page {
        args.insert("page".into(), to_json(&value));
    }
    if let Some(value) = limit {
        args.insert("limit".into(), to_json(&value));
    }
    let response = api.execute_args_body(
        "developer.getApplications#1",
        &Value::Object(args),
        Target::Gateway,
        None,
    )?;
    response.json()
}

/// `GET /api/v1/applications/{appId}`
pub fn get_application(api: &AppApi, app_id: &str) -> Result<ApplicationResponse, ApiError> {
    let mut args = serde_json::Map::new();
    args.insert("appId".into(), to_json(&app_id));
    let response = api.execute_args_body(
        "developer.getApplication#1",
        &Value::Object(args),
        Target::Gateway,
        None,
    )?;
    response.json()
}

/// `PATCH /api/v1/applications/{appId}`
pub fn update_application_with_icon(
    api: &AppApi,
    app_id: &str,
    data: &UpdateApplicationPayload,
    icon_file: Option<&crate::rest::Upload>,
) -> Result<UpdateApplicationResponse, ApiError> {
    let Some(icon) = icon_file else {
        return update_application(api, app_id, data, None);
    };
    let form = crate::rest::Multipart::from_fields(data)?.file("icon", icon.clone());
    let mut args = serde_json::Map::new();
    args.insert("appId".into(), to_json(&app_id));
    args.insert("data".into(), to_json(&data));
    if let Some(value) = icon_file {
        args.insert("iconFile".into(), to_json(&value));
    }
    let response = api.execute_args_body(
        "developer.updateApplication#1",
        &Value::Object(args),
        Target::Gateway,
        Some(form.body()),
    )?;
    response.json()
}

/// `PATCH /api/v1/applications/{appId}`
pub fn update_application(
    api: &AppApi,
    app_id: &str,
    data: &UpdateApplicationPayload,
    icon_file: Option<&crate::rest::Upload>,
) -> Result<UpdateApplicationResponse, ApiError> {
    if icon_file.is_some() {
        return update_application_with_icon(api, app_id, data, icon_file);
    }
    let mut args = serde_json::Map::new();
    args.insert("appId".into(), to_json(&app_id));
    args.insert("data".into(), to_json(&data));
    if let Some(value) = icon_file {
        args.insert("iconFile".into(), to_json(&value));
    }
    let response = api.execute_args_body(
        "developer.updateApplication#2",
        &Value::Object(args),
        Target::Gateway,
        None,
    )?;
    response.json()
}

/// `PATCH /api/v1/applications/{appId}`
pub fn delete_application_icon(api: &AppApi, app_id: &str) -> Result<UpdateApplicationResponse, ApiError> {
    let mut args = serde_json::Map::new();
    args.insert("appId".into(), to_json(&app_id));
    let response = api.execute_args_body(
        "developer.deleteApplicationIcon#1",
        &Value::Object(args),
        Target::Gateway,
        None,
    )?;
    response.json()
}

/// `POST /api/v1/applications`
pub fn create_application(api: &AppApi, name: &str, gui_only: Option<bool>) -> Result<ApplicationResponse, ApiError> {
    let mut args = serde_json::Map::new();
    args.insert("name".into(), to_json(&name));
    if let Some(value) = gui_only {
        args.insert("guiOnly".into(), to_json(&value));
    }
    let response = api.execute_args_body(
        "developer.createApplication#1",
        &Value::Object(args),
        Target::Gateway,
        None,
    )?;
    response.json()
}

/// `DELETE /api/v1/applications/{appId}`
pub fn delete_application(
    api: &AppApi,
    app_id: &str,
    data: &DeleteApplicationPayload,
) -> Result<DeleteApplicationResponse, ApiError> {
    let mut args = serde_json::Map::new();
    args.insert("appId".into(), to_json(&app_id));
    args.insert("data".into(), to_json(&data));
    let response = api.execute_args_body(
        "developer.deleteApplication#1",
        &Value::Object(args),
        Target::Gateway,
        None,
    )?;
    response.json()
}

/// `GET /api/v1/applications/{appId}/oauth2`
pub fn get_oauth2_settings(api: &AppApi, app_id: &str) -> Result<OAuth2SettingsResponse, ApiError> {
    let mut args = serde_json::Map::new();
    args.insert("appId".into(), to_json(&app_id));
    let response = api.execute_args_body(
        "developer.getOAuth2Settings#1",
        &Value::Object(args),
        Target::Gateway,
        None,
    )?;
    response.json()
}

/// `POST /api/v1/applications/{appId}/oauth2/reset-secret`
pub fn reset_client_secret(api: &AppApi, app_id: &str) -> Result<ResetClientSecretResponse, ApiError> {
    let mut args = serde_json::Map::new();
    args.insert("appId".into(), to_json(&app_id));
    let response = api.execute_args_body(
        "developer.resetClientSecret#1",
        &Value::Object(args),
        Target::Gateway,
        None,
    )?;
    response.json()
}

/// `PATCH /api/v1/applications/{appId}/oauth2`
pub fn update_oauth2_settings(
    api: &AppApi,
    app_id: &str,
    data: &UpdateOAuth2SettingsPayload,
) -> Result<UpdateOAuth2SettingsResponse, ApiError> {
    let mut args = serde_json::Map::new();
    args.insert("appId".into(), to_json(&app_id));
    args.insert("data".into(), to_json(&data));
    let response = api.execute_args_body(
        "developer.updateOAuth2Settings#1",
        &Value::Object(args),
        Target::Gateway,
        None,
    )?;
    response.json()
}

/// `GET /api/v1/applications/{appId}/bot`
pub fn get_bot_settings(api: &AppApi, app_id: &str) -> Result<BotSettingsResponse, ApiError> {
    let mut args = serde_json::Map::new();
    args.insert("appId".into(), to_json(&app_id));
    let response = api.execute_args_body(
        "developer.getBotSettings#1",
        &Value::Object(args),
        Target::Gateway,
        None,
    )?;
    response.json()
}

/// `PATCH /api/v1/applications/{appId}/bot`
pub fn update_bot_settings_with_files(
    api: &AppApi,
    app_id: &str,
    data: &UpdateBotSettingsPayload,
    avatar_file: Option<&crate::rest::Upload>,
    banner_file: Option<&crate::rest::Upload>,
) -> Result<UpdateBotSettingsResponse, ApiError> {
    if avatar_file.is_none() && banner_file.is_none() {
        return update_bot_settings(api, app_id, data, None, None);
    }
    let mut form = crate::rest::Multipart::from_fields(data)?;
    if let Some(file) = avatar_file {
        form = form.file("avatar", file.clone());
    }
    if let Some(file) = banner_file {
        form = form.file("banner", file.clone());
    }
    let mut args = serde_json::Map::new();
    args.insert("appId".into(), to_json(&app_id));
    args.insert("data".into(), to_json(&data));
    if let Some(value) = avatar_file {
        args.insert("avatarFile".into(), to_json(&value));
    }
    if let Some(value) = banner_file {
        args.insert("bannerFile".into(), to_json(&value));
    }
    let response = api.execute_args_body(
        "developer.updateBotSettings#1",
        &Value::Object(args),
        Target::Gateway,
        Some(form.body()),
    )?;
    response.json()
}

/// `PATCH /api/v1/applications/{appId}/bot`
pub fn update_bot_settings(
    api: &AppApi,
    app_id: &str,
    data: &UpdateBotSettingsPayload,
    avatar_file: Option<&crate::rest::Upload>,
    banner_file: Option<&crate::rest::Upload>,
) -> Result<UpdateBotSettingsResponse, ApiError> {
    if avatar_file.is_some() || banner_file.is_some() {
        return update_bot_settings_with_files(api, app_id, data, avatar_file, banner_file);
    }
    let mut args = serde_json::Map::new();
    args.insert("appId".into(), to_json(&app_id));
    args.insert("data".into(), to_json(&data));
    if let Some(value) = avatar_file {
        args.insert("avatarFile".into(), to_json(&value));
    }
    if let Some(value) = banner_file {
        args.insert("bannerFile".into(), to_json(&value));
    }
    let response = api.execute_args_body(
        "developer.updateBotSettings#2",
        &Value::Object(args),
        Target::Gateway,
        None,
    )?;
    response.json()
}

/// `POST /api/v1/applications/{appId}/token`
pub fn reset_bot_token(api: &AppApi, app_id: &str) -> Result<ResetBotTokenResponse, ApiError> {
    let mut args = serde_json::Map::new();
    args.insert("appId".into(), to_json(&app_id));
    let response = api.execute_args_body("developer.resetBotToken#1", &Value::Object(args), Target::Gateway, None)?;
    response.json()
}

/// `GET /api/v1/applications/{appId}/commands`
pub fn list_slash_commands(api: &AppApi, app_id: &str) -> Result<Vec<SlashCommand>, ApiError> {
    let mut args = serde_json::Map::new();
    args.insert("appId".into(), to_json(&app_id));
    let response = api.execute_args_body(
        "developer.listSlashCommands#1",
        &Value::Object(args),
        Target::Gateway,
        None,
    )?;
    response.json()
}

/// `POST /api/v1/applications/{appId}/commands`
pub fn create_slash_command_with_files(
    api: &AppApi,
    app_id: &str,
    data: &CreateSlashCommandPayload,
    icon_file: Option<&crate::rest::Upload>,
) -> Result<SlashCommand, ApiError> {
    let Some(icon) = icon_file else {
        return create_slash_command(api, app_id, data, None);
    };
    let mut form = crate::rest::Multipart::new()
        .text("name", &data.name)
        .text("description", &data.description)
        .optional_text("dm_permission", data.dm_permission)
        .optional_text("nsfw", data.nsfw)
        .file("icon", icon.clone());
    if let Some(options) = &data.options {
        form = form.json("options", options)?;
    }
    let mut args = serde_json::Map::new();
    args.insert("appId".into(), to_json(&app_id));
    args.insert("data".into(), to_json(&data));
    if let Some(value) = icon_file {
        args.insert("iconFile".into(), to_json(&value));
    }
    let response = api.execute_args_body(
        "developer.createSlashCommand#1",
        &Value::Object(args),
        Target::Gateway,
        Some(form.body()),
    )?;
    response.json()
}

/// `POST /api/v1/applications/{appId}/commands`
pub fn create_slash_command(
    api: &AppApi,
    app_id: &str,
    data: &CreateSlashCommandPayload,
    icon_file: Option<&crate::rest::Upload>,
) -> Result<SlashCommand, ApiError> {
    if icon_file.is_some() {
        return create_slash_command_with_files(api, app_id, data, icon_file);
    }
    let mut args = serde_json::Map::new();
    args.insert("appId".into(), to_json(&app_id));
    args.insert("data".into(), to_json(&data));
    if let Some(value) = icon_file {
        args.insert("iconFile".into(), to_json(&value));
    }
    let response = api.execute_args_body(
        "developer.createSlashCommand#2",
        &Value::Object(args),
        Target::Gateway,
        None,
    )?;
    response.json()
}

/// `PATCH /api/v1/applications/{appId}/commands/{commandId}`
pub fn update_slash_command_with_files(
    api: &AppApi,
    app_id: &str,
    command_id: &str,
    data: &UpdateSlashCommandPayload,
    icon_file: Option<&crate::rest::Upload>,
) -> Result<SlashCommand, ApiError> {
    let Some(icon) = icon_file else {
        return update_slash_command(api, app_id, command_id, data, None);
    };
    let mut form = crate::rest::Multipart::new()
        .optional_text("name", data.name.as_ref().filter(|name| !name.is_empty()))
        .optional_text(
            "description",
            data.description.as_ref().filter(|description| !description.is_empty()),
        )
        .optional_text("dm_permission", data.dm_permission)
        .optional_text("nsfw", data.nsfw)
        .file("icon", icon.clone());
    if let Some(options) = &data.options {
        form = form.json("options", options)?;
    }
    let mut args = serde_json::Map::new();
    args.insert("appId".into(), to_json(&app_id));
    args.insert("commandId".into(), to_json(&command_id));
    args.insert("data".into(), to_json(&data));
    if let Some(value) = icon_file {
        args.insert("iconFile".into(), to_json(&value));
    }
    let response = api.execute_args_body(
        "developer.updateSlashCommand#1",
        &Value::Object(args),
        Target::Gateway,
        Some(form.body()),
    )?;
    response.json()
}

/// `PATCH /api/v1/applications/{appId}/commands/{commandId}`
pub fn update_slash_command(
    api: &AppApi,
    app_id: &str,
    command_id: &str,
    data: &UpdateSlashCommandPayload,
    icon_file: Option<&crate::rest::Upload>,
) -> Result<SlashCommand, ApiError> {
    if icon_file.is_some() {
        return update_slash_command_with_files(api, app_id, command_id, data, icon_file);
    }
    let mut args = serde_json::Map::new();
    args.insert("appId".into(), to_json(&app_id));
    args.insert("commandId".into(), to_json(&command_id));
    args.insert("data".into(), to_json(&data));
    if let Some(value) = icon_file {
        args.insert("iconFile".into(), to_json(&value));
    }
    let response = api.execute_args_body(
        "developer.updateSlashCommand#2",
        &Value::Object(args),
        Target::Gateway,
        None,
    )?;
    response.json()
}

/// `DELETE /api/v1/applications/{appId}/commands/{commandId}`
pub fn delete_slash_command(api: &AppApi, app_id: &str, command_id: &str) -> Result<(), ApiError> {
    let mut args = serde_json::Map::new();
    args.insert("appId".into(), to_json(&app_id));
    args.insert("commandId".into(), to_json(&command_id));
    let response = api.execute_args_body(
        "developer.deleteSlashCommand#1",
        &Value::Object(args),
        Target::Gateway,
        None,
    )?;
    response.json::<serde_json::Value>().map(|_| ())
}

/// `GET /api/v1/applications/{appId}/interactions`
pub fn get_interaction_endpoint_settings(api: &AppApi, app_id: &str) -> Result<InteractionEndpointSettings, ApiError> {
    let mut args = serde_json::Map::new();
    args.insert("appId".into(), to_json(&app_id));
    let response = api.execute_args_body(
        "developer.getInteractionEndpointSettings#1",
        &Value::Object(args),
        Target::Gateway,
        None,
    )?;
    response.json()
}

/// `PATCH /api/v1/applications/{appId}/interactions`
pub fn configure_interaction_endpoint(
    api: &AppApi,
    app_id: &str,
    url: Option<&str>,
) -> Result<ConfigureInteractionEndpointResponse, ApiError> {
    let mut args = serde_json::Map::new();
    args.insert("appId".into(), to_json(&app_id));
    if let Some(value) = url {
        args.insert("url".into(), to_json(&value));
    }
    let response = api.execute_args_body(
        "developer.configureInteractionEndpoint#1",
        &Value::Object(args),
        Target::Gateway,
        None,
    )?;
    response.json()
}

/// `GET /api/v1/applications/public`
pub fn get_public_applications(
    api: &AppApi,
    params: Option<&GetPublicApplicationsParams>,
) -> Result<GetPublicApplicationsResponse, ApiError> {
    let mut args = serde_json::Map::new();
    if let Some(value) = params {
        args.insert("params".into(), to_json(&value));
    }
    let response = api.execute_args_body(
        "developer.getPublicApplications#1",
        &Value::Object(args),
        Target::Gateway,
        None,
    )?;
    response.json()
}

/// `GET /api/v1/applications/public/{appId}`
pub fn get_public_application(api: &AppApi, app_id: &str) -> Result<PublicApplication, ApiError> {
    let mut args = serde_json::Map::new();
    args.insert("appId".into(), to_json(&app_id));
    let response = api.execute_args_body(
        "developer.getPublicApplication#1",
        &Value::Object(args),
        Target::Gateway,
        None,
    )?;
    response.json()
}

/// `GET /api/v1/applications/{appId}/commands/public`
pub fn get_public_application_commands(api: &AppApi, app_id: &str) -> Result<Vec<PublicApplicationCommand>, ApiError> {
    let mut args = serde_json::Map::new();
    args.insert("appId".into(), to_json(&app_id));
    let response = api.execute_args_body(
        "developer.getPublicApplicationCommands#1",
        &Value::Object(args),
        Target::Gateway,
        None,
    )?;
    response.json()
}

/// `POST /api/v1/applications/public/{appId}/report`
pub fn report_application(api: &AppApi, app_id: &str, payload: &ReportApplicationPayload) -> Result<(), ApiError> {
    let mut args = serde_json::Map::new();
    args.insert("appId".into(), to_json(&app_id));
    args.insert("payload".into(), to_json(&payload));
    let response = api.execute_args_body(
        "developer.reportApplication#1",
        &Value::Object(args),
        Target::Gateway,
        None,
    )?;
    response.json::<serde_json::Value>().map(|_| ())
}

/// `GET /api/v1/applications/oauth2/authorize/info`
pub fn get_oauth2_authorize_info(api: &AppApi, client_id: &str) -> Result<OAuth2AuthorizeInfo, ApiError> {
    let mut args = serde_json::Map::new();
    args.insert("clientId".into(), to_json(&client_id));
    let response = api.execute_args_body(
        "developer.getOAuth2AuthorizeInfo#1",
        &Value::Object(args),
        Target::Gateway,
        None,
    )?;
    response.json()
}

/// `POST /api/v1/oauth2/authorize`
pub fn submit_oauth2_authorize(
    api: &AppApi,
    data: &OAuth2AuthorizeRequest,
) -> Result<OAuth2AuthorizeResponse, ApiError> {
    let mut args = serde_json::Map::new();
    args.insert("data".into(), to_json(&data));
    let response = api.execute_args_body(
        "developer.submitOAuth2Authorize#1",
        &Value::Object(args),
        Target::Gateway,
        None,
    )?;
    response.json()
}

/// `GET /api/v1/applications/{appId}/listing/eligibility`
pub fn get_store_listing_eligibility(api: &AppApi, app_id: &str) -> Result<StoreListingEligibility, ApiError> {
    let mut args = serde_json::Map::new();
    args.insert("appId".into(), to_json(&app_id));
    let response = api.execute_args_body(
        "developer.getStoreListingEligibility#1",
        &Value::Object(args),
        Target::Gateway,
        None,
    )?;
    response.json()
}

/// `POST /api/v1/applications/{appId}/listing/request`
pub fn request_store_listing(
    api: &AppApi,
    app_id: &str,
    review: Option<&StoreReviewInstructions>,
) -> Result<StoreListingRequestResponse, ApiError> {
    let mut args = serde_json::Map::new();
    args.insert("appId".into(), to_json(&app_id));
    if let Some(value) = review {
        args.insert("review".into(), to_json(&value));
    }
    let response = api.execute_args_body(
        "developer.requestStoreListing#1",
        &Value::Object(args),
        Target::Gateway,
        None,
    )?;
    response.json()
}

/// `POST /api/v1/applications/{appId}/listing/respond`
pub fn respond_to_listing_info(
    api: &AppApi,
    app_id: &str,
    message: &str,
) -> Result<RespondToListingInfoResponse, ApiError> {
    let mut args = serde_json::Map::new();
    args.insert("appId".into(), to_json(&app_id));
    args.insert("message".into(), to_json(&message));
    let response = api.execute_args_body(
        "developer.respondToListingInfo#1",
        &Value::Object(args),
        Target::Gateway,
        None,
    )?;
    response.json()
}

/// `POST /api/v1/applications/{appId}/listing/cancel`
pub fn cancel_store_listing_request(api: &AppApi, app_id: &str) -> Result<StoreListingCancelResponse, ApiError> {
    let mut args = serde_json::Map::new();
    args.insert("appId".into(), to_json(&app_id));
    let response = api.execute_args_body(
        "developer.cancelStoreListingRequest#1",
        &Value::Object(args),
        Target::Gateway,
        None,
    )?;
    response.json()
}
