use crate::app_api::react::Target;
use crate::app_api::{ApiError, AppApi};
use crate::rest::{flatten, to_json};
use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct ContactPayload {
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub name: String,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub email: String,
    #[serde(deserialize_with = "crate::rest::lenient::or_default")]
    pub subject: ItemContactSubject,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub message: String,
}

/// One of: "general", "bug_report", "feature_request", "account_issue", "partnership", "other".
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum ItemContactSubject {
    #[serde(rename = "general")]
    General,
    #[serde(rename = "bug_report")]
    BugReport,
    #[serde(rename = "feature_request")]
    FeatureRequest,
    #[serde(rename = "account_issue")]
    AccountIssue,
    #[serde(rename = "partnership")]
    Partnership,
    #[serde(rename = "other")]
    Other2,
    /// A value this client does not know.
    #[default]
    #[serde(other)]
    Other,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct ContactResponse {
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub code: String,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub message: String,
    #[serde(deserialize_with = "crate::rest::lenient::or_default")]
    pub data: ContactResponseData,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct ContactResponseData {
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub id: String,
}

/// `POST /api/v1/contact`
pub fn send_contact_message(api: &AppApi, payload: &ContactPayload) -> Result<ContactSent, ApiError> {
    let mut args = serde_json::Map::new();
    args.insert("payload".into(), to_json(&payload));
    let response = api.execute_args_body(
        "contact.sendContactMessage#1",
        &Value::Object(args),
        Target::Gateway,
        None,
    )?;
    response.json()
}

/// `contact.controller.js submitContactMessage`: `sendSuccess('CONTACT_MESSAGE_SENT', { id })`.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct ContactSent {
    #[serde(deserialize_with = "crate::rest::lenient::bool")]
    pub success: bool,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub message: String,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub id: String,
}
