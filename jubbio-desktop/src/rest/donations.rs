use crate::app_api::react::Target;
use crate::app_api::{ApiError, AppApi};
use crate::rest::{flatten, to_json};
use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct DonationInitPayload {
    #[serde(deserialize_with = "crate::rest::lenient::float")]
    pub amount: f64,
    #[serde(deserialize_with = "crate::rest::lenient::or_default")]
    pub currency: DonationInitPayloadCurrency,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_bool"
    )]
    pub recurring: Option<bool>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub email: Option<String>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub message: Option<String>,
}

/// One of: "TRY", "USD", "EUR".
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum DonationInitPayloadCurrency {
    #[serde(rename = "TRY")]
    TRY,
    #[serde(rename = "USD")]
    USD,
    #[serde(rename = "EUR")]
    EUR,
    /// A value this client does not know.
    #[default]
    #[serde(other)]
    Other,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct DonationInitResponse {
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub code: String,
    #[serde(rename = "donationId", default, deserialize_with = "crate::rest::lenient::int")]
    pub donation_id: i64,
    #[serde(deserialize_with = "crate::rest::lenient::float")]
    pub amount: f64,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub currency: String,
    #[serde(deserialize_with = "crate::rest::lenient::bool")]
    pub recurring: bool,
    #[serde(
        rename = "checkoutFormContent",
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub checkout_form_content: Option<String>,
    #[serde(
        rename = "paymentPageUrl",
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub payment_page_url: Option<String>,
}

/// `POST /api/v1/auth/donations`
pub fn init_donation(api: &AppApi, payload: &DonationInitPayload) -> Result<DonationInitResponse, ApiError> {
    let mut args = serde_json::Map::new();
    args.insert("payload".into(), to_json(&payload));
    let response = api.execute_args_body("donations.initDonation#1", &Value::Object(args), Target::Gateway, None)?;
    response.json()
}
