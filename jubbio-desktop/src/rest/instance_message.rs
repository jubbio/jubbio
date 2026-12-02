use crate::app_api::react::Target;
use crate::app_api::{ApiError, AppApi};
use crate::rest::{flatten, to_json};
use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct GetInstanceChannelMessagesOpts {
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_bool"
    )]
    pub force: Option<bool>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct GetInstanceGuildMembersOpts {
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_bool"
    )]
    pub force: Option<bool>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub exclude: Option<String>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub include: Option<String>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub cursor: Option<String>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_bool"
    )]
    pub flat: Option<bool>,
    #[serde(
        rename = "channelId",
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub channel_id: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct GetInstanceGuildMembersResponse {
    pub page_info: serde_json::Value,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub presence_groups: Option<Vec<crate::rest::guilds::GuildMembersResponsePresenceGroups>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub members: Option<Vec<crate::rest::guilds::GuildMemberListItem>>,
}

/// `GET /api/v1/guilds/{guildId}/channels/{channelId}/messages`
pub fn get_instance_channel_messages(
    api: &AppApi,
    instance_base: &str,
    guild_id: &str,
    channel_id: &str,
    params: Option<&crate::rest::message::GetMessagesParams>,
    opts: Option<&GetInstanceChannelMessagesOpts>,
) -> Result<crate::rest::message::GetChannelMessagesResponse, ApiError> {
    let mut args = serde_json::Map::new();
    args.insert("guildId".into(), to_json(&guild_id));
    args.insert("channelId".into(), to_json(&channel_id));
    if let Some(value) = params {
        args.insert("params".into(), to_json(&value));
    }
    if let Some(value) = opts {
        args.insert("_opts".into(), to_json(&value));
    }
    let response = api.execute_args_body(
        "instanceMessage.getInstanceChannelMessages#1",
        &Value::Object(args),
        Target::Instance(instance_base),
        None,
    )?;
    response.json()
}

/// `POST /api/v1/guilds/{guildId}/channels/{channelId}/messages`
pub fn send_instance_channel_message_with_uploads(
    api: &AppApi,
    instance_base: &str,
    guild_id: &str,
    channel_id: &str,
    payload: &crate::rest::message::SendMessagePayload,
    direct: Option<&serde_json::Value>,
) -> Result<crate::rest::message::ApiMessageItem, ApiError> {
    let mut args = serde_json::Map::new();
    args.insert("guildId".into(), to_json(&guild_id));
    args.insert("channelId".into(), to_json(&channel_id));
    args.insert("payload".into(), to_json(&payload));
    if let Some(value) = direct {
        args.insert("direct".into(), value.clone());
    }
    let response = api.execute_args_body(
        "instanceMessage.sendInstanceChannelMessage#1",
        &Value::Object(args),
        Target::Instance(instance_base),
        None,
    )?;
    response.json()
}

/// `POST /api/v1/guilds/{guildId}/channels/{channelId}/messages`
pub fn send_instance_channel_message_multipart(
    api: &AppApi,
    instance_base: &str,
    guild_id: &str,
    channel_id: &str,
    payload: &crate::rest::message::SendMessagePayload,
) -> Result<crate::rest::message::ApiMessageItem, ApiError> {
    let mut args = serde_json::Map::new();
    args.insert("guildId".into(), to_json(&guild_id));
    args.insert("channelId".into(), to_json(&channel_id));
    args.insert("payload".into(), to_json(&payload));
    let response = api.execute_args_body(
        "instanceMessage.sendInstanceChannelMessage#2",
        &Value::Object(args),
        Target::Instance(instance_base),
        None,
    )?;
    response.json()
}

/// `POST /api/v1/guilds/{guildId}/channels/{channelId}/messages`
pub fn send_instance_channel_message(
    api: &AppApi,
    instance_base: &str,
    guild_id: &str,
    channel_id: &str,
    payload: &crate::rest::message::SendMessagePayload,
) -> Result<crate::rest::message::ApiMessageItem, ApiError> {
    let mut args = serde_json::Map::new();
    args.insert("guildId".into(), to_json(&guild_id));
    args.insert("channelId".into(), to_json(&channel_id));
    args.insert("payload".into(), to_json(&payload));
    let response = api.execute_args_body(
        "instanceMessage.sendInstanceChannelMessage#3",
        &Value::Object(args),
        Target::Instance(instance_base),
        None,
    )?;
    response.json()
}

