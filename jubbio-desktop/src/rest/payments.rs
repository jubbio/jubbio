use crate::app_api::react::Target;
use crate::app_api::{ApiError, AppApi};
use crate::rest::{flatten, to_json};
use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct CheckoutResult {
    #[serde(deserialize_with = "crate::rest::lenient::or_default")]
    pub status: CheckoutResultStatus,
    #[serde(deserialize_with = "crate::rest::lenient::or_default")]
    pub kind: CheckoutResultKind,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_float"
    )]
    pub amount: Option<f64>,
}

/// One of: "success", "pending", "failure".
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum CheckoutResultStatus {
    #[serde(rename = "success")]
    Success,
    #[serde(rename = "pending")]
    Pending,
    #[serde(rename = "failure")]
    Failure,
    /// A value this client does not know.
    #[default]
    #[serde(other)]
    Other,
}

/// One of: "subscription", "fuel", "donate".
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum CheckoutResultKind {
    #[serde(rename = "subscription")]
    Subscription,
    #[serde(rename = "fuel")]
    Fuel,
    #[serde(rename = "donate")]
    Donate,
    /// A value this client does not know.
    #[default]
    #[serde(other)]
    Other,
}

/// `GET /api/v1/auth/subscriptions/checkout-result/{receipt}`
pub fn get_checkout_result(api: &AppApi, receipt: &str) -> Result<CheckoutResult, ApiError> {
    let mut args = serde_json::Map::new();
    args.insert("receipt".into(), to_json(&receipt));
    let response = api.execute_args_body(
        "payments.getCheckoutResult#1",
        &Value::Object(args),
        Target::Gateway,
        None,
    )?;
    response.json()
}
