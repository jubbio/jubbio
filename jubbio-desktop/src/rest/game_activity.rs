use crate::app_api::react::Target;
use crate::app_api::{ApiError, AppApi};
use crate::rest::{flatten, to_json};
use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct ProcessCatalogResponse {
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub version: String,
    #[serde(deserialize_with = "crate::rest::lenient::or_default")]
    pub names: Vec<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct DetectBatchResponse {
    #[serde(deserialize_with = "crate::rest::lenient::or_default")]
    pub detected: std::collections::HashMap<String, DetectedGame>,
    #[serde(deserialize_with = "crate::rest::lenient::or_default")]
    pub undetected: Vec<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct DetectedGame {
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub id: i64,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub name: String,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub slug: String,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub icon_url: Option<String>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub cover_url: Option<String>,
    #[serde(deserialize_with = "crate::rest::lenient::or_default")]
    pub genres: Vec<String>,
    #[serde(deserialize_with = "crate::rest::lenient::or_default")]
    pub platforms: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    /// Kept as sent: a rule set with anything unexpected in it must be refused, not trimmed.
    pub verification_rules: Option<serde_json::Value>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct GameSettingsResponse {
    #[serde(deserialize_with = "crate::rest::lenient::bool")]
    pub show_activity: bool,
    #[serde(deserialize_with = "crate::rest::lenient::or_default")]
    pub game_settings: Vec<GameSetting>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct GameSetting {
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub game_id: i64,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub name: String,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub icon_url: Option<String>,
    #[serde(deserialize_with = "crate::rest::lenient::bool")]
    pub show_in_status: bool,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct SuggestMappingResponse {
    #[serde(deserialize_with = "crate::rest::lenient::bool")]
    pub success: bool,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub message: String,
    #[serde(deserialize_with = "crate::rest::lenient::or_default")]
    pub data: SuggestMappingResponseData,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct SuggestMappingResponseData {
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub process_name: String,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub game_name: String,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub status: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct GameActivityAPISearchGamesResponse {
    #[serde(deserialize_with = "crate::rest::lenient::or_default")]
    pub games: Vec<GameSearchResult>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct GameSearchResult {
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub id: i64,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub name: String,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub slug: String,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub icon_url: Option<String>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub cover_url: Option<String>,
    #[serde(deserialize_with = "crate::rest::lenient::or_default")]
    pub genres: Vec<String>,
    #[serde(deserialize_with = "crate::rest::lenient::or_default")]
    pub platforms: Vec<String>,
}

/// `GET /api/v1/games/process-catalog`
pub fn get_process_catalog(api: &AppApi, platform: Option<&str>) -> Result<ProcessCatalogResponse, ApiError> {
    let mut args = serde_json::Map::new();
    if let Some(value) = platform {
        args.insert("platform".into(), to_json(&value));
    }
    let response = api.execute_args_body(
        "gameActivity.GameActivityAPI.getProcessCatalog#1",
        &Value::Object(args),
        Target::Gateway,
        None,
    )?;
    response.json()
}

/// `POST /api/v1/games/detect-batch`
pub fn detect_batch(
    api: &AppApi,
    processes: &[String],
    platform: Option<&str>,
    game_names: Option<&std::collections::HashMap<String, String>>,
) -> Result<DetectBatchResponse, ApiError> {
    let mut args = serde_json::Map::new();
    args.insert("processes".into(), to_json(&processes));
    if let Some(value) = platform {
        args.insert("platform".into(), to_json(&value));
    }
    if let Some(value) = game_names {
        args.insert("gameNames".into(), to_json(&value));
    }
    let response = api.execute_args_body(
        "gameActivity.GameActivityAPI.detectBatch#1",
        &Value::Object(args),
        Target::Gateway,
        None,
    )?;
    response.json()
}

/// `GET /api/v1/games/settings`
pub fn get_settings(api: &AppApi) -> Result<GameSettingsResponse, ApiError> {
    let mut args = serde_json::Map::new();
    let response = api.execute_args_body(
        "gameActivity.GameActivityAPI.getSettings#1",
        &Value::Object(args),
        Target::Gateway,
        None,
    )?;
    response.json()
}

/// `PATCH /api/v1/games/settings/toggle`
pub fn toggle_activity(api: &AppApi, show_activity: bool) -> Result<(), ApiError> {
    let mut args = serde_json::Map::new();
    args.insert("showActivity".into(), to_json(&show_activity));
    let response = api.execute_args_body(
        "gameActivity.GameActivityAPI.toggleActivity#1",
        &Value::Object(args),
        Target::Gateway,
        None,
    )?;
    response.json::<serde_json::Value>().map(|_| ())
}

/// `PATCH /api/v1/games/settings/{gameId}`
pub fn toggle_game_visibility(api: &AppApi, game_id: i64, show_in_status: bool) -> Result<(), ApiError> {
    let mut args = serde_json::Map::new();
    args.insert("gameId".into(), to_json(&game_id));
    args.insert("showInStatus".into(), to_json(&show_in_status));
    let response = api.execute_args_body(
        "gameActivity.GameActivityAPI.toggleGameVisibility#1",
        &Value::Object(args),
        Target::Gateway,
        None,
    )?;
    response.json::<serde_json::Value>().map(|_| ())
}

/// `POST /api/v1/games/suggest-mapping`
pub fn suggest_mapping(
    api: &AppApi,
    process_name: &str,
    game_id: i64,
    platform: Option<&str>,
) -> Result<SuggestMappingResult, ApiError> {
    let mut args = serde_json::Map::new();
    args.insert("processName".into(), to_json(&process_name));
    args.insert("gameId".into(), to_json(&game_id));
    if let Some(value) = platform {
        args.insert("platform".into(), to_json(&value));
    }
    let response = api.execute_args_body(
        "gameActivity.GameActivityAPI.suggestMapping#1",
        &Value::Object(args),
        Target::Gateway,
        None,
    )?;
    response.json()
}

/// `GET /api/v1/games/search`
pub fn search_games(
    api: &AppApi,
    query: &str,
    limit: Option<i64>,
) -> Result<GameActivityAPISearchGamesResponse, ApiError> {
    let mut args = serde_json::Map::new();
    args.insert("query".into(), to_json(&query));
    if let Some(value) = limit {
        args.insert("limit".into(), to_json(&value));
    }
    let response = api.execute_args_body(
        "gameActivity.GameActivityAPI.searchGames#1",
        &Value::Object(args),
        Target::Gateway,
        None,
    )?;
    response.json()
}

/// `game.controller.js suggestMapping`: a new suggestion answers process_name/game_name/status, a vote only game_name.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct SuggestMappingResult {
    #[serde(deserialize_with = "crate::rest::lenient::bool")]
    pub success: bool,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub message: String,
    #[serde(default, skip_serializing_if = "Option::is_none", deserialize_with = "crate::rest::lenient::opt_string")]
    pub process_name: Option<String>,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub game_name: String,
    #[serde(default, skip_serializing_if = "Option::is_none", deserialize_with = "crate::rest::lenient::opt_string")]
    pub status: Option<String>,
}
