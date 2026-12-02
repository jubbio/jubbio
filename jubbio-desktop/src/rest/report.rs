use crate::app_api::react::Target;
use crate::app_api::{ApiError, AppApi};
use crate::rest::{flatten, to_json};
use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct ReportMessagePayload {
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub reported_user_id: String,
    #[serde(deserialize_with = "crate::rest::lenient::or_default")]
    pub reason: ItemReportReason,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub description: Option<String>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub guild_id: Option<String>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub channel_id: Option<String>,
}

/// One of: "spam", "harassment", "hate_speech", "nsfw", "underage", "self_harm", "violence", "impersonation", "other".
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum ItemReportReason {
    #[serde(rename = "spam")]
    Spam,
    #[serde(rename = "harassment")]
    Harassment,
    #[serde(rename = "hate_speech")]
    HateSpeech,
    #[serde(rename = "nsfw")]
    Nsfw,
    #[serde(rename = "underage")]
    Underage,
    #[serde(rename = "self_harm")]
    SelfHarm,
    #[serde(rename = "violence")]
    Violence,
    #[serde(rename = "impersonation")]
    Impersonation,
    #[serde(rename = "other")]
    Other2,
    /// A value this client does not know.
    #[default]
    #[serde(other)]
    Other,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct ReportUserPayload {
    #[serde(deserialize_with = "crate::rest::lenient::or_default")]
    pub reason: ItemReportReason,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub description: Option<String>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub guild_id: Option<String>,
}

/// `POST /api/v1/reports/messages/{messageId}`
pub fn report_message(api: &AppApi, message_id: &str, payload: &ReportMessagePayload) -> Result<(), ApiError> {
    let mut args = serde_json::Map::new();
    args.insert("messageId".into(), to_json(&message_id));
    args.insert("payload".into(), to_json(&payload));
    let response = api.execute_args_body("report.reportMessage#1", &Value::Object(args), Target::Gateway, None)?;
    response.json::<serde_json::Value>().map(|_| ())
}

/// `POST /api/v1/reports/users/{userId}`
pub fn report_user(api: &AppApi, user_id: &str, payload: &ReportUserPayload) -> Result<(), ApiError> {
    let mut args = serde_json::Map::new();
    args.insert("userId".into(), to_json(&user_id));
    args.insert("payload".into(), to_json(&payload));
    let response = api.execute_args_body("report.reportUser#1", &Value::Object(args), Target::Gateway, None)?;
    response.json::<serde_json::Value>().map(|_| ())
}