/// `PATCH /api/v1/guilds/{guildId}/channels/{channelId}/messages/{messageId}`
pub fn edit_instance_channel_message(
    api: &AppApi,
    instance_base: &str,
    guild_id: &str,
    channel_id: &str,
    message_id: &str,
    payload: &crate::rest::message::EditMessagePayload,
) -> Result<crate::rest::message::ApiMessageItem, ApiError> {
    let mut args = serde_json::Map::new();
    args.insert("guildId".into(), to_json(&guild_id));
    args.insert("channelId".into(), to_json(&channel_id));
    args.insert("messageId".into(), to_json(&message_id));
    args.insert("payload".into(), to_json(&payload));
    let response = api.execute_args_body(
        "instanceMessage.editInstanceChannelMessage#1",
        &Value::Object(args),
        Target::Instance(instance_base),
        None,
    )?;
    response.json()
}

/// `DELETE /api/v1/guilds/{guildId}/channels/{channelId}/messages/{messageId}`
pub fn delete_instance_channel_message(
    api: &AppApi,
    instance_base: &str,
    guild_id: &str,
    channel_id: &str,
    message_id: &str,
) -> Result<(), ApiError> {
    let mut args = serde_json::Map::new();
    args.insert("guildId".into(), to_json(&guild_id));
    args.insert("channelId".into(), to_json(&channel_id));
    args.insert("messageId".into(), to_json(&message_id));
    let response = api.execute_args_body(
        "instanceMessage.deleteInstanceChannelMessage#1",
        &Value::Object(args),
        Target::Instance(instance_base),
        None,
    )?;
    response.json::<serde_json::Value>().map(|_| ())
}

/// `POST /api/v1/guilds/{guildId}/channels/{channelId}/messages/{messageId}/pin`
pub fn pin_instance_channel_message(
    api: &AppApi,
    instance_base: &str,
    guild_id: &str,
    channel_id: &str,
    message_id: &str,
) -> Result<crate::rest::message::ApiMessageItem, ApiError> {
    let mut args = serde_json::Map::new();
    args.insert("guildId".into(), to_json(&guild_id));
    args.insert("channelId".into(), to_json(&channel_id));
    args.insert("messageId".into(), to_json(&message_id));
    let response = api.execute_args_body(
        "instanceMessage.pinInstanceChannelMessage#1",
        &Value::Object(args),
        Target::Instance(instance_base),
        None,
    )?;
    response.json()
}

/// `DELETE /api/v1/guilds/{guildId}/channels/{channelId}/messages/{messageId}/pin`
pub fn unpin_instance_channel_message(
    api: &AppApi,
    instance_base: &str,
    guild_id: &str,
    channel_id: &str,
    message_id: &str,
) -> Result<crate::rest::message::ApiMessageItem, ApiError> {
    let mut args = serde_json::Map::new();
    args.insert("guildId".into(), to_json(&guild_id));
    args.insert("channelId".into(), to_json(&channel_id));
    args.insert("messageId".into(), to_json(&message_id));
    let response = api.execute_args_body(
        "instanceMessage.unpinInstanceChannelMessage#1",
        &Value::Object(args),
        Target::Instance(instance_base),
        None,
    )?;
    response.json()
}

/// `GET /api/v1/guilds/{guildId}/members/channel/{channelId}`
pub fn get_instance_guild_members(
    api: &AppApi,
    instance_base: &str,
    guild_id: &str,
    opts: Option<&GetInstanceGuildMembersOpts>,
) -> Result<GetInstanceGuildMembersResponse, ApiError> {
    let mut args = serde_json::Map::new();
    args.insert("guildId".into(), to_json(&guild_id));
    if let Some(value) = opts {
        args.insert("opts".into(), to_json(&value));
    }
    let response = api.execute_args_body(
        "instanceMessage.getInstanceGuildMembers#1",
        &Value::Object(args),
        Target::Instance(instance_base),
        None,
    )?;
    response.json()
}
