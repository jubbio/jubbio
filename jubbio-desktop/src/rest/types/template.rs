use crate::app_api::react::Target;
use crate::app_api::{ApiError, AppApi};
use crate::rest::{flatten, to_json};
use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct CreateTemplatePayload {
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
        deserialize_with = "crate::rest::lenient::opt_int"
    )]
    pub max_uses: Option<i64>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub expires_at: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct TemplateCompactResponse {
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub code: String,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub name: String,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub description: Option<String>,
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub usage_count: i64,
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub max_uses: i64,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub expires_at: Option<String>,
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub creator_id: i64,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub guild_id: String,
    #[serde(deserialize_with = "crate::rest::lenient::bool")]
    pub is_synced: bool,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub created_at: String,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub updated_at: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct TemplateResponse {
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub code: String,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub name: String,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub description: Option<String>,
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub usage_count: i64,
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub max_uses: i64,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub expires_at: Option<String>,
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub creator_id: i64,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub guild_id: String,
    #[serde(deserialize_with = "crate::rest::lenient::or_default")]
    pub serialized_guild: SerializedGuildData,
    #[serde(deserialize_with = "crate::rest::lenient::bool")]
    pub is_synced: bool,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub created_at: String,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub updated_at: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct SerializedGuildData {
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub name: String,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub description: Option<String>,
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub verification_level: i64,
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub explicit_content_filter: i64,
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub afk_timeout: i64,
    #[serde(deserialize_with = "crate::rest::lenient::or_default")]
    pub roles: Vec<TemplateRole>,
    #[serde(deserialize_with = "crate::rest::lenient::or_default")]
    pub categories: Vec<TemplateCategory>,
    #[serde(deserialize_with = "crate::rest::lenient::or_default")]
    pub channels: Vec<TemplateChannel>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_int"
    )]
    pub default_notification_level: Option<i64>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_int"
    )]
    pub system_channel_flags: Option<i64>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_bool"
    )]
    pub hide_offline: Option<bool>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub preferred_locale: Option<String>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_int"
    )]
    pub system_channel_index: Option<i64>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_int"
    )]
    pub rules_channel_index: Option<i64>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_int"
    )]
    pub afk_channel_index: Option<i64>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct TemplateRole {
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub name: String,
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub color: i64,
    #[serde(deserialize_with = "crate::rest::lenient::bool")]
    pub hoist: bool,
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub position: i64,
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub permissions: i64,
    #[serde(deserialize_with = "crate::rest::lenient::bool")]
    pub mentionable: bool,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_bool"
    )]
    pub is_default: Option<bool>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub unicode_emoji: Option<String>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_bool"
    )]
    pub requires_2fa: Option<bool>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct TemplateCategory {
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub name: String,
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub position: i64,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_bool"
    )]
    pub is_private: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub permission_overwrites: Option<Vec<TemplatePermissionOverwrite>>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct TemplatePermissionOverwrite {
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub r#type: String,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub role_name: String,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_int"
    )]
    pub role_index: Option<i64>,
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub allow_permissions: i64,
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub deny_permissions: i64,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct TemplateChannel {
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub name: String,
    #[serde(deserialize_with = "crate::rest::lenient::or_default")]
    pub r#type: TemplateChannelType,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub topic: Option<String>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_bool"
    )]
    pub is_nsfw: Option<bool>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_bool"
    )]
    pub is_private: Option<bool>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_int"
    )]
    pub slowmode_seconds: Option<i64>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_int"
    )]
    pub bitrate: Option<i64>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_int"
    )]
    pub user_limit: Option<i64>,
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub position: i64,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_int"
    )]
    pub category_index: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub permission_overwrites: Option<Vec<TemplatePermissionOverwrite>>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub avatar_url: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub forum: Option<TemplateForum>,
}

/// One of: "text", "voice", "rules", "forum".
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum TemplateChannelType {
    #[serde(rename = "text")]
    Text,
    #[serde(rename = "voice")]
    Voice,
    #[serde(rename = "rules")]
    Rules,
    #[serde(rename = "forum")]
    Forum,
    /// A value this client does not know.
    #[default]
    #[serde(other)]
    Other,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct TemplateForum {
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub default_sort_order: String,
    #[serde(deserialize_with = "crate::rest::lenient::bool")]
    pub require_tag: bool,
    #[serde(deserialize_with = "crate::rest::lenient::bool")]
    pub allow_voting: bool,
    #[serde(deserialize_with = "crate::rest::lenient::bool")]
    pub allow_downvotes: bool,
    #[serde(deserialize_with = "crate::rest::lenient::bool")]
    pub is_qa_mode: bool,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub default_layout: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tags: Option<Vec<TemplateForumTag>>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct TemplateForumTag {
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub name: String,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub emoji: Option<String>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub color: Option<String>,
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub position: i64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub restricted_to_roles: Option<Vec<i64>>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct UpdateTemplatePayload {
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub name: Option<String>,
    /// None omits the field; Some(Null) explicitly clears it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub description: Option<Value>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_int"
    )]
    pub max_uses: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub expires_at: Option<Value>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct UseTemplatePayload {
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub name: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct UseTemplateResponse {
    #[serde(deserialize_with = "crate::rest::lenient::or_default")]
    pub guild: UseTemplateResponseGuild,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct UseTemplateResponseGuild {
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub id: String,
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
    pub avatar_url: Option<String>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub banner_url: Option<String>,
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub owner_id: i64,
    #[serde(deserialize_with = "crate::rest::lenient::bool")]
    pub is_public: bool,
    #[serde(deserialize_with = "crate::rest::lenient::bool")]
    pub is_verified: bool,
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub verification_level: i64,
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub explicit_content_filter: i64,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub vanity_url_code: Option<String>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub splash_url: Option<String>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub discovery_splash_url: Option<String>,
    #[serde(deserialize_with = "crate::rest::lenient::bool")]
    pub is_community: bool,
    #[serde(deserialize_with = "crate::rest::lenient::bool")]
    pub is_discoverable: bool,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub preferred_locale: Option<String>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub system_channel_id: Option<String>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub rules_channel_id: Option<String>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub public_updates_channel_id: Option<String>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub afk_channel_id: Option<String>,
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub afk_timeout: i64,
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub system_channel_flags: i64,
    #[serde(deserialize_with = "crate::rest::lenient::bool")]
    pub widget_enabled: bool,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub widget_channel_id: Option<String>,
    pub welcome_screen: serde_json::Value,
    pub membership_screening: serde_json::Value,
    #[serde(deserialize_with = "crate::rest::lenient::or_default")]
    pub features: Vec<String>,
}
