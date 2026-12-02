use crate::app_api::react::Target;
use crate::app_api::{ApiError, AppApi};
use crate::rest::{flatten, to_json};
use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct MentionableUser {
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub id: i64,
    #[serde(default, deserialize_with = "crate::rest::lenient::opt_string")]
    pub username: Option<String>,
    #[serde(default, deserialize_with = "crate::rest::lenient::opt_string")]
    pub display_name: Option<String>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub avatar_url: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct MentionablesResponse {
    #[serde(deserialize_with = "crate::rest::lenient::or_default")]
    pub users: Vec<MentionableUser>,
    #[serde(deserialize_with = "crate::rest::lenient::or_default")]
    pub roles: Vec<MentionableRole>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct MentionableRole {
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub id: String,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub name: String,
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub color: i64,
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub position: i64,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct SlashCommandInteractionResponse {
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub id: String,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub application_id: String,
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub r#type: i64,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub token: String,
    #[serde(deserialize_with = "crate::rest::lenient::or_default")]
    pub command: SlashCommandInteractionResponseCommand,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct SlashCommandInteractionResponseCommand {
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub id: String,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub name: String,
}
