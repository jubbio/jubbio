use crate::app_api::react::Target;
use crate::app_api::{ApiError, AppApi};
use crate::rest::{flatten, to_json};
use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct AcknowledgeGuildChannelsResponse {
    #[serde(deserialize_with = "crate::rest::lenient::bool")]
    pub success: bool,
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub channels_acked: i64,
}

/// `POST /api/v1/guilds/{guildId}/channels/{channelId}/messages/{messageId}/ack`
pub fn acknowledge_message(
    api: &AppApi,
    guild_id: &str,
    channel_id: &str,
    message_id: &str,
    manual: Option<bool>,
) -> Result<crate::rest::types::unread::AcknowledgeMessageResponse, ApiError> {
    let mut args = serde_json::Map::new();
    args.insert("guildId".into(), to_json(&guild_id));
    args.insert("channelId".into(), to_json(&channel_id));
    args.insert("messageId".into(), to_json(&message_id));
    if let Some(value) = manual {
        args.insert("manual".into(), to_json(&value));
    }
    let response = api.execute_args_body(
        "unread.acknowledgeMessage#1",
        &Value::Object(args),
        Target::Gateway,
        None,
    )?;
    response.json()
}

/// `POST /api/v1/dm/{channelId}/messages/{messageId}/ack`
pub fn acknowledge_dm_message(
    api: &AppApi,
    channel_id: &str,
    message_id: Option<&str>,
) -> Result<crate::rest::types::unread::AcknowledgeMessageResponse, ApiError> {
    let mut args = serde_json::Map::new();
    args.insert("channelId".into(), to_json(&channel_id));
    if let Some(value) = message_id {
        args.insert("messageId".into(), to_json(&value));
    }
    let response = api.execute_args_body(
        "unread.acknowledgeDMMessage#1",
        &Value::Object(args),
        Target::Gateway,
        None,
    )?;
    response.json()
}

/// `POST /api/v1/guilds/{guildId}/ack`
pub fn acknowledge_guild_channels(
    api: &AppApi,
    guild_id: &str,
    channel_ids: &[String],
) -> Result<AcknowledgeGuildChannelsResponse, ApiError> {
    let mut args = serde_json::Map::new();
    args.insert("guildId".into(), to_json(&guild_id));
    args.insert("channelIds".into(), to_json(&channel_ids));
    let response = api.execute_args_body(
        "unread.acknowledgeGuildChannels#1",
        &Value::Object(args),
        Target::Gateway,
        None,
    )?;
    response.json()
}

/// `GET /api/v1/guilds/{guildId}/channels/{channelId}/unread`
pub fn get_channel_unread(
    api: &AppApi,
    guild_id: &str,
    channel_id: &str,
) -> Result<crate::rest::types::unread::ChannelUnreadResponse, ApiError> {
    let mut args = serde_json::Map::new();
    args.insert("guildId".into(), to_json(&guild_id));
    args.insert("channelId".into(), to_json(&channel_id));
    let response = api.execute_args_body("unread.getChannelUnread#1", &Value::Object(args), Target::Gateway, None)?;
    response.json()
}

/// `GET /api/v1/guilds/{guildId}/unread-summary`
pub fn get_guild_unread_summary(
    api: &AppApi,
    guild_id: &str,
) -> Result<crate::rest::types::unread::GuildUnreadSummaryResponse, ApiError> {
    let mut args = serde_json::Map::new();
    args.insert("guildId".into(), to_json(&guild_id));
    let response = api.execute_args_body(
        "unread.getGuildUnreadSummary#1",
        &Value::Object(args),
        Target::Gateway,
        None,
    )?;
    response.json()
}

/// `GET /api/v1/users/@me/guilds/{guildId}/settings`
pub fn get_guild_notification_settings(
    api: &AppApi,
    guild_id: &str,
) -> Result<crate::rest::types::unread::GuildNotificationSettings, ApiError> {
    let mut args = serde_json::Map::new();
    args.insert("guildId".into(), to_json(&guild_id));
    let response = api.execute_args_body(
        "unread.getGuildNotificationSettings#1",
        &Value::Object(args),
        Target::Gateway,
        None,
    )?;
    response.json()
}

/// `PATCH /api/v1/users/@me/guilds/{guildId}/settings`
pub fn update_guild_notification_settings(
    api: &AppApi,
    guild_id: &str,
    settings: &crate::rest::types::unread::UpdateGuildSettingsRequest,
) -> Result<crate::rest::types::unread::GuildNotificationSettings, ApiError> {
    let mut args = serde_json::Map::new();
    args.insert("guildId".into(), to_json(&guild_id));
    args.insert("settings".into(), to_json(&settings));
    let response = api.execute_args_body(
        "unread.updateGuildNotificationSettings#1",
        &Value::Object(args),
        Target::Gateway,
        None,
    )?;
    response.json()
}

/// `GET /api/v1/channels/{guildId}/{channelId}/notification-settings`
pub fn get_channel_notification_settings(
    api: &AppApi,
    guild_id: &str,
    channel_id: &str,
) -> Result<crate::rest::types::unread::ChannelNotificationSettings, ApiError> {
    let mut args = serde_json::Map::new();
    args.insert("guildId".into(), to_json(&guild_id));
    args.insert("channelId".into(), to_json(&channel_id));
    let response = api.execute_args_body(
        "unread.getChannelNotificationSettings#1",
        &Value::Object(args),
        Target::Gateway,
        None,
    )?;
    response.json()
}

/// `PATCH /api/v1/channels/{guildId}/{channelId}/notification-settings`
pub fn update_channel_notification_settings(
    api: &AppApi,
    guild_id: &str,
    channel_id: &str,
    settings: &crate::rest::types::unread::UpdateChannelNotificationRequest,
) -> Result<crate::rest::types::unread::ChannelNotificationSettings, ApiError> {
    let mut args = serde_json::Map::new();
    args.insert("guildId".into(), to_json(&guild_id));
    args.insert("channelId".into(), to_json(&channel_id));
    args.insert("settings".into(), to_json(&settings));
    let response = api.execute_args_body(
        "unread.updateChannelNotificationSettings#1",
        &Value::Object(args),
        Target::Gateway,
        None,
    )?;
    response.json()
}

/// `DELETE /api/v1/channels/{guildId}/{channelId}/notification-settings`
pub fn delete_channel_notification_settings(api: &AppApi, guild_id: &str, channel_id: &str) -> Result<(), ApiError> {
    let mut args = serde_json::Map::new();
    args.insert("guildId".into(), to_json(&guild_id));
    args.insert("channelId".into(), to_json(&channel_id));
    let response = api.execute_args_body(
        "unread.deleteChannelNotificationSettings#1",
        &Value::Object(args),
        Target::Gateway,
        None,
    )?;
    response.json::<serde_json::Value>().map(|_| ())
}
