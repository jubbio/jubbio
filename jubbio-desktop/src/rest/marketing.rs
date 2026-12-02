use crate::app_api::react::Target;
use crate::app_api::{ApiError, AppApi};
use crate::rest::{flatten, to_json};
use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct MarketingAPISubscribeData {
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub email: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct MarketingAPISubscribeResponse {
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub message: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct SubscribeResponse {
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub message: String,
    #[serde(deserialize_with = "crate::rest::lenient::or_default")]
    pub subscription: SubscribeResponseSubscription,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct SubscribeResponseSubscription {
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub email: String,
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub id: i64,
}

/// `POST /api/v1/marketing/subscribe`
pub fn subscribe(api: &AppApi, data: &MarketingAPISubscribeData) -> Result<MarketingAPISubscribeResponse, ApiError> {
    let mut args = serde_json::Map::new();
    args.insert("data".into(), to_json(&data));
    let response = api.execute_args_body(
        "marketing.MarketingAPI.subscribe#1",
        &Value::Object(args),
        Target::Gateway,
        None,
    )?;
    response.json()
}

/// `POST /api/v1/marketing/subscribe`
pub fn subscribe_to_newsletter(api: &AppApi, email: &str) -> Result<SubscribeResponse, ApiError> {
    let mut args = serde_json::Map::new();
    args.insert("email".into(), to_json(&email));
    let response = api.execute_args_body(
        "marketing.subscribeToNewsletter#1",
        &Value::Object(args),
        Target::Gateway,
        None,
    )?;
    response.json()
}
