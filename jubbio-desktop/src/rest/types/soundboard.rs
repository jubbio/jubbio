use crate::app_api::react::Target;
use crate::app_api::{ApiError, AppApi};
use crate::rest::{flatten, to_json};
use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct GuildSound {
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub id: String,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub guild_id: String,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub name: String,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub sound_url: String,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub image_url: String,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub emoji: String,
    #[serde(deserialize_with = "crate::rest::lenient::float")]
    pub volume: f64,
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub duration_ms: i64,
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub creator_id: i64,
    #[serde(deserialize_with = "crate::rest::lenient::bool")]
    pub available: bool,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct GuildSoundCreatePayload {
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub name: String,
    pub sound: crate::rest::Upload,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub image: Option<crate::rest::Upload>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub emoji: Option<String>,
    #[serde(deserialize_with = "crate::rest::lenient::float")]
    pub volume: f64,
    #[serde(rename = "durationMs", default, deserialize_with = "crate::rest::lenient::int")]
    pub duration_ms: i64,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct GuildSoundUpdatePayload {
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub name: Option<String>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub emoji: Option<String>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_float"
    )]
    pub volume: Option<f64>,
}
