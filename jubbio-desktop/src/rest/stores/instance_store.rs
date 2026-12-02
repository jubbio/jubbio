use crate::app_api::react::Target;
use crate::app_api::{ApiError, AppApi};
use crate::rest::{flatten, to_json};
use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct InstanceMessage {
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub id: String,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub content: String,
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub author_id: i64,
    #[serde(deserialize_with = "crate::rest::lenient::or_default")]
    pub author: InstanceMessageAuthor,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub channel_id: String,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub guild_id: String,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub created_at: String,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub edited_at: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub attachments: Option<Vec<InstanceMessageAttachments>>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub reply_to_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reply_to: Option<InstanceMessageReplyTo>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reactions: Option<Vec<InstanceMessageReactions>>,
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
pub struct InstanceMessageAttachments {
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
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct InstanceMessageReplyTo {
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub id: String,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub content: String,
    #[serde(deserialize_with = "crate::rest::lenient::or_default")]
    pub author: InstanceMessageReplyToAuthor,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct InstanceMessageReplyToAuthor {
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
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct InstanceMessageReactions {
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub emoji: String,
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub count: i64,
    #[serde(deserialize_with = "crate::rest::lenient::bool")]
    pub me: bool,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct InstanceGuild {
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
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_int"
    )]
    pub member_count: Option<i64>,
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
    pub banner_url: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct InstanceChannel {
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub id: String,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub name: String,
    #[serde(deserialize_with = "crate::rest::lenient::or_default")]
    pub r#type: InstanceChannelType,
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
    pub category_name: Option<String>,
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
}

/// One of: "text", "voice", "announcement", "forum", "stage".
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum InstanceChannelType {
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
pub struct InstancePresenceGroup {
    #[serde(deserialize_with = "crate::rest::lenient::or_default")]
    pub status: InstancePresenceGroupStatus,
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
    pub members: Vec<InstanceMember>,
}

/// One of: "online", "idle", "dnd", "offline".
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum InstancePresenceGroupStatus {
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
pub struct InstanceMember {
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
    pub status: InstanceMemberStatus,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub roles: Option<Vec<InstanceMemberRoles>>,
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
pub enum InstanceMemberStatus {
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
pub struct InstanceMemberRoles {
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
pub struct JoinedInstance {
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub id: String,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub name: String,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub url: String,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub icon_url: Option<String>,
    #[serde(deserialize_with = "crate::rest::lenient::or_default")]
    pub role: JoinedInstanceRole,
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub member_count: i64,
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub online_count: i64,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub joined_at: String,
}

/// One of: "owner", "admin", "member".
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum JoinedInstanceRole {
    #[serde(rename = "owner")]
    Owner,
    #[serde(rename = "admin")]
    Admin,
    #[serde(rename = "member")]
    Member,
    /// A value this client does not know.
    #[default]
    #[serde(other)]
    Other,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct InstanceChannelMessage {
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub id: String,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub content: String,
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub author_id: i64,
    #[serde(deserialize_with = "crate::rest::lenient::or_default")]
    pub author: InstanceChannelMessageAuthor,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub channel_id: String,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub guild_id: String,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub created_at: String,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub edited_at: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub attachments: Option<Vec<InstanceChannelMessageAttachments>>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub reply_to_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reply_to: Option<InstanceChannelMessageReplyTo>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reactions: Option<Vec<InstanceChannelMessageReactions>>,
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
pub struct InstanceChannelMessageAuthor {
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
pub struct InstanceChannelMessageAttachments {
    pub id: serde_json::Value,
    pub filename: serde_json::Value,
    pub url: serde_json::Value,
    pub content_type: serde_json::Value,
    pub size: serde_json::Value,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct InstanceChannelMessageReplyTo {
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub id: String,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub content: String,
    #[serde(deserialize_with = "crate::rest::lenient::or_default")]
    pub author: InstanceChannelMessageReplyToAuthor,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct InstanceChannelMessageReplyToAuthor {
    pub id: serde_json::Value,
    pub username: serde_json::Value,
    pub display_name: serde_json::Value,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct InstanceChannelMessageReactions {
    pub emoji: serde_json::Value,
    pub count: serde_json::Value,
    pub me: serde_json::Value,
}

/// `GET /api/v1/federation/instances/joined`
pub fn load_instances(
    api: &AppApi,
    set: &serde_json::Value,
    get: &serde_json::Value,
) -> Result<JoinedInstancesResponse, ApiError> {
    let mut args = serde_json::Map::new();
    args.insert("set".into(), to_json(&set));
    args.insert("get".into(), to_json(&get));
    let response = api.execute_args_body(
        "src/stores/instanceStore.ts.loadInstances#1",
        &Value::Object(args),
        Target::Gateway,
        None,
    )?;
    response.json()
}

/// `GET /api/v1/guilds`
pub fn load_instance_guilds(
    api: &AppApi,
    instance_base: &str,
    set: &serde_json::Value,
    get: &serde_json::Value,
) -> Result<Vec<crate::rest::guilds::ListGuildsResponseItem>, ApiError> {
    let mut args = serde_json::Map::new();
    args.insert("set".into(), to_json(&set));
    args.insert("get".into(), to_json(&get));
    let response = api.execute_args_body(
        "src/stores/instanceStore.ts.loadInstanceGuilds#1",
        &Value::Object(args),
        Target::Instance(instance_base),
        None,
    )?;
    response.json()
}

/// `GET /api/v1/guilds/{guildId}`
pub fn get_guild(
    api: &AppApi,
    instance_base: &str,
    set: &serde_json::Value,
    get: &serde_json::Value,
    guild_id: Option<&serde_json::Value>,
) -> Result<crate::rest::guilds::Guild, ApiError> {
    let mut args = serde_json::Map::new();
    args.insert("set".into(), to_json(&set));
    args.insert("get".into(), to_json(&get));
    if let Some(value) = guild_id {
        args.insert("guildId".into(), value.clone());
    }
    let response = api.execute_args_body(
        "src/stores/instanceStore.ts.loadGuildData#1",
        &Value::Object(args),
        Target::Instance(instance_base),
        None,
    )?;
    response.json()
}

/// `GET /api/v1/guilds/{guildId}/channels`
pub fn list_channels(
    api: &AppApi,
    instance_base: &str,
    set: &serde_json::Value,
    get: &serde_json::Value,
    guild_id: Option<&serde_json::Value>,
) -> Result<crate::rest::channels::GetGuildChannelsResponse, ApiError> {
    let mut args = serde_json::Map::new();
    args.insert("set".into(), to_json(&set));
    args.insert("get".into(), to_json(&get));
    if let Some(value) = guild_id {
        args.insert("guildId".into(), value.clone());
    }
    let response = api.execute_args_body(
        "src/stores/instanceStore.ts.loadGuildData#2",
        &Value::Object(args),
        Target::Instance(instance_base),
        None,
    )?;
    response.json()
}

/// `GET /api/v1/guilds/{guildId}/members`
pub fn load_guild_members(
    api: &AppApi,
    instance_base: &str,
    set: &serde_json::Value,
    get: &serde_json::Value,
    guild_id: Option<&serde_json::Value>,
) -> Result<crate::rest::guilds::GetGuildMembersResponse, ApiError> {
    let mut args = serde_json::Map::new();
    args.insert("set".into(), to_json(&set));
    args.insert("get".into(), to_json(&get));
    if let Some(value) = guild_id {
        args.insert("guildId".into(), value.clone());
    }
    let response = api.execute_args_body(
        "src/stores/instanceStore.ts.loadGuildMembers#1",
        &Value::Object(args),
        Target::Instance(instance_base),
        None,
    )?;
    response.json()
}

/// `GET /api/v1/guilds/{activeInstanceGuildId}/channels/{channelId}/messages`
pub fn load_channel_messages(
    api: &AppApi,
    instance_base: &str,
    set: &serde_json::Value,
    get: &serde_json::Value,
    active_instance_guild_id: Option<&serde_json::Value>,
    channel_id: Option<&serde_json::Value>,
) -> Result<Vec<InstanceChannelMessage>, ApiError> {
    let mut args = serde_json::Map::new();
    args.insert("set".into(), to_json(&set));
    args.insert("get".into(), to_json(&get));
    if let Some(value) = active_instance_guild_id {
        args.insert("activeInstanceGuildId".into(), value.clone());
    }
    if let Some(value) = channel_id {
        args.insert("channelId".into(), value.clone());
    }
    let response = api.execute_args_body(
        "src/stores/instanceStore.ts.loadChannelMessages#1",
        &Value::Object(args),
        Target::Instance(instance_base),
        None,
    )?;
    response.json()
}

/// `GET /federation/instances/joined`.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct JoinedInstancesResponse {
    #[serde(deserialize_with = "crate::rest::lenient::or_default")]
    pub instances: Vec<JoinedInstance>,
}
