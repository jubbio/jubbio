use crate::app_api::react::Target;
use crate::app_api::{ApiError, AppApi};
use crate::rest::{flatten, to_json};
use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct InstanceGuildsResponse {
    #[serde(deserialize_with = "crate::rest::lenient::or_default")]
    pub guilds: Vec<InstanceGuildResponse>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct InstanceGuildResponse {
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub id: String,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub name: String,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub icon: Option<String>,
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
        deserialize_with = "crate::rest::lenient::opt_int"
    )]
    pub member_count: Option<i64>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_int"
    )]
    pub online_count: Option<i64>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub owner_id: Option<String>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub description: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub features: Option<Vec<String>>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct InstanceCategoryResponse {
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub category_id: String,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub category_name: String,
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub category_position: i64,
    #[serde(deserialize_with = "crate::rest::lenient::or_default")]
    pub channels: Vec<InstanceChannelResponse>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct InstanceChannelResponse {
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub id: String,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub name: String,
    #[serde(deserialize_with = "crate::rest::lenient::or_default")]
    pub r#type: InstanceChannelResponseType,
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
    pub category_id: Option<String>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_int"
    )]
    pub position: Option<i64>,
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
        deserialize_with = "crate::rest::lenient::opt_int"
    )]
    pub slowmode_seconds: Option<i64>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_bool"
    )]
    pub nsfw: Option<bool>,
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
}

/// One of: "text", "voice", "announcement", "forum", "stage".
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum InstanceChannelResponseType {
    #[serde(rename = "text")]
    Text,
    #[serde(rename = "voice")]
    Voice,
    #[serde(rename = "announcement")]
    Announcement,
    #[serde(rename = "forum")]
    Forum,
    #[serde(rename = "stage")]
    Stage,
    /// A value this client does not know.
    #[default]
    #[serde(other)]
    Other,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct CreateInstanceChannelData {
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub name: String,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub r#type: String,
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
    pub topic: Option<String>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_bool"
    )]
    pub is_private: Option<bool>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct UpdateInstanceChannelData {
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub name: String,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub topic: String,
    #[serde(deserialize_with = "crate::rest::lenient::bool")]
    pub is_private: bool,
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub slowmode_seconds: i64,
    #[serde(deserialize_with = "crate::rest::lenient::bool")]
    pub nsfw: bool,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct GetInstanceMessagesParams {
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
    pub before: Option<String>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub after: Option<String>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub around: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct InstanceMessagesResponse {
    #[serde(deserialize_with = "crate::rest::lenient::or_default")]
    pub messages: Vec<InstanceMessageResponse>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_bool"
    )]
    pub has_more: Option<bool>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct InstanceMessageResponse {
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub id: String,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub message_id: Option<String>,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub content: String,
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub author_id: i64,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_int"
    )]
    pub user_id: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub author: Option<InstanceMessageAuthor>,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub channel_id: String,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub guild_id: Option<String>,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub created_at: String,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub edited_at: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub attachments: Option<Vec<InstanceMessageAttachment>>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub reply_to_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reply_to: Option<InstanceMessageResponseReplyTo>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reactions: Option<Vec<InstanceMessageReaction>>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_bool"
    )]
    pub is_pinned: Option<bool>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub r#type: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct InstanceMessageAuthor {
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
        deserialize_with = "crate::rest::lenient::opt_int"
    )]
    pub color: Option<i64>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct InstanceMessageAttachment {
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub id: String,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub filename: String,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub url: String,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub content_type: String,
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub size: i64,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_int"
    )]
    pub width: Option<i64>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_int"
    )]
    pub height: Option<i64>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct InstanceMessageResponseReplyTo {
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub id: String,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub content: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub author: Option<InstanceMessageAuthor>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct InstanceMessageReaction {
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub emoji: String,
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub count: i64,
    #[serde(deserialize_with = "crate::rest::lenient::bool")]
    pub me: bool,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct SendInstanceMessageData {
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub content: String,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub reply_to_id: Option<String>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub nonce: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct GetInstanceMembersParams {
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
    pub after: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct InstanceMembersResponse {
    #[serde(deserialize_with = "crate::rest::lenient::or_default")]
    pub presence_groups: Vec<InstancePresenceGroupResponse>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_int"
    )]
    pub total_count: Option<i64>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_int"
    )]
    pub online_count: Option<i64>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct InstancePresenceGroupResponse {
    #[serde(deserialize_with = "crate::rest::lenient::or_default")]
    pub status: InstancePresenceGroupResponseStatus,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub role_id: Option<String>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub role_name: Option<String>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_int"
    )]
    pub role_color: Option<i64>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_int"
    )]
    pub role_position: Option<i64>,
    #[serde(deserialize_with = "crate::rest::lenient::or_default")]
    pub members: Vec<InstanceMemberResponse>,
}

