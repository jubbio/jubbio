use crate::app_api::react::Target;
use crate::app_api::{ApiError, AppApi};
use crate::rest::{flatten, to_json};
use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct UseInstanceServerDataReturn {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub guild: Option<crate::rest::stores::instance_store::InstanceGuild>,
    #[serde(rename = "serverName", default, deserialize_with = "crate::rest::lenient::string")]
    pub server_name: String,
    #[serde(
        rename = "avatarUrl",
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub avatar_url: Option<String>,
    #[serde(
        rename = "bannerUrl",
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub banner_url: Option<String>,
    #[serde(deserialize_with = "crate::rest::lenient::or_default")]
    pub channels: Vec<crate::rest::stores::instance_store::InstanceChannel>,
    #[serde(
        rename = "categoriesData",
        default,
        deserialize_with = "crate::rest::lenient::or_default"
    )]
    pub categories_data: Vec<CategoryData>,
    #[serde(rename = "channelsLoading", default, deserialize_with = "crate::rest::lenient::bool")]
    pub channels_loading: bool,
    #[serde(
        rename = "groupedMembers",
        default,
        deserialize_with = "crate::rest::lenient::or_default"
    )]
    pub grouped_members: Vec<crate::rest::stores::instance_store::InstancePresenceGroup>,
    #[serde(rename = "loadingMembers", default, deserialize_with = "crate::rest::lenient::bool")]
    pub loading_members: bool,
    #[serde(rename = "membersReady", default, deserialize_with = "crate::rest::lenient::bool")]
    pub members_ready: bool,
    #[serde(
        rename = "activeChannelId",
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub active_channel_id: Option<String>,
    #[serde(rename = "isLoading", default, deserialize_with = "crate::rest::lenient::bool")]
    pub is_loading: bool,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub error: Option<String>,
    #[serde(rename = "instanceUrl", default, deserialize_with = "crate::rest::lenient::string")]
    pub instance_url: String,
    #[serde(rename = "instanceName", default, deserialize_with = "crate::rest::lenient::string")]
    pub instance_name: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct CategoryData {
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub category_id: String,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub category_name: String,
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub category_position: i64,
    #[serde(deserialize_with = "crate::rest::lenient::or_default")]
    pub channels: Vec<crate::rest::stores::instance_store::InstanceChannel>,
}

/// `GET /api/v1/guilds/{guildId}`
pub fn get_guild(
    api: &AppApi,
    instance_base: Option<&str>,
    instance_id: &str,
    guild_id: &str,
) -> Result<UseInstanceServerDataReturn, ApiError> {
    let mut args = serde_json::Map::new();
    args.insert("instanceId".into(), to_json(&instance_id));
    args.insert("guildId".into(), to_json(&guild_id));
    let response = api.execute_args_body(
        "src/hooks/useInstanceServerData.ts.useInstanceServerData.fetchData#1",
        &Value::Object(args),
        match instance_base {
            Some(base) => Target::Instance(base),
            None => Target::Gateway,
        },
        None,
    )?;
    response.json()
}

/// `GET /api/v1/guilds/{guildId}/channels`
pub fn list_channels(
    api: &AppApi,
    instance_base: Option<&str>,
    instance_id: &str,
    guild_id: &str,
) -> Result<UseInstanceServerDataReturn, ApiError> {
    let mut args = serde_json::Map::new();
    args.insert("instanceId".into(), to_json(&instance_id));
    args.insert("guildId".into(), to_json(&guild_id));
    let response = api.execute_args_body(
        "src/hooks/useInstanceServerData.ts.useInstanceServerData.fetchData#2",
        &Value::Object(args),
        match instance_base {
            Some(base) => Target::Instance(base),
            None => Target::Gateway,
        },
        None,
    )?;
    response.json()
}

/// `GET /api/v1/guilds/{guildId}/members`
pub fn list_members(
    api: &AppApi,
    instance_base: Option<&str>,
    instance_id: &str,
    guild_id: &str,
) -> Result<UseInstanceServerDataReturn, ApiError> {
    let mut args = serde_json::Map::new();
    args.insert("instanceId".into(), to_json(&instance_id));
    args.insert("guildId".into(), to_json(&guild_id));
    let response = api.execute_args_body(
        "src/hooks/useInstanceServerData.ts.useInstanceServerData.fetchMembers#1",
        &Value::Object(args),
        match instance_base {
            Some(base) => Target::Instance(base),
            None => Target::Gateway,
        },
        None,
    )?;
    response.json()
}
