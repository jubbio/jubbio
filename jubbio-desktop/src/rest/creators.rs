use crate::app_api::react::Target;
use crate::app_api::{ApiError, AppApi};
use crate::rest::{flatten, to_json};
use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct CreatorSettings {
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub stream_platform: Option<String>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub stream_channel: Option<String>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub stream_thumbnail_url: Option<String>,
    #[serde(deserialize_with = "crate::rest::lenient::bool")]
    pub is_live: bool,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub stream_title: Option<String>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub live_started_at: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct UpdateCreatorSettingsData {
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub stream_platform: Option<String>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub stream_channel: Option<String>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub stream_thumbnail_url: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct GoLiveResponse {
    #[serde(deserialize_with = "crate::rest::lenient::bool")]
    pub is_live: bool,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub stream_title: String,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub live_started_at: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct LiveCreator {
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub guild_id: String,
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
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub stream_platform: Option<String>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub stream_channel: Option<String>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub stream_title: Option<String>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub stream_thumbnail_url: Option<String>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub live_started_at: Option<String>,
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub viewer_count: i64,
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub member_count: i64,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct GetLiveCreatorsResponse {
    #[serde(deserialize_with = "crate::rest::lenient::or_default")]
    pub creators: Vec<GetLiveCreatorsResponseCreatorsItem>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct GetLiveCreatorsResponseCreatorsItem {
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub guild_id: String,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub name: String,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub avatar_url: String,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub stream_platform: String,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub stream_channel: String,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub stream_title: String,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub stream_thumbnail_url: String,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub live_started_at: String,
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub viewer_count: i64,
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub member_count: i64,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct FeaturedCreator {
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub guild_id: String,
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
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub stream_platform: Option<String>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub stream_channel: Option<String>,
    #[serde(deserialize_with = "crate::rest::lenient::bool")]
    pub is_live: bool,
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub member_count: i64,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct GetFeaturedCreatorsResponse {
    #[serde(deserialize_with = "crate::rest::lenient::or_default")]
    pub creators: Vec<GetFeaturedCreatorsResponseCreatorsItem>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct GetFeaturedCreatorsResponseCreatorsItem {
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub stream_channel: String,
    #[serde(deserialize_with = "crate::rest::lenient::bool")]
    pub is_live: bool,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub guild_id: String,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub name: String,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub avatar_url: String,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub stream_platform: String,
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub member_count: i64,
}

/// `GET /api/v1/creators/home`
pub fn get_creator_home(api: &AppApi) -> Result<crate::rest::startup::StartupResponse, ApiError> {
    let mut args = serde_json::Map::new();
    let response = api.execute_args_body("creators.getCreatorHome#1", &Value::Object(args), Target::Gateway, None)?;
    response.json()
}

/// `GET /api/v1/guilds/{guildId}/creators/settings`
pub fn get_creator_settings(api: &AppApi, guild_id: &str) -> Result<CreatorSettings, ApiError> {
    let mut args = serde_json::Map::new();
    args.insert("guildId".into(), to_json(&guild_id));
    let response = api.execute_args_body(
        "creators.getCreatorSettings#1",
        &Value::Object(args),
        Target::Gateway,
        None,
    )?;
    response.json()
}

/// `PATCH /api/v1/guilds/{guildId}/creators/settings`
pub fn update_creator_settings(api: &AppApi, guild_id: &str, data: &UpdateCreatorSettingsData) -> Result<(), ApiError> {
    let mut args = serde_json::Map::new();
    args.insert("guildId".into(), to_json(&guild_id));
    args.insert("data".into(), to_json(&data));
    let response = api.execute_args_body(
        "creators.updateCreatorSettings#1",
        &Value::Object(args),
        Target::Gateway,
        None,
    )?;
    response.json::<serde_json::Value>().map(|_| ())
}

/// `POST /api/v1/guilds/{guildId}/creators/go-live`
pub fn go_live(api: &AppApi, guild_id: &str, title: &str, category: Option<&str>) -> Result<GoLiveResponse, ApiError> {
    let mut args = serde_json::Map::new();
    args.insert("guildId".into(), to_json(&guild_id));
    args.insert("title".into(), to_json(&title));
    if let Some(value) = category {
        args.insert("category".into(), to_json(&value));
    }
    let response = api.execute_args_body("creators.goLive#1", &Value::Object(args), Target::Gateway, None)?;
    response.json()
}

/// `POST /api/v1/guilds/{guildId}/creators/go-offline`
pub fn go_offline(api: &AppApi, guild_id: &str) -> Result<(), ApiError> {
    let mut args = serde_json::Map::new();
    args.insert("guildId".into(), to_json(&guild_id));
    let response = api.execute_args_body("creators.goOffline#1", &Value::Object(args), Target::Gateway, None)?;
    response.json::<serde_json::Value>().map(|_| ())
}

/// `GET /api/v1/creators/live`
pub fn get_live_creators(api: &AppApi) -> Result<GetLiveCreatorsResponse, ApiError> {
    let mut args = serde_json::Map::new();
    let response = api.execute_args_body(
        "creators.getLiveCreators#1",
        &Value::Object(args),
        Target::Gateway,
        None,
    )?;
    response.json()
}

/// `GET /api/v1/creators/featured`
pub fn get_featured_creators(api: &AppApi) -> Result<GetFeaturedCreatorsResponse, ApiError> {
    let mut args = serde_json::Map::new();
    let response = api.execute_args_body(
        "creators.getFeaturedCreators#1",
        &Value::Object(args),
        Target::Gateway,
        None,
    )?;
    response.json()
}