/// One of: "online", "idle", "dnd", "offline".
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum InstancePresenceGroupResponseStatus {
    #[serde(rename = "online")]
    Online,
    #[serde(rename = "idle")]
    Idle,
    #[serde(rename = "dnd")]
    Dnd,
    #[serde(rename = "offline")]
    Offline,
    /// A value this client does not know.
    #[default]
    #[serde(other)]
    Other,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct InstanceMemberResponse {
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub id: String,
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub user_id: i64,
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
    #[serde(deserialize_with = "crate::rest::lenient::or_default")]
    pub status: InstanceMemberResponseStatus,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub roles: Option<Vec<InstanceMemberResponseRoles>>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub joined_at: Option<String>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_bool"
    )]
    pub is_owner: Option<bool>,
}

/// One of: "online", "idle", "dnd", "offline".
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum InstanceMemberResponseStatus {
    #[serde(rename = "online")]
    Online,
    #[serde(rename = "idle")]
    Idle,
    #[serde(rename = "dnd")]
    Dnd,
    #[serde(rename = "offline")]
    Offline,
    /// A value this client does not know.
    #[default]
    #[serde(other)]
    Other,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct InstanceMemberResponseRoles {
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub id: String,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub name: String,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_int"
    )]
    pub color: Option<i64>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_int"
    )]
    pub position: Option<i64>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct BanInstanceMemberData {
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub reason: Option<String>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_int"
    )]
    pub delete_message_days: Option<i64>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct InstanceRoleResponse {
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub id: String,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub name: String,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_int"
    )]
    pub color: Option<i64>,
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub position: i64,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_int"
    )]
    pub permissions: Option<i64>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_bool"
    )]
    pub is_default: Option<bool>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_bool"
    )]
    pub is_mentionable: Option<bool>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_bool"
    )]
    pub is_hoisted: Option<bool>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct CreateInstanceRoleData {
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub name: String,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_int"
    )]
    pub color: Option<i64>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_int"
    )]
    pub permissions: Option<i64>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct UpdateInstanceRoleData {
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub name: String,
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub color: i64,
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub permissions: i64,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct CreateInstanceInviteData {
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_int"
    )]
    pub max_age: Option<i64>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_int"
    )]
    pub max_uses: Option<i64>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_bool"
    )]
    pub temporary: Option<bool>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct InstanceInviteResponse {
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub code: String,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub guild_id: String,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub channel_id: Option<String>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_int"
    )]
    pub inviter_id: Option<i64>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_int"
    )]
    pub uses: Option<i64>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_int"
    )]
    pub max_uses: Option<i64>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_int"
    )]
    pub max_age: Option<i64>,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub created_at: String,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub expires_at: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct SearchInstanceMessagesParams {
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub content: Option<String>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub author_id: Option<String>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub channel_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub has: Option<SearchInstanceMessagesParamsHas>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub before: Option<String>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub after: Option<String>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_int"
    )]
    pub limit: Option<i64>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_int"
    )]
    pub offset: Option<i64>,
}

