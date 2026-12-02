use crate::app_api::react::Target;
use crate::app_api::{ApiError, AppApi};
use crate::rest::{flatten, to_json};
use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct PartnershipApplyRequest {
    #[serde(deserialize_with = "crate::rest::lenient::or_default")]
    pub partner_type: PartnershipApplyRequestPartnerType,
    #[serde(deserialize_with = "crate::rest::lenient::or_default")]
    pub platforms: Vec<PartnershipApplyRequestPlatforms>,
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub follower_count: i64,
    #[serde(deserialize_with = "crate::rest::lenient::bool")]
    pub has_jubbio_guild: bool,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub guild_id: Option<String>,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub email: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub social_links: Option<Vec<String>>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub reason: Option<String>,
}

/// One of: "community", "content_creator", "corporate".
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum PartnershipApplyRequestPartnerType {
    #[serde(rename = "community")]
    Community,
    #[serde(rename = "content_creator")]
    ContentCreator,
    #[serde(rename = "corporate")]
    Corporate,
    /// A value this client does not know.
    #[default]
    #[serde(other)]
    Other,
}

/// One of: "youtube", "twitch", "discord", "twitter", "instagram", "tiktok", "kick", "other".
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum PartnershipApplyRequestPlatforms {
    #[serde(rename = "youtube")]
    Youtube,
    #[serde(rename = "twitch")]
    Twitch,
    #[serde(rename = "discord")]
    Discord,
    #[serde(rename = "twitter")]
    Twitter,
    #[serde(rename = "instagram")]
    Instagram,
    #[serde(rename = "tiktok")]
    Tiktok,
    #[serde(rename = "kick")]
    Kick,
    #[serde(rename = "other")]
    Other2,
    /// A value this client does not know.
    #[default]
    #[serde(other)]
    Other,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct PartnershipApplyResponse {
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub message: String,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub application_id: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct PartnershipStatusResponse {
    #[serde(deserialize_with = "crate::rest::lenient::bool")]
    pub has_application: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub application: Option<PartnershipStatusResponseApplication>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct PartnershipStatusResponseApplication {
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub id: String,
    #[serde(deserialize_with = "crate::rest::lenient::or_default")]
    pub status: PartnershipStatusResponseApplicationStatus,
    #[serde(deserialize_with = "crate::rest::lenient::or_default")]
    pub partner_type: PartnershipStatusResponseApplicationPartnerType,
    #[serde(deserialize_with = "crate::rest::lenient::or_default")]
    pub platforms: Vec<String>,
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub follower_count: i64,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub email: String,
    #[serde(deserialize_with = "crate::rest::lenient::or_default")]
    pub social_links: Vec<String>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub reason: Option<String>,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub created_at: String,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub reviewed_at: Option<String>,
}

/// One of: "pending", "approved", "rejected".
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum PartnershipStatusResponseApplicationStatus {
    #[serde(rename = "pending")]
    Pending,
    #[serde(rename = "approved")]
    Approved,
    #[serde(rename = "rejected")]
    Rejected,
    /// A value this client does not know.
    #[default]
    #[serde(other)]
    Other,
}

/// One of: "community", "content_creator", "corporate".
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum PartnershipStatusResponseApplicationPartnerType {
    #[serde(rename = "community")]
    Community,
    #[serde(rename = "content_creator")]
    ContentCreator,
    #[serde(rename = "corporate")]
    Corporate,
    /// A value this client does not know.
    #[default]
    #[serde(other)]
    Other,
}

/// `POST /api/v1/partnership/apply`
pub fn apply(api: &AppApi, data: &PartnershipApplyRequest) -> Result<PartnershipApplyResponse, ApiError> {
    let mut args = serde_json::Map::new();
    args.insert("data".into(), to_json(&data));
    let response = api.execute_args_body(
        "partnership.PartnershipAPI.apply#1",
        &Value::Object(args),
        Target::Gateway,
        None,
    )?;
    response.json()
}

/// `GET /api/v1/partnership/status/{guildId}`
pub fn get_status(api: &AppApi, guild_id: &str) -> Result<PartnershipStatusResponse, ApiError> {
    let mut args = serde_json::Map::new();
    args.insert("guildId".into(), to_json(&guild_id));
    let response = api.execute_args_body(
        "partnership.PartnershipAPI.getStatus#1",
        &Value::Object(args),
        Target::Gateway,
        None,
    )?;
    response.json()
}
