use crate::app_api::react::Target;
use crate::app_api::{ApiError, AppApi};
use crate::rest::{flatten, to_json};
use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct GetDiscoveryCategoriesOptions {
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_bool"
    )]
    pub selectable: Option<bool>,
}

/// `GET /api/v1/discovery/categories`
pub fn get_discovery_categories(
    api: &AppApi,
    options: Option<&GetDiscoveryCategoriesOptions>,
) -> Result<Vec<crate::rest::types::discovery::DiscoveryCategory>, ApiError> {
    let mut args = serde_json::Map::new();
    if let Some(value) = options {
        args.insert("options".into(), to_json(&value));
    }
    let response = api.execute_args_body(
        "discovery.getDiscoveryCategories#1",
        &Value::Object(args),
        Target::Gateway,
        None,
    )?;
    response.json()
}

/// `GET /api/v1/discovery/search`
pub fn search_discovery_guilds(
    api: &AppApi,
    query: &str,
    cursor: Option<&str>,
) -> Result<crate::rest::types::discovery::DiscoveryResponse, ApiError> {
    let mut args = serde_json::Map::new();
    args.insert("query".into(), to_json(&query));
    if let Some(value) = cursor {
        args.insert("cursor".into(), to_json(&value));
    }
    let response = api.execute_args_body(
        "discovery.searchDiscoveryGuilds#1",
        &Value::Object(args),
        Target::Gateway,
        None,
    )?;
    response.json()
}

/// `GET /api/v1/discovery`
pub fn get_discovery_guilds(
    api: &AppApi,
    category_id: Option<&str>,
    cursor: Option<&str>,
) -> Result<crate::rest::types::discovery::DiscoveryResponse, ApiError> {
    let mut args = serde_json::Map::new();
    if let Some(value) = category_id {
        args.insert("categoryId".into(), to_json(&value));
    }
    if let Some(value) = cursor {
        args.insert("cursor".into(), to_json(&value));
    }
    let response = api.execute_args_body(
        "discovery.getDiscoveryGuilds#1",
        &Value::Object(args),
        Target::Gateway,
        None,
    )?;
    response.json()
}

/// `POST /api/v1/discovery/guilds/{guildId}/report`
pub fn report_discovery_guild(
    api: &AppApi,
    guild_id: &str,
    payload: &crate::rest::types::discovery::ReportGuildPayload,
) -> Result<(), ApiError> {
    let mut args = serde_json::Map::new();
    args.insert("guildId".into(), to_json(&guild_id));
    args.insert("payload".into(), to_json(&payload));
    let response = api.execute_args_body(
        "discovery.reportDiscoveryGuild#1",
        &Value::Object(args),
        Target::Gateway,
        None,
    )?;
    response.json::<serde_json::Value>().map(|_| ())
}

/// `GET /api/v1/guilds/{guildId}/settings/general`
pub fn get_guild_discovery_settings(
    api: &AppApi,
    guild_id: &str,
) -> Result<crate::rest::types::discovery::GuildDiscoverySettingsData, ApiError> {
    let mut args = serde_json::Map::new();
    args.insert("guildId".into(), to_json(&guild_id));
    let response = api.execute_args_body(
        "discovery.getGuildDiscoverySettings#1",
        &Value::Object(args),
        Target::Gateway,
        None,
    )?;
    response.json()
}

/// `PUT /api/v1/guilds/{guildId}/discovery/category`
pub fn update_guild_discovery_category(
    api: &AppApi,
    guild_id: &str,
    category_id: Option<&str>,
) -> Result<(), ApiError> {
    let mut args = serde_json::Map::new();
    args.insert("guildId".into(), to_json(&guild_id));
    if let Some(value) = category_id {
        args.insert("categoryId".into(), to_json(&value));
    }
    let response = api.execute_args_body(
        "discovery.updateGuildDiscoveryCategory#1",
        &Value::Object(args),
        Target::Gateway,
        None,
    )?;
    response.json::<serde_json::Value>().map(|_| ())
}

/// `GET /api/v1/guilds/{guildId}/discovery/eligibility`
pub fn get_guild_discovery_eligibility(
    api: &AppApi,
    guild_id: &str,
) -> Result<crate::rest::types::discovery::DiscoveryEligibility, ApiError> {
    let mut args = serde_json::Map::new();
    args.insert("guildId".into(), to_json(&guild_id));
    let response = api.execute_args_body(
        "discovery.getGuildDiscoveryEligibility#1",
        &Value::Object(args),
        Target::Gateway,
        None,
    )?;
    response.json()
}

/// `GET /api/v1/discovery/featured`
pub fn get_featured_guilds(api: &AppApi) -> Result<crate::rest::types::discovery::FeaturedGuildsResponse, ApiError> {
    let mut args = serde_json::Map::new();
    let response = api.execute_args_body(
        "discovery.getFeaturedGuilds#1",
        &Value::Object(args),
        Target::Gateway,
        None,
    )?;
    response.json()
}
