use crate::app_api::react::Target;
use crate::app_api::{ApiError, AppApi};
use crate::rest::{flatten, to_json};
use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct ForumThreadReadState {
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub channel_id: String,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub last_read_message_id: Option<String>,
    #[serde(deserialize_with = "crate::rest::lenient::bool")]
    pub has_unread: bool,
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub unread_count: i64,
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub mention_count: i64,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub guild_id: String,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub forum_channel_id: String,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub post_id: String,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub name: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct ReadStateEntry {
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub channel_id: String,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub last_read_message_id: Option<String>,
    #[serde(deserialize_with = "crate::rest::lenient::bool")]
    pub has_unread: bool,
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub unread_count: i64,
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub mention_count: i64,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct AcknowledgeMessageResponse {
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub channel_id: String,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub last_read_message_id: Option<String>,
    #[serde(deserialize_with = "crate::rest::lenient::bool")]
    pub success: bool,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_int"
    )]
    pub unread_count: Option<i64>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_int"
    )]
    pub mention_count: Option<i64>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct ChannelUnreadResponse {
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub channel_id: String,
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub unread_count: i64,
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub mention_count: i64,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub last_read_message_id: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct GuildUnreadSummaryResponse {
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub guild_id: String,
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub total_unread: i64,
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub total_mentions: i64,
    #[serde(deserialize_with = "crate::rest::lenient::or_default")]
    pub channels: Vec<ChannelUnreadSummaryItem>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct ChannelUnreadSummaryItem {
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub channel_id: String,
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub unread_count: i64,
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub mention_count: i64,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub last_read_message_id: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct GuildNotificationSettings {
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub guild_id: String,
    pub notification_level: NotificationLevel,
    #[serde(deserialize_with = "crate::rest::lenient::bool")]
    pub suppress_everyone: bool,
    #[serde(deserialize_with = "crate::rest::lenient::bool")]
    pub suppress_roles: bool,
    #[serde(deserialize_with = "crate::rest::lenient::bool")]
    pub muted: bool,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub mute_until: Option<String>,
    #[serde(deserialize_with = "crate::rest::lenient::bool")]
    pub mobile_push: bool,
}

pub type NotificationLevel = i64;

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct UpdateGuildSettingsRequest {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub notification_level: Option<NotificationLevel>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_bool"
    )]
    pub suppress_everyone: Option<bool>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_bool"
    )]
    pub suppress_roles: Option<bool>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_bool"
    )]
    pub muted: Option<bool>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub mute_until: Option<String>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_bool"
    )]
    pub mobile_push: Option<bool>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct ChannelNotificationSettings {
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub channel_id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub notification_level: Option<NotificationLevel>,
    #[serde(deserialize_with = "crate::rest::lenient::bool")]
    pub muted: bool,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub mute_until: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct UpdateChannelNotificationRequest {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub notification_level: Option<NotificationLevel>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_bool"
    )]
    pub muted: Option<bool>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub mute_until: Option<String>,
}
