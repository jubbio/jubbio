use crate::app_api::react::Target;
use crate::app_api::{ApiError, AppApi};
use crate::rest::{flatten, to_json};
use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct GetGuildChannelsOpts {
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_bool"
    )]
    pub force: Option<bool>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct ChannelCategory {
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub category_id: String,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub category_name: String,
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub category_position: i64,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub fractional_position: Option<String>,
    #[serde(deserialize_with = "crate::rest::lenient::or_default")]
    pub channels: Vec<Channel>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Channel {
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub id: String,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub name: String,
    #[serde(deserialize_with = "crate::rest::lenient::or_default")]
    pub r#type: ItemChannelType,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub app_installation_id: Option<String>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub app_version: Option<String>,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub fractional_position: String,
    #[serde(deserialize_with = "crate::rest::lenient::bool")]
    pub is_private: bool,
    #[serde(deserialize_with = "crate::rest::lenient::bool")]
    pub is_nsfw: bool,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub topic: Option<String>,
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
    pub category_id: Option<String>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub parent_id: Option<String>,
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
    pub user_limit: Option<i64>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub last_message_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub participants: Option<Vec<ChannelParticipant>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub permission_overwrites: Option<Vec<PermissionOverwrite>>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_int"
    )]
    pub allow_permissions: Option<i64>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_int"
    )]
    pub deny_permissions: Option<i64>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_int"
    )]
    pub effective_permissions: Option<i64>,
}

/// One of: "text", "voice", "announcement", "rules", "stage", "forum", "thread", "stream", "app", "url".
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum ItemChannelType {
    #[serde(rename = "text")]
    Text,
    #[serde(rename = "voice")]
    Voice,
    #[serde(rename = "announcement")]
    Announcement,
    #[serde(rename = "rules")]
    Rules,
    #[serde(rename = "stage")]
    Stage,
    #[serde(rename = "forum")]
    Forum,
    #[serde(rename = "thread")]
    Thread,
    #[serde(rename = "stream")]
    Stream,
    #[serde(rename = "app")]
    App,
    #[serde(rename = "url")]
    Url,
    /// A value this client does not know.
    #[default]
    #[serde(other)]
    Other,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct ChannelParticipant {
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub joined_at: Option<String>,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub id: String,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub session_id: String,
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub user_id: i64,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub livekit_participant_id: String,
    #[serde(deserialize_with = "crate::rest::lenient::bool")]
    pub is_muted: bool,
    #[serde(deserialize_with = "crate::rest::lenient::bool")]
    pub is_deafened: bool,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub client_info: String,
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
pub struct PermissionOverwrite {
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub id: String,
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub r#type: i64,
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub allow: i64,
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub deny: i64,
}

pub type GetGuildChannelsResponse = Vec<ChannelCategory>;

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct ChannelDetailsResponse {
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub id: String,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub name: String,
    #[serde(deserialize_with = "crate::rest::lenient::or_default")]
    pub r#type: ItemChannelType,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub app_installation_id: Option<String>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub app_version: Option<String>,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub fractional_position: String,
    #[serde(deserialize_with = "crate::rest::lenient::bool")]
    pub is_private: bool,
    #[serde(deserialize_with = "crate::rest::lenient::bool")]
    pub is_nsfw: bool,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub topic: Option<String>,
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
    pub category_id: Option<String>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub parent_id: Option<String>,
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub slowmode_seconds: i64,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_int"
    )]
    pub user_limit: Option<i64>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub last_message_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub participants: Option<Vec<ChannelParticipant>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub permission_overwrites: Option<Vec<PermissionOverwrite>>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_int"
    )]
    pub allow_permissions: Option<i64>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_int"
    )]
    pub deny_permissions: Option<i64>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_int"
    )]
    pub effective_permissions: Option<i64>,
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub rate_limit_per_user: i64,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_int"
    )]
    pub bitrate: Option<i64>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub codec: Option<String>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_int"
    )]
    pub codec_quality: Option<i64>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_int"
    )]
    pub max_video_participants: Option<i64>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub rtc_region: Option<String>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_int"
    )]
    pub screen_share_fps: Option<i64>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub screen_share_resolution: Option<String>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub video_quality_mode: Option<String>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_int"
    )]
    pub channel_id: Option<i64>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct CreateChannelPayload {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub url: Option<String>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub app_installation_id: Option<String>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub app_version: Option<String>,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub name: String,
    #[serde(deserialize_with = "crate::rest::lenient::or_default")]
    pub r#type: ItemChannelType,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_bool"
    )]
    pub is_private: Option<bool>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_bool"
    )]
    pub is_nsfw: Option<bool>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub topic: Option<String>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub category_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub permission_overwrites: Option<Vec<PermissionOverwrite>>,
}

