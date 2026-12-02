use crate::app_api::react::Target;
use crate::app_api::{ApiError, AppApi};
use crate::rest::{flatten, to_json};
use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct GuildEmoji {
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub id: String,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub name: String,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub image_url: String,
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub creator_id: i64,
    #[serde(deserialize_with = "crate::rest::lenient::bool")]
    pub animated: bool,
    #[serde(deserialize_with = "crate::rest::lenient::bool")]
    pub available: bool,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct GuildEmojiUpdatePayload {
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub name: String,
}
