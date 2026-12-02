use crate::app_api::react::Target;
use crate::app_api::{ApiError, AppApi};
use crate::rest::{flatten, to_json};
use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct BotInstallGuild {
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
    #[serde(deserialize_with = "crate::rest::lenient::bool")]
    pub is_owner: bool,
}

/// `GET /api/v1/guilds`
pub fn fetch_bot_install_guilds(api: &AppApi, token: &str) -> Result<Vec<BotInstallGuild>, ApiError> {
    let mut args = serde_json::Map::new();
    args.insert("token".into(), to_json(&token));
    let response = api.execute_args_body(
        "src/hooks/useBotInstallGuilds.ts.fetchBotInstallGuilds#1",
        &Value::Object(args),
        Target::Gateway,
        None,
    )?;
    response.json()
}
