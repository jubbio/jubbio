use crate::app_api::react::Target;
use crate::app_api::{ApiError, AppApi};
use crate::rest::{flatten, to_json};
use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct ListScheduledMessagesResponse {
    #[serde(deserialize_with = "crate::rest::lenient::or_default")]
    pub items: Vec<ScheduledMessage>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_int"
    )]
    pub limit: Option<i64>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct ScheduledMessage {
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub id: String,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub channel_id: String,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub content: String,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub scheduled_at: String,
    #[serde(deserialize_with = "crate::rest::lenient::or_default")]
    pub status: ScheduledMessageStatus,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub error_code: String,
    /// Set once the message was created (after it was sent).
    #[serde(deserialize_with = "crate::rest::lenient::opt_string")]
    pub message_id: Option<String>,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub created_at: String,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub updated_at: String,
}

/// `POST` and `PATCH` answer `{ item }`.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct ScheduledMessageItem {
    pub item: ScheduledMessage,
}

/// One of: "pending", "sending", "sent", "failed", "cancelled".
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum ScheduledMessageStatus {
    #[serde(rename = "pending")]
    Pending,
    #[serde(rename = "sending")]
    Sending,
    #[serde(rename = "sent")]
    Sent,
    #[serde(rename = "failed")]
    Failed,
    #[serde(rename = "cancelled")]
    Cancelled,
    /// A value this client does not know.
    #[default]
    #[serde(other)]
    Other,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct ScheduleInput {
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub channel_id: String,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub content: String,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub scheduled_at: String,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub request_id: String,
}

/// `GET /api/v1/scheduled-messages`
pub fn list_scheduled_messages(api: &AppApi) -> Result<ListScheduledMessagesResponse, ApiError> {
    let mut args = serde_json::Map::new();
    let response = api.execute_args_body(
        "scheduledMessages.listScheduledMessages#1",
        &Value::Object(args),
        Target::Gateway,
        None,
    )?;
    response.json()
}

/// `PATCH /api/v1/scheduled-messages/{id}`
pub fn update_scheduled_message(
    api: &AppApi,
    input: &ScheduleInput,
    id: Option<&str>,
) -> Result<ScheduledMessageItem, ApiError> {
    let mut args = serde_json::Map::new();
    args.insert("input".into(), to_json(&input));
    if let Some(value) = id {
        args.insert("id".into(), to_json(&value));
    }
    let response = api.execute_args_body(
        "scheduledMessages.saveScheduledMessage#1",
        &Value::Object(args),
        Target::Gateway,
        None,
    )?;
    response.json()
}

/// `POST /api/v1/scheduled-messages`
pub fn create_scheduled_message(
    api: &AppApi,
    input: &ScheduleInput,
    id: Option<&str>,
) -> Result<ScheduledMessageItem, ApiError> {
    let mut args = serde_json::Map::new();
    args.insert("input".into(), to_json(&input));
    if let Some(value) = id {
        args.insert("id".into(), to_json(&value));
    }
    let response = api.execute_args_body(
        "scheduledMessages.saveScheduledMessage#2",
        &Value::Object(args),
        Target::Gateway,
        None,
    )?;
    response.json()
}

/// `DELETE /api/v1/scheduled-messages/{id}`
pub fn cancel_scheduled_message(api: &AppApi, id: &str) -> Result<(), ApiError> {
    let mut args = serde_json::Map::new();
    args.insert("id".into(), to_json(&id));
    let response = api.execute_args_body(
        "scheduledMessages.cancelScheduledMessage#1",
        &Value::Object(args),
        Target::Gateway,
        None,
    )?;
    response.json()
}