/// Both update helpers use the current channel-handler PATCH DTO.
pub type UpdateChannelPayload = ChannelSettingsPayload;

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct ChannelSettingsPayload {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub url: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub app_installation_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub app_version: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub category_id: Option<String>,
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
    pub topic: Option<String>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_bool"
    )]
    pub is_private: Option<bool>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_bool"
    )]
    pub is_nsfw: Option<bool>,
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
    pub rate_limit_per_user: Option<i64>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_int"
    )]
    pub bitrate: Option<i64>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub codec: Option<String>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_int"
    )]
    pub codec_quality: Option<i64>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_int"
    )]
    pub user_limit: Option<i64>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub rtc_region: Option<String>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub video_quality_mode: Option<String>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_int"
    )]
    pub max_video_participants: Option<i64>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_int"
    )]
    pub screen_share_fps: Option<i64>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub screen_share_resolution: Option<String>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub avatar_url: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct DeleteChannelResponse {
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub message: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct CreateCategoryPayload {
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub name: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct CreateCategoryResponse {
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub id: String,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub name: String,
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub position: i64,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct DeleteCategoryResponse {
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub message: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Category {
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub id: i64,
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub guild_id: i64,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub name: String,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub fractional_position: Option<String>,
    #[serde(deserialize_with = "crate::rest::lenient::bool")]
    pub is_collapsed: bool,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_bool"
    )]
    pub is_private: Option<bool>,
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub flags: i64,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub created_at: String,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub updated_at: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct UpdateCategoryData {
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub name: Option<String>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_bool"
    )]
    pub is_private: Option<bool>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct CategoryReorderPayload {
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub prev_category_id: Option<String>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub next_category_id: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct ReorderCategoryResponse {
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub message: String,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub category_id: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct ChannelPermissionsResponse {
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub channel_id: String,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub guild_id: String,
    #[serde(deserialize_with = "crate::rest::lenient::or_default")]
    pub permissions: Vec<ChannelPermission>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub category_id: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct ChannelPermission {
    #[serde(default, deserialize_with = "crate::rest::lenient::opt_string", skip_serializing_if = "Option::is_none")]
    pub avatar_url: Option<String>,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub id: String,
    #[serde(deserialize_with = "crate::rest::lenient::or_default")]
    pub r#type: ItemPermissionTargetType,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub target_id: String,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub target_name: String,
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub allow_permissions: i64,
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub deny_permissions: i64,
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub effective_permissions: i64,
    #[serde(deserialize_with = "crate::rest::lenient::or_default")]
    pub readable_permissions: Vec<String>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_bool"
    )]
    pub is_virtual: Option<bool>,
}

/// One of: "role", "member".
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum ItemPermissionTargetType {
    #[serde(rename = "role")]
    Role,
    #[serde(rename = "member")]
    Member,
    /// A value this client does not know.
    #[default]
    #[serde(other)]
    Other,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct RemoveChannelPermissionByIdResponse {
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub message: String,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub channel_id: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct UpdateChannelPermissionResponse {
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub message: String,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub permission_id: String,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub role_id: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct ChannelReorderPayload {
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub prev_channel_id: Option<String>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub next_channel_id: Option<String>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub new_category_id: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct ReorderChannelResponse {
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub message: String,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub channel_id: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct UpdateCategoryPermissionResponse {
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub message: String,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub permission_id: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct RemoveCategoryPermissionByIdResponse {
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub message: String,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub permission_id: String,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub category_id: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct SyncCategoryPermissionsResponse {
    #[serde(deserialize_with = "crate::rest::lenient::bool")]
    pub success: bool,
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub channels_synced: i64,
    #[serde(deserialize_with = "crate::rest::lenient::or_default")]
    pub channel_ids: Vec<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct CloneChannelPayload {
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub name: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct CloneChannelResponse {
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub id: String,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub guild_id: String,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub category_id: Option<String>,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub name: String,
    #[serde(deserialize_with = "crate::rest::lenient::or_default")]
    pub r#type: ItemChannelType,
    #[serde(deserialize_with = "crate::rest::lenient::bool")]
    pub is_private: bool,
    #[serde(deserialize_with = "crate::rest::lenient::bool")]
    pub is_nsfw: bool,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub topic: Option<String>,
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
    pub flags: Option<i64>,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub created_at: String,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub updated_at: String,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_int"
    )]
    pub bitrate: Option<i64>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub codec: Option<String>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_int"
    )]
    pub codec_quality: Option<i64>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_int"
    )]
    pub user_limit: Option<i64>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub rtc_region: Option<String>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub video_quality_mode: Option<String>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_int"
    )]
    pub max_video_participants: Option<i64>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct CreateThreadPayload {
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub name: String,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub message_id: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct CreateThreadResponse {
    #[serde(deserialize_with = "crate::rest::lenient::bool")]
    pub success: bool,
    #[serde(deserialize_with = "crate::rest::lenient::or_default")]
    pub data: CreateThreadResponseData,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct CreateThreadResponseData {
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub id: String,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub parent_id: String,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub name: String,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub r#type: String,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub guild_id: String,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub created_at: String,
}

/// `GET /api/v1/guilds/{guildId}/channels`
pub fn get_guild_channels_no_cache(
    api: &AppApi,
    guild_id: &str,
    opts: Option<&GetGuildChannelsOpts>,
) -> Result<GetGuildChannelsResponse, ApiError> {
    let mut args = serde_json::Map::new();
    args.insert("guildId".into(), to_json(&guild_id));
    if let Some(value) = opts {
        args.insert("opts".into(), to_json(&value));
    }
    let response = api.execute_args_body(
        "channels.getGuildChannels#1",
        &Value::Object(args),
        Target::Gateway,
        None,
    )?;
    response.json()
}

/// `GET /api/v1/guilds/{guildId}/channels`
pub fn get_guild_channels(
    api: &AppApi,
    guild_id: &str,
    opts: Option<&GetGuildChannelsOpts>,
) -> Result<GetGuildChannelsResponse, ApiError> {
    let mut args = serde_json::Map::new();
    args.insert("guildId".into(), to_json(&guild_id));
    if let Some(value) = opts {
        args.insert("opts".into(), to_json(&value));
    }
    let response = api.execute_args_body(
        "channels.getGuildChannels#2",
        &Value::Object(args),
        Target::Gateway,
        None,
    )?;
    response.json()
}

/// Destinations are returned only by this permission-checked endpoint.
#[derive(Deserialize, Serialize)]
pub struct ChannelUrl {
    pub url: String,
}

pub fn get_channel_url(api: &AppApi, guild_id: &str, channel_id: &str) -> Result<String, ApiError> {
    let args = serde_json::json!({"guildId": guild_id, "channelId": channel_id});
    let response = api.execute_args_body("channels.getChannelUrl#1", &args, Target::Gateway, None)?;
    Ok(response.json::<ChannelUrl>()?.url)
}

/// `GET /api/v1/channels/{guildId}/{channelId}/settings`
pub fn get_channel_details(api: &AppApi, guild_id: &str, channel_id: &str) -> Result<ChannelDetailsResponse, ApiError> {
    let mut args = serde_json::Map::new();
    args.insert("guildId".into(), to_json(&guild_id));
    args.insert("channelId".into(), to_json(&channel_id));
    let response = api.execute_args_body(
        "channels.getChannelDetails#1",
        &Value::Object(args),
        Target::Gateway,
        None,
    )?;
    response.json()
}

/// `POST /api/v1/guilds/{guildId}/channels`
pub fn create_channel(
    api: &AppApi,
    guild_id: &str,
    payload: &CreateChannelPayload,
) -> Result<ChannelCreated, ApiError> {
    let mut args = serde_json::Map::new();
    args.insert("guildId".into(), to_json(&guild_id));
    args.insert("payload".into(), to_json(&payload));
    let response = api.execute_args_body("channels.createChannel#1", &Value::Object(args), Target::Gateway, None)?;
    response.json()
}

/// `PATCH /api/v1/channels/{guildId}/{channelId}`
pub fn update_channel(
    api: &AppApi,
    guild_id: &str,
    channel_id: &str,
    payload: &UpdateChannelPayload,
) -> Result<ChannelUpdated, ApiError> {
    let mut args = serde_json::Map::new();
    args.insert("guildId".into(), to_json(&guild_id));
    args.insert("channelId".into(), to_json(&channel_id));
    args.insert("payload".into(), to_json(&payload));
    let response = api.execute_args_body("channels.updateChannel#1", &Value::Object(args), Target::Gateway, None)?;
    response.json()
}

/// `PATCH /api/v1/channels/{guildId}/{channelId}`
pub fn update_channel_settings(
    api: &AppApi,
    guild_id: &str,
    channel_id: &str,
    payload: &ChannelSettingsPayload,
) -> Result<ChannelUpdated, ApiError> {
    let mut args = serde_json::Map::new();
    args.insert("guildId".into(), to_json(&guild_id));
    args.insert("channelId".into(), to_json(&channel_id));
    args.insert("payload".into(), to_json(&payload));
    let response = api.execute_args_body(
        "channels.updateChannelSettings#1",
        &Value::Object(args),
        Target::Gateway,
        None,
    )?;
    response.json()
}

/// `PATCH /api/v1/channels/{guildId}/{channelId}`
pub fn update_channel_settings_with_file(
    api: &AppApi,
    guild_id: &str,
    channel_id: &str,
    form_data: &crate::rest::Multipart,
) -> Result<ChannelUpdated, ApiError> {
    let mut args = serde_json::Map::new();
    args.insert("guildId".into(), to_json(&guild_id));
    args.insert("channelId".into(), to_json(&channel_id));
    let response = api.execute_args_body(
        "channels.updateChannelSettingsWithFile#1",
        &Value::Object(args),
        Target::Gateway,
        Some(form_data.body()),
    )?;
    response.json()
}

/// `DELETE /api/v1/channels/{guildId}/{channelId}`
pub fn delete_channel(api: &AppApi, guild_id: &str, channel_id: &str) -> Result<DeleteChannelResponse, ApiError> {
    let mut args = serde_json::Map::new();
    args.insert("guildId".into(), to_json(&guild_id));
    args.insert("channelId".into(), to_json(&channel_id));
    let response = api.execute_args_body("channels.deleteChannel#1", &Value::Object(args), Target::Gateway, None)?;
    response.json()
}

/// `POST /api/v1/guilds/{guildId}/categories`
pub fn create_category(api: &AppApi, guild_id: &str, payload: &CreateCategoryPayload) -> Result<CategoryRow, ApiError> {
    let mut args = serde_json::Map::new();
    args.insert("guildId".into(), to_json(&guild_id));
    args.insert("payload".into(), to_json(&payload));
    let response = api.execute_args_body("channels.createCategory#1", &Value::Object(args), Target::Gateway, None)?;
    response.json()
}

/// `DELETE /api/v1/guilds/{guildId}/categories/{categoryId}`
pub fn delete_category(api: &AppApi, guild_id: &str, category_id: &str) -> Result<crate::rest::Ack, ApiError> {
    let mut args = serde_json::Map::new();
    args.insert("guildId".into(), to_json(&guild_id));
    args.insert("categoryId".into(), to_json(&category_id));
    let response = api.execute_args_body("channels.deleteCategory#1", &Value::Object(args), Target::Gateway, None)?;
    response.json()
}

/// `GET /api/v1/guilds/{guildId}/categories/{categoryId}`
pub fn get_category(api: &AppApi, guild_id: &str, category_id: &str) -> Result<Category, ApiError> {
    let mut args = serde_json::Map::new();
    args.insert("guildId".into(), to_json(&guild_id));
    args.insert("categoryId".into(), to_json(&category_id));
    let response = api.execute_args_body("channels.getCategory#1", &Value::Object(args), Target::Gateway, None)?;
    response.json()
}

/// `PATCH /api/v1/guilds/{guildId}/categories/{categoryId}`
pub fn update_category(
    api: &AppApi,
    guild_id: &str,
    category_id: &str,
    data: &UpdateCategoryData,
) -> Result<CategoryRow, ApiError> {
    let mut args = serde_json::Map::new();
    args.insert("guildId".into(), to_json(&guild_id));
    args.insert("categoryId".into(), to_json(&category_id));
    args.insert("data".into(), to_json(&data));
    let response = api.execute_args_body("channels.updateCategory#1", &Value::Object(args), Target::Gateway, None)?;
    response.json()
}

/// `PATCH /api/v1/guilds/{guildId}/categories/{categoryId}/position`
pub fn reorder_category(
    api: &AppApi,
    guild_id: &str,
    category_id: &str,
    payload: &CategoryReorderPayload,
) -> Result<CategoryRow, ApiError> {
    let mut args = serde_json::Map::new();
    args.insert("guildId".into(), to_json(&guild_id));
    args.insert("categoryId".into(), to_json(&category_id));
    args.insert("payload".into(), to_json(&payload));
    let response = api.execute_args_body(
        "channels.reorderCategory#1",
        &Value::Object(args),
        Target::Gateway,
        None,
    )?;
    response.json()
}

/// `GET /api/v1/guilds/{guildId}/channels/{channelId}/permissions/all`
pub fn get_channel_permissions(
    api: &AppApi,
    guild_id: &str,
    channel_id: &str,
) -> Result<ChannelPermissionsResponse, ApiError> {
    let mut args = serde_json::Map::new();
    args.insert("guildId".into(), to_json(&guild_id));
    args.insert("channelId".into(), to_json(&channel_id));
    let response = api.execute_args_body(
        "channels.getChannelPermissions#1",
        &Value::Object(args),
        Target::Gateway,
        None,
    )?;
    response.json()
}

/// `DELETE /api/v1/guilds/{guildId}/channels/{channelId}/permissions/{targetType}/{targetId}`
pub fn remove_channel_permission(
    api: &AppApi,
    guild_id: &str,
    channel_id: &str,
    target_id: &str,
    target_type: &ItemPermissionTargetType,
) -> Result<(), ApiError> {
    let mut args = serde_json::Map::new();
    args.insert("guildId".into(), to_json(&guild_id));
    args.insert("channelId".into(), to_json(&channel_id));
    args.insert("targetId".into(), to_json(&target_id));
    args.insert("targetType".into(), to_json(&target_type));
    let response = api.execute_args_body(
        "channels.removeChannelPermission#1",
        &Value::Object(args),
        Target::Gateway,
        None,
    )?;
    response.json::<serde_json::Value>().map(|_| ())
}

/// `DELETE /api/v1/channels/{guildId}/{channelId}/permissions/{permissionId}`
pub fn remove_channel_permission_by_id(
    api: &AppApi,
    guild_id: &str,
    channel_id: &str,
    permission_id: &str,
) -> Result<RemoveChannelPermissionByIdResponse, ApiError> {
    let mut args = serde_json::Map::new();
    args.insert("guildId".into(), to_json(&guild_id));
    args.insert("channelId".into(), to_json(&channel_id));
    args.insert("permissionId".into(), to_json(&permission_id));
    let response = api.execute_args_body(
        "channels.removeChannelPermissionById#1",
        &Value::Object(args),
        Target::Gateway,
        None,
    )?;
    response.json()
}

/// `PATCH /api/v1/channels/{guildId}/{channelId}/permissions/{permissionId}`
pub fn update_channel_permission(
    api: &AppApi,
    guild_id: &str,
    channel_id: &str,
    permission_id: &str,
    allow_permissions: i64,
    deny_permissions: i64,
) -> Result<UpdateChannelPermissionResponse, ApiError> {
    let mut args = serde_json::Map::new();
    args.insert("guildId".into(), to_json(&guild_id));
    args.insert("channelId".into(), to_json(&channel_id));
    args.insert("permissionId".into(), to_json(&permission_id));
    args.insert("allowPermissions".into(), to_json(&allow_permissions));
    args.insert("denyPermissions".into(), to_json(&deny_permissions));
    let response = api.execute_args_body(
        "channels.updateChannelPermission#1",
        &Value::Object(args),
        Target::Gateway,
        None,
    )?;
    response.json()
}

/// `POST /api/v1/channels/{guildId}/{channelId}/permissions/bulk`
pub fn assign_bulk_permissions(
    api: &AppApi,
    guild_id: &str,
    channel_id: &str,
    role_ids: &[String],
    user_ids: &[String],
) -> Result<BulkPermissionsResponse, ApiError> {
    let mut args = serde_json::Map::new();
    args.insert("guildId".into(), to_json(&guild_id));
    args.insert("channelId".into(), to_json(&channel_id));
    args.insert("roleIds".into(), to_json(&role_ids));
    args.insert("userIds".into(), to_json(&user_ids));
    let response = api.execute_args_body(
        "channels.assignBulkPermissions#1",
        &Value::Object(args),
        Target::Gateway,
        None,
    )?;
    response.json()
}

/// `PATCH /api/v1/channels/{guildId}/{channelId}/position`
pub fn reorder_channel(
    api: &AppApi,
    guild_id: &str,
    channel_id: &str,
    payload: &ChannelReorderPayload,
) -> Result<ReorderChannelResponse, ApiError> {
    let mut args = serde_json::Map::new();
    args.insert("guildId".into(), to_json(&guild_id));
    args.insert("channelId".into(), to_json(&channel_id));
    args.insert("payload".into(), to_json(&payload));
    let response = api.execute_args_body("channels.reorderChannel#1", &Value::Object(args), Target::Gateway, None)?;
    response.json()
}

/// `GET /api/v1/guilds/{guildId}/categories/{categoryId}/permissions/all`
pub fn get_category_permissions(
    api: &AppApi,
    guild_id: &str,
    category_id: &str,
) -> Result<ChannelPermissionsResponse, ApiError> {
    let mut args = serde_json::Map::new();
    args.insert("guildId".into(), to_json(&guild_id));
    args.insert("categoryId".into(), to_json(&category_id));
    let response = api.execute_args_body(
        "channels.getCategoryPermissions#1",
        &Value::Object(args),
        Target::Gateway,
        None,
    )?;
    response.json()
}

/// `PATCH /api/v1/guilds/{guildId}/categories/{categoryId}/permissions/{permissionId}`
pub fn update_category_permission(
    api: &AppApi,
    guild_id: &str,
    category_id: &str,
    permission_id: &str,
    allow_permissions: i64,
    deny_permissions: i64,
) -> Result<UpdateCategoryPermissionResponse, ApiError> {
    let mut args = serde_json::Map::new();
    args.insert("guildId".into(), to_json(&guild_id));
    args.insert("categoryId".into(), to_json(&category_id));
    args.insert("permissionId".into(), to_json(&permission_id));
    args.insert("allowPermissions".into(), to_json(&allow_permissions));
    args.insert("denyPermissions".into(), to_json(&deny_permissions));
    let response = api.execute_args_body(
        "channels.updateCategoryPermission#1",
        &Value::Object(args),
        Target::Gateway,
        None,
    )?;
    response.json()
}

/// `DELETE /api/v1/guilds/{guildId}/categories/{categoryId}/permissions/{permissionId}`
pub fn remove_category_permission_by_id(
    api: &AppApi,
    guild_id: &str,
    category_id: &str,
    permission_id: &str,
) -> Result<RemoveCategoryPermissionByIdResponse, ApiError> {
    let mut args = serde_json::Map::new();
    args.insert("guildId".into(), to_json(&guild_id));
    args.insert("categoryId".into(), to_json(&category_id));
    args.insert("permissionId".into(), to_json(&permission_id));
    let response = api.execute_args_body(
        "channels.removeCategoryPermissionById#1",
        &Value::Object(args),
        Target::Gateway,
        None,
    )?;
    response.json()
}

/// `POST /api/v1/guilds/{guildId}/categories/{categoryId}/permissions/bulk`
pub fn assign_bulk_category_permissions(
    api: &AppApi,
    guild_id: &str,
    category_id: &str,
    role_ids: &[String],
    user_ids: &[String],
) -> Result<BulkCategoryPermissionsResponse, ApiError> {
    let mut args = serde_json::Map::new();
    args.insert("guildId".into(), to_json(&guild_id));
    args.insert("categoryId".into(), to_json(&category_id));
    args.insert("roleIds".into(), to_json(&role_ids));
    args.insert("userIds".into(), to_json(&user_ids));
    let response = api.execute_args_body(
        "channels.assignBulkCategoryPermissions#1",
        &Value::Object(args),
        Target::Gateway,
        None,
    )?;
    response.json()
}

/// `POST /api/v1/guilds/{guildId}/categories/{categoryId}/sync-permissions`
pub fn sync_category_permissions(
    api: &AppApi,
    guild_id: &str,
    category_id: &str,
) -> Result<SyncCategoryPermissionsResponse, ApiError> {
    let mut args = serde_json::Map::new();
    args.insert("guildId".into(), to_json(&guild_id));
    args.insert("categoryId".into(), to_json(&category_id));
    let response = api.execute_args_body(
        "channels.syncCategoryPermissions#1",
        &Value::Object(args),
        Target::Gateway,
        None,
    )?;
    response.json()
}

/// `POST /api/v1/guilds/{guildId}/channels/{channelId}/clone`
pub fn clone_channel(
    api: &AppApi,
    guild_id: &str,
    channel_id: &str,
    payload: Option<&CloneChannelPayload>,
) -> Result<ChannelCreated, ApiError> {
    let mut args = serde_json::Map::new();
    args.insert("guildId".into(), to_json(&guild_id));
    args.insert("channelId".into(), to_json(&channel_id));
    if let Some(value) = payload {
        args.insert("payload".into(), to_json(&value));
    }
    let response = api.execute_args_body("channels.cloneChannel#1", &Value::Object(args), Target::Gateway, None)?;
    response.json()
}

/// `POST /api/v1/channels/{guildId}/{channelId}/threads`
pub fn create_thread(
    api: &AppApi,
    guild_id: &str,
    channel_id: &str,
    payload: &CreateThreadPayload,
) -> Result<CreateThreadResponse, ApiError> {
    let mut args = serde_json::Map::new();
    args.insert("guildId".into(), to_json(&guild_id));
    args.insert("channelId".into(), to_json(&channel_id));
    args.insert("payload".into(), to_json(&payload));
    let response = api.execute_args_body("channels.createThread#1", &Value::Object(args), Target::Gateway, None)?;
    response.json()
}

/// `POST /channels/:guildId/:id/permissions/bulk` (`BulkAssignPermissions`, status 201).
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct BulkPermissionsResponse {
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub message: String,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub guild_id: String,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub channel_id: String,
}

/// `POST /guilds/:id/categories/:categoryId/permissions/bulk` (`BulkAssignCategoryPermissions`, status 201).
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct BulkCategoryPermissionsResponse {
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub message: String,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub guild_id: String,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub category_id: String,
}

/// `channel_handler.go UpdateChannel`: only the id and the fields that changed (`updated` maps field name to its new value).
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ChannelUpdated {
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub channel_id: String,
    #[serde(deserialize_with = "crate::rest::lenient::or_default")]
    pub updated: serde_json::Map<String, serde_json::Value>,
}

/// community-service `ChannelResponse` (`buildChannelResponse`): what create and clone answer. Voice and DM fields are only present for those channel types.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct ChannelCreated {
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub id: String,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub guild_id: String,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub category_id: Option<String>,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub name: String,
    #[serde(deserialize_with = "crate::rest::lenient::or_default")]
    pub r#type: ItemChannelType,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub app_installation_id: Option<String>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub app_version: Option<String>,
    #[serde(deserialize_with = "crate::rest::lenient::bool")]
    pub is_private: bool,
    #[serde(deserialize_with = "crate::rest::lenient::bool")]
    pub is_nsfw: bool,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub topic: Option<String>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub avatar_url: Option<String>,
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub slowmode_seconds: i64,
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub flags: i64,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub created_at: String,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub updated_at: String,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_int"
    )]
    pub bitrate: Option<i64>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub codec: Option<String>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_int"
    )]
    pub codec_quality: Option<i64>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_int"
    )]
    pub user_limit: Option<i64>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub rtc_region: Option<String>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub video_quality_mode: Option<String>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_int"
    )]
    pub max_video_participants: Option<i64>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_bool"
    )]
    pub is_group_dm: Option<bool>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_int"
    )]
    pub owner_id: Option<i64>,
}

/// community-service `models.Category` as create, update and reorder answer it.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct CategoryRow {
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub id: String,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub guild_id: String,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub name: String,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub fractional_position: String,
    #[serde(deserialize_with = "crate::rest::lenient::bool")]
    pub is_collapsed: bool,
    #[serde(deserialize_with = "crate::rest::lenient::bool")]
    pub is_private: bool,
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub flags: i64,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub created_at: String,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub updated_at: String,
    #[serde(deserialize_with = "crate::rest::lenient::or_default")]
    pub channels: Vec<serde_json::Value>,
}