/// One of: "link", "embed", "file", "image", "video".
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum SearchInstanceMessagesParamsHas {
    #[serde(rename = "link")]
    Link,
    #[serde(rename = "embed")]
    Embed,
    #[serde(rename = "file")]
    File,
    #[serde(rename = "image")]
    Image,
    #[serde(rename = "video")]
    Video,
    /// A value this client does not know.
    #[default]
    #[serde(other)]
    Other,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct InstanceSearchResult {
    #[serde(deserialize_with = "crate::rest::lenient::or_default")]
    pub messages: Vec<InstanceMessageResponse>,
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub total_results: i64,
}

/// `GET /api/v1/guilds`
pub fn get_instance_guilds(api: &AppApi, instance_base: &str) -> Result<InstanceGuildsResponse, ApiError> {
    let mut args = serde_json::Map::new();
    let response = api.execute_args_body(
        "instanceApi.getInstanceGuilds#1",
        &Value::Object(args),
        Target::Instance(instance_base),
        None,
    )?;
    response.json()
}

/// `GET /api/v1/guilds/{guildId}`
pub fn get_instance_guild(
    api: &AppApi,
    instance_base: &str,
    guild_id: &str,
) -> Result<InstanceGuildResponse, ApiError> {
    let mut args = serde_json::Map::new();
    args.insert("guildId".into(), to_json(&guild_id));
    let response = api.execute_args_body(
        "instanceApi.getInstanceGuild#1",
        &Value::Object(args),
        Target::Instance(instance_base),
        None,
    )?;
    response.json()
}

/// `DELETE /api/v1/guilds/{guildId}/members/@me`
pub fn leave_instance_guild(api: &AppApi, instance_base: &str, guild_id: &str) -> Result<(), ApiError> {
    let mut args = serde_json::Map::new();
    args.insert("guildId".into(), to_json(&guild_id));
    let response = api.execute_args_body(
        "instanceApi.leaveInstanceGuild#1",
        &Value::Object(args),
        Target::Instance(instance_base),
        None,
    )?;
    response.json::<serde_json::Value>().map(|_| ())
}

/// `GET /api/v1/guilds/{guildId}/channels`
pub fn get_instance_channels(
    api: &AppApi,
    instance_base: &str,
    guild_id: &str,
) -> Result<Vec<InstanceCategoryResponse>, ApiError> {
    let mut args = serde_json::Map::new();
    args.insert("guildId".into(), to_json(&guild_id));
    let response = api.execute_args_body(
        "instanceApi.getInstanceChannels#1",
        &Value::Object(args),
        Target::Instance(instance_base),
        None,
    )?;
    response.json()
}

/// `POST /api/v1/guilds/{guildId}/channels`
pub fn create_instance_channel(
    api: &AppApi,
    instance_base: &str,
    guild_id: &str,
    data: &CreateInstanceChannelData,
) -> Result<crate::rest::channels::ChannelCreated, ApiError> {
    let mut args = serde_json::Map::new();
    args.insert("guildId".into(), to_json(&guild_id));
    args.insert("data".into(), to_json(&data));
    let response = api.execute_args_body(
        "instanceApi.createInstanceChannel#1",
        &Value::Object(args),
        Target::Instance(instance_base),
        None,
    )?;
    response.json()
}

/// `PATCH /api/v1/channels/{channelId}`
pub fn update_instance_channel(
    api: &AppApi,
    instance_base: &str,
    channel_id: &str,
    data: &UpdateInstanceChannelData,
) -> Result<InstanceChannelResponse, ApiError> {
    let mut args = serde_json::Map::new();
    args.insert("channelId".into(), to_json(&channel_id));
    args.insert("data".into(), to_json(&data));
    let response = api.execute_args_body(
        "instanceApi.updateInstanceChannel#1",
        &Value::Object(args),
        Target::Instance(instance_base),
        None,
    )?;
    response.json()
}

/// `DELETE /api/v1/channels/{channelId}`
pub fn delete_instance_channel(api: &AppApi, instance_base: &str, channel_id: &str) -> Result<(), ApiError> {
    let mut args = serde_json::Map::new();
    args.insert("channelId".into(), to_json(&channel_id));
    let response = api.execute_args_body(
        "instanceApi.deleteInstanceChannel#1",
        &Value::Object(args),
        Target::Instance(instance_base),
        None,
    )?;
    response.json::<serde_json::Value>().map(|_| ())
}

/// `GET /api/v1/channels/{channelId}/messages`
pub fn get_instance_messages(
    api: &AppApi,
    instance_base: &str,
    channel_id: &str,
    params: Option<&GetInstanceMessagesParams>,
) -> Result<InstanceMessagesResponse, ApiError> {
    let mut args = serde_json::Map::new();
    args.insert("channelId".into(), to_json(&channel_id));
    if let Some(value) = params {
        args.insert("params".into(), to_json(&value));
    }
    let response = api.execute_args_body(
        "instanceApi.getInstanceMessages#1",
        &Value::Object(args),
        Target::Instance(instance_base),
        None,
    )?;
    response.json()
}

/// `POST /api/v1/channels/{channelId}/messages`
pub fn send_instance_message(
    api: &AppApi,
    instance_base: &str,
    channel_id: &str,
    data: &SendInstanceMessageData,
) -> Result<InstanceMessageResponse, ApiError> {
    let mut args = serde_json::Map::new();
    args.insert("channelId".into(), to_json(&channel_id));
    args.insert("data".into(), to_json(&data));
    let response = api.execute_args_body(
        "instanceApi.sendInstanceMessage#1",
        &Value::Object(args),
        Target::Instance(instance_base),
        None,
    )?;
    response.json()
}

/// `POST /api/v1/channels/{channelId}/messages`
pub fn send_instance_message_with_files(
    api: &AppApi,
    instance_base: &str,
    channel_id: &str,
    content: &str,
    files: &[crate::rest::Upload],
    reply_to_id: Option<&str>,
) -> Result<InstanceMessageResponse, ApiError> {
    let mut args = serde_json::Map::new();
    args.insert("channelId".into(), to_json(&channel_id));
    args.insert("content".into(), to_json(&content));
    args.insert("files".into(), to_json(&files));
    if let Some(value) = reply_to_id {
        args.insert("replyToId".into(), to_json(&value));
    }
    let response = api.execute_args_body(
        "instanceApi.sendInstanceMessageWithFiles#1",
        &Value::Object(args),
        Target::Instance(instance_base),
        None,
    )?;
    response.json()
}

/// `PATCH /api/v1/channels/{channelId}/messages/{messageId}`
pub fn edit_instance_message(
    api: &AppApi,
    instance_base: &str,
    channel_id: &str,
    message_id: &str,
    content: &str,
) -> Result<InstanceMessageResponse, ApiError> {
    let mut args = serde_json::Map::new();
    args.insert("channelId".into(), to_json(&channel_id));
    args.insert("messageId".into(), to_json(&message_id));
    args.insert("content".into(), to_json(&content));
    let response = api.execute_args_body(
        "instanceApi.editInstanceMessage#1",
        &Value::Object(args),
        Target::Instance(instance_base),
        None,
    )?;
    response.json()
}

/// `DELETE /api/v1/channels/{channelId}/messages/{messageId}`
pub fn delete_instance_message(
    api: &AppApi,
    instance_base: &str,
    channel_id: &str,
    message_id: &str,
) -> Result<(), ApiError> {
    let mut args = serde_json::Map::new();
    args.insert("channelId".into(), to_json(&channel_id));
    args.insert("messageId".into(), to_json(&message_id));
    let response = api.execute_args_body(
        "instanceApi.deleteInstanceMessage#1",
        &Value::Object(args),
        Target::Instance(instance_base),
        None,
    )?;
    response.json::<serde_json::Value>().map(|_| ())
}

/// `POST /api/v1/channels/{channelId}/messages/{messageId}/pin`
pub fn pin_instance_message(
    api: &AppApi,
    instance_base: &str,
    channel_id: &str,
    message_id: &str,
) -> Result<(), ApiError> {
    let mut args = serde_json::Map::new();
    args.insert("channelId".into(), to_json(&channel_id));
    args.insert("messageId".into(), to_json(&message_id));
    let response = api.execute_args_body(
        "instanceApi.pinInstanceMessage#1",
        &Value::Object(args),
        Target::Instance(instance_base),
        None,
    )?;
    response.json::<serde_json::Value>().map(|_| ())
}

/// `DELETE /api/v1/channels/{channelId}/messages/{messageId}/pin`
pub fn unpin_instance_message(
    api: &AppApi,
    instance_base: &str,
    channel_id: &str,
    message_id: &str,
) -> Result<(), ApiError> {
    let mut args = serde_json::Map::new();
    args.insert("channelId".into(), to_json(&channel_id));
    args.insert("messageId".into(), to_json(&message_id));
    let response = api.execute_args_body(
        "instanceApi.unpinInstanceMessage#1",
        &Value::Object(args),
        Target::Instance(instance_base),
        None,
    )?;
    response.json::<serde_json::Value>().map(|_| ())
}

/// `GET /api/v1/channels/{channelId}/pins`
pub fn get_instance_pinned_messages(
    api: &AppApi,
    instance_base: &str,
    channel_id: &str,
) -> Result<Vec<InstanceMessageResponse>, ApiError> {
    let mut args = serde_json::Map::new();
    args.insert("channelId".into(), to_json(&channel_id));
    let response = api.execute_args_body(
        "instanceApi.getInstancePinnedMessages#1",
        &Value::Object(args),
        Target::Instance(instance_base),
        None,
    )?;
    response.json()
}

/// `PUT /api/v1/channels/{channelId}/messages/{messageId}/reactions/{emoji}`
pub fn add_instance_reaction(
    api: &AppApi,
    instance_base: &str,
    channel_id: &str,
    message_id: &str,
    emoji: &str,
) -> Result<(), ApiError> {
    let mut args = serde_json::Map::new();
    args.insert("channelId".into(), to_json(&channel_id));
    args.insert("messageId".into(), to_json(&message_id));
    args.insert("emoji".into(), to_json(&emoji));
    let response = api.execute_args_body(
        "instanceApi.addInstanceReaction#1",
        &Value::Object(args),
        Target::Instance(instance_base),
        None,
    )?;
    response.json::<serde_json::Value>().map(|_| ())
}

/// `DELETE /api/v1/channels/{channelId}/messages/{messageId}/reactions/{emoji}`
pub fn remove_instance_reaction(
    api: &AppApi,
    instance_base: &str,
    channel_id: &str,
    message_id: &str,
    emoji: &str,
) -> Result<(), ApiError> {
    let mut args = serde_json::Map::new();
    args.insert("channelId".into(), to_json(&channel_id));
    args.insert("messageId".into(), to_json(&message_id));
    args.insert("emoji".into(), to_json(&emoji));
    let response = api.execute_args_body(
        "instanceApi.removeInstanceReaction#1",
        &Value::Object(args),
        Target::Instance(instance_base),
        None,
    )?;
    response.json::<serde_json::Value>().map(|_| ())
}

/// `GET /api/v1/guilds/{guildId}/members`
pub fn get_instance_members(
    api: &AppApi,
    instance_base: &str,
    guild_id: &str,
    params: Option<&GetInstanceMembersParams>,
) -> Result<InstanceMembersResponse, ApiError> {
    let mut args = serde_json::Map::new();
    args.insert("guildId".into(), to_json(&guild_id));
    if let Some(value) = params {
        args.insert("params".into(), to_json(&value));
    }
    let response = api.execute_args_body(
        "instanceApi.getInstanceMembers#1",
        &Value::Object(args),
        Target::Instance(instance_base),
        None,
    )?;
    response.json()
}

/// `GET /api/v1/guilds/{guildId}/members/{userId}`
pub fn get_instance_member(
    api: &AppApi,
    instance_base: &str,
    guild_id: &str,
    user_id: &str,
) -> Result<InstanceMemberResponse, ApiError> {
    let mut args = serde_json::Map::new();
    args.insert("guildId".into(), to_json(&guild_id));
    args.insert("userId".into(), to_json(&user_id));
    let response = api.execute_args_body(
        "instanceApi.getInstanceMember#1",
        &Value::Object(args),
        Target::Instance(instance_base),
        None,
    )?;
    response.json()
}

/// `DELETE /api/v1/guilds/{guildId}/members/{userId}`
pub fn kick_instance_member(
    api: &AppApi,
    instance_base: &str,
    guild_id: &str,
    user_id: &str,
    reason: Option<&str>,
) -> Result<(), ApiError> {
    let mut args = serde_json::Map::new();
    args.insert("guildId".into(), to_json(&guild_id));
    args.insert("userId".into(), to_json(&user_id));
    if let Some(value) = reason {
        args.insert("reason".into(), to_json(&value));
    }
    let response = api.execute_args_body(
        "instanceApi.kickInstanceMember#1",
        &Value::Object(args),
        Target::Instance(instance_base),
        None,
    )?;
    response.json::<serde_json::Value>().map(|_| ())
}

/// `PUT /api/v1/guilds/{guildId}/bans/{userId}`
pub fn ban_instance_member(
    api: &AppApi,
    instance_base: &str,
    guild_id: &str,
    user_id: &str,
    data: Option<&BanInstanceMemberData>,
) -> Result<(), ApiError> {
    let mut args = serde_json::Map::new();
    args.insert("guildId".into(), to_json(&guild_id));
    args.insert("userId".into(), to_json(&user_id));
    if let Some(value) = data {
        args.insert("data".into(), to_json(&value));
    }
    let response = api.execute_args_body(
        "instanceApi.banInstanceMember#1",
        &Value::Object(args),
        Target::Instance(instance_base),
        None,
    )?;
    response.json::<serde_json::Value>().map(|_| ())
}

/// `DELETE /api/v1/guilds/{guildId}/bans/{userId}`
pub fn unban_instance_member(api: &AppApi, instance_base: &str, guild_id: &str, user_id: &str) -> Result<(), ApiError> {
    let mut args = serde_json::Map::new();
    args.insert("guildId".into(), to_json(&guild_id));
    args.insert("userId".into(), to_json(&user_id));
    let response = api.execute_args_body(
        "instanceApi.unbanInstanceMember#1",
        &Value::Object(args),
        Target::Instance(instance_base),
        None,
    )?;
    response.json::<serde_json::Value>().map(|_| ())
}

/// `GET /api/v1/guilds/{guildId}/roles`
pub fn get_instance_roles(
    api: &AppApi,
    instance_base: &str,
    guild_id: &str,
) -> Result<Vec<InstanceRoleResponse>, ApiError> {
    let mut args = serde_json::Map::new();
    args.insert("guildId".into(), to_json(&guild_id));
    let response = api.execute_args_body(
        "instanceApi.getInstanceRoles#1",
        &Value::Object(args),
        Target::Instance(instance_base),
        None,
    )?;
    response.json()
}

/// `POST /api/v1/guilds/{guildId}/roles`
pub fn create_instance_role(
    api: &AppApi,
    instance_base: &str,
    guild_id: &str,
    data: &CreateInstanceRoleData,
) -> Result<crate::rest::guilds::RoleResponse, ApiError> {
    let mut args = serde_json::Map::new();
    args.insert("guildId".into(), to_json(&guild_id));
    args.insert("data".into(), to_json(&data));
    let response = api.execute_args_body(
        "instanceApi.createInstanceRole#1",
        &Value::Object(args),
        Target::Instance(instance_base),
        None,
    )?;
    response.json()
}

/// `PATCH /api/v1/guilds/{guildId}/roles/{roleId}`
pub fn update_instance_role(
    api: &AppApi,
    instance_base: &str,
    guild_id: &str,
    role_id: &str,
    data: &UpdateInstanceRoleData,
) -> Result<crate::rest::guilds::RoleResponse, ApiError> {
    let mut args = serde_json::Map::new();
    args.insert("guildId".into(), to_json(&guild_id));
    args.insert("roleId".into(), to_json(&role_id));
    args.insert("data".into(), to_json(&data));
    let response = api.execute_args_body(
        "instanceApi.updateInstanceRole#1",
        &Value::Object(args),
        Target::Instance(instance_base),
        None,
    )?;
    response.json()
}

/// `DELETE /api/v1/guilds/{guildId}/roles/{roleId}`
pub fn delete_instance_role(api: &AppApi, instance_base: &str, guild_id: &str, role_id: &str) -> Result<(), ApiError> {
    let mut args = serde_json::Map::new();
    args.insert("guildId".into(), to_json(&guild_id));
    args.insert("roleId".into(), to_json(&role_id));
    let response = api.execute_args_body(
        "instanceApi.deleteInstanceRole#1",
        &Value::Object(args),
        Target::Instance(instance_base),
        None,
    )?;
    response.json::<serde_json::Value>().map(|_| ())
}

/// `PUT /api/v1/guilds/{guildId}/members/{userId}/roles/{roleId}`
pub fn add_instance_member_role(
    api: &AppApi,
    instance_base: &str,
    guild_id: &str,
    user_id: &str,
    role_id: &str,
) -> Result<(), ApiError> {
    let mut args = serde_json::Map::new();
    args.insert("guildId".into(), to_json(&guild_id));
    args.insert("userId".into(), to_json(&user_id));
    args.insert("roleId".into(), to_json(&role_id));
    let response = api.execute_args_body(
        "instanceApi.addInstanceMemberRole#1",
        &Value::Object(args),
        Target::Instance(instance_base),
        None,
    )?;
    response.json::<serde_json::Value>().map(|_| ())
}

/// `DELETE /api/v1/guilds/{guildId}/members/{userId}/roles/{roleId}`
pub fn remove_instance_member_role(
    api: &AppApi,
    instance_base: &str,
    guild_id: &str,
    user_id: &str,
    role_id: &str,
) -> Result<(), ApiError> {
    let mut args = serde_json::Map::new();
    args.insert("guildId".into(), to_json(&guild_id));
    args.insert("userId".into(), to_json(&user_id));
    args.insert("roleId".into(), to_json(&role_id));
    let response = api.execute_args_body(
        "instanceApi.removeInstanceMemberRole#1",
        &Value::Object(args),
        Target::Instance(instance_base),
        None,
    )?;
    response.json::<serde_json::Value>().map(|_| ())
}

/// `POST /api/v1/channels/{channelId}/invites`
pub fn create_instance_invite(
    api: &AppApi,
    instance_base: &str,
    channel_id: &str,
    data: Option<&CreateInstanceInviteData>,
) -> Result<InstanceInviteResponse, ApiError> {
    let mut args = serde_json::Map::new();
    args.insert("channelId".into(), to_json(&channel_id));
    if let Some(value) = data {
        args.insert("data".into(), to_json(&value));
    }
    let response = api.execute_args_body(
        "instanceApi.createInstanceInvite#1",
        &Value::Object(args),
        Target::Instance(instance_base),
        None,
    )?;
    response.json()
}

/// `GET /api/v1/guilds/{guildId}/invites`
pub fn get_instance_invites(
    api: &AppApi,
    instance_base: &str,
    guild_id: &str,
) -> Result<Vec<InstanceInviteResponse>, ApiError> {
    let mut args = serde_json::Map::new();
    args.insert("guildId".into(), to_json(&guild_id));
    let response = api.execute_args_body(
        "instanceApi.getInstanceInvites#1",
        &Value::Object(args),
        Target::Instance(instance_base),
        None,
    )?;
    response.json()
}

/// `DELETE /api/v1/invites/{code}`
pub fn delete_instance_invite(api: &AppApi, instance_base: &str, code: &str) -> Result<(), ApiError> {
    let mut args = serde_json::Map::new();
    args.insert("code".into(), to_json(&code));
    let response = api.execute_args_body(
        "instanceApi.deleteInstanceInvite#1",
        &Value::Object(args),
        Target::Instance(instance_base),
        None,
    )?;
    response.json::<serde_json::Value>().map(|_| ())
}

/// `POST /api/v1/channels/{channelId}/typing`
pub fn send_instance_typing(api: &AppApi, instance_base: &str, channel_id: &str) -> Result<(), ApiError> {
    let mut args = serde_json::Map::new();
    args.insert("channelId".into(), to_json(&channel_id));
    let response = api.execute_args_body(
        "instanceApi.sendInstanceTyping#1",
        &Value::Object(args),
        Target::Instance(instance_base),
        None,
    )?;
    response.json::<serde_json::Value>().map(|_| ())
}

/// `GET /api/v1/guilds/{guildId}/messages/search`
pub fn search_instance_messages(
    api: &AppApi,
    instance_base: &str,
    guild_id: &str,
    params: &SearchInstanceMessagesParams,
) -> Result<InstanceSearchResult, ApiError> {
    let mut args = serde_json::Map::new();
    args.insert("guildId".into(), to_json(&guild_id));
    args.insert("params".into(), to_json(&params));
    let response = api.execute_args_body(
        "instanceApi.searchInstanceMessages#1",
        &Value::Object(args),
        Target::Instance(instance_base),
        None,
    )?;
    response.json()
}
