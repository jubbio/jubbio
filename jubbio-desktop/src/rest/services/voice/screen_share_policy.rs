use crate::app_api::react::Target;
use crate::app_api::{ApiError, AppApi};
use crate::rest::{flatten, to_json};
use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct ScreenSharePolicy {
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub tier: String,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub source: String,
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub max_width: i64,
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub max_height: i64,
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub max_fps: i64,
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub max_bitrate_kbps: i64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub camera: Option<CameraPolicy>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub data: Option<ScreenSharePolicyData>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_bool"
    )]
    pub success: Option<bool>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct CameraPolicy {
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub max_width: i64,
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub max_height: i64,
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub max_fps: i64,
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub max_bitrate_kbps: i64,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct ScreenSharePolicyData {
    #[serde(deserialize_with = "crate::rest::lenient::or_default")]
    pub camera: ScreenSharePolicyDataCamera,
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub max_bitrate_kbps: i64,
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub max_fps: i64,
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub max_height: i64,
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub max_width: i64,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub source: String,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub tier: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct ScreenSharePolicyDataCamera {
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub tier: String,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub source: String,
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub max_width: i64,
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub max_height: i64,
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub max_fps: i64,
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub max_bitrate_kbps: i64,
}

/// `GET /api/v1/voice/screenshare-policy/{guildId || '@me'}`
pub fn fetch_screen_share_policy(
    api: &AppApi,
    guild_id: Option<&str>,
    force: Option<bool>,
) -> Result<ScreenSharePolicy, ApiError> {
    let mut args = serde_json::Map::new();
    if let Some(value) = guild_id {
        args.insert("guildId".into(), to_json(&value));
    }
    if let Some(value) = force {
        args.insert("force".into(), to_json(&value));
    }
    let response = api.execute_args_body(
        "src/services/voice/screenSharePolicy.ts.fetchScreenSharePolicy#1",
        &Value::Object(args),
        Target::Gateway,
        None,
    )?;
    response.json()
}
