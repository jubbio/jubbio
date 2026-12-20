use crate::app_api::react::Target;
use crate::app_api::{ApiError, AppApi};
use crate::rest::{flatten, to_json};
use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct GetUserFuelParams {
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_int"
    )]
    pub page: Option<i64>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_int"
    )]
    pub limit: Option<i64>,
}

/// One of: "small", "medium", "large".
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum ItemFuelPackSize {
    #[serde(rename = "small")]
    Small,
    #[serde(rename = "medium")]
    Medium,
    #[serde(rename = "large")]
    Large,
    /// A value this client does not know.
    #[default]
    #[serde(other)]
    Other,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct FuelCheckoutResponse {
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub code: String,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub token: String,
    #[serde(
        rename = "checkoutFormContent",
        default,
        deserialize_with = "crate::rest::lenient::string"
    )]
    pub checkout_form_content: String,
    #[serde(
        rename = "paymentPageUrl",
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub payment_page_url: Option<String>,
    #[serde(rename = "packSize", default, deserialize_with = "crate::rest::lenient::or_default")]
    pub pack_size: ItemFuelPackSize,
    #[serde(rename = "fuelAmount", default, deserialize_with = "crate::rest::lenient::float")]
    pub fuel_amount: f64,
    #[serde(deserialize_with = "crate::rest::lenient::float")]
    pub price: f64,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub currency: String,
    #[serde(
        rename = "billingPeriod",
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub billing_period: Option<String>,
}

/// `GET /api/v1/users/@me/fuel`
pub fn get_user_fuel(
    api: &AppApi,
    params: Option<&GetUserFuelParams>,
) -> Result<crate::rest::types::fuel::UserFuelState, ApiError> {
    let mut args = serde_json::Map::new();
    if let Some(value) = params {
        args.insert("params".into(), to_json(&value));
    }
    let response = api.execute_args_body("fuel.getUserFuel#1", &Value::Object(args), Target::Gateway, None)?;
    response.json()
}

/// `GET /api/v1/guilds/{guildId}/fuel-status`
pub fn get_guild_fuel_status(
    api: &AppApi,
    guild_id: &str,
) -> Result<crate::rest::types::fuel::GuildFuelStatus, ApiError> {
    let mut args = serde_json::Map::new();
    args.insert("guildId".into(), to_json(&guild_id));
    let response = api.execute_args_body("fuel.getGuildFuelStatus#1", &Value::Object(args), Target::Gateway, None)?;
    response.json()
}

/// `GET /api/v1/guilds/{guildId}/boosters`
pub fn get_guild_boosters(
    api: &AppApi,
    guild_id: &str,
) -> Result<Vec<crate::rest::types::fuel::GuildBooster>, ApiError> {
    let mut args = serde_json::Map::new();
    args.insert("guildId".into(), to_json(&guild_id));
    let response = api.execute_args_body("fuel.getGuildBoosters#1", &Value::Object(args), Target::Gateway, None)?;
    response.json()
}

/// `POST /api/v1/guilds/{guildId}/fuel/place`
pub fn place_fuel(
    api: &AppApi,
    guild_id: &str,
    payload: &crate::rest::types::fuel::PlaceFuelPayload,
) -> Result<crate::rest::types::fuel::PlaceFuelResponse, ApiError> {
    let mut args = serde_json::Map::new();
    args.insert("guildId".into(), to_json(&guild_id));
    args.insert("payload".into(), to_json(&payload));
    let response = api.execute_args_body("fuel.placeFuel#1", &Value::Object(args), Target::Gateway, None)?;
    response.json()
}

/// `POST /api/v1/auth/subscriptions/subscribe/fuel-pack`
pub fn initialize_fuel_pack_checkout(
    api: &AppApi,
    pack_size: &ItemFuelPackSize,
) -> Result<FuelCheckoutResponse, ApiError> {
    let mut args = serde_json::Map::new();
    args.insert("packSize".into(), to_json(&pack_size));
    let response = api.execute_args_body(
        "fuel.initializeFuelPackCheckout#1",
        &Value::Object(args),
        Target::Gateway,
        None,
    )?;
    response.json()
}

/// `POST /api/v1/auth/subscriptions/subscribe/fuel-subscription`
pub fn initialize_fuel_subscription_checkout(
    api: &AppApi,
    pack_size: &ItemFuelPackSize,
) -> Result<FuelCheckoutResponse, ApiError> {
    let mut args = serde_json::Map::new();
    args.insert("packSize".into(), to_json(&pack_size));
    let response = api.execute_args_body(
        "fuel.initializeFuelSubscriptionCheckout#1",
        &Value::Object(args),
        Target::Gateway,
        None,
    )?;
    response.json()
}

/// `PATCH /api/v1/users/@me/fuel/{placementId}/renewal`
pub fn set_fuel_auto_renew(api: &AppApi, placement_id: &str, enabled: bool) -> Result<(), ApiError> {
    let args = serde_json::json!({ "placementId": placement_id, "payload": { "auto_renew": enabled } });
    api.execute_args_body("fuel.setFuelAutoRenew#1", &args, Target::Gateway, None)?;
    Ok(())
}

pub fn dismiss_fuel_reminder(api: &AppApi, placement_id: &str) -> Result<(), ApiError> {
    let args = serde_json::json!({ "placementId": placement_id });
    api.execute_args_body("fuel.dismissFuelReminder#1", &args, Target::Gateway, None)?;
    Ok(())
}

pub fn withdraw_fuel(api: &AppApi, placement_id: &str) -> Result<(), ApiError> {
    let args = serde_json::json!({ "placementId": placement_id });
    api.execute_args_body("fuel.withdrawFuel#1", &args, Target::Gateway, None)?;
    Ok(())
}

pub fn transfer_fuel(api: &AppApi, placement_id: &str, guild_id: &str) -> Result<(), ApiError> {
    let args = serde_json::json!({ "placementId": placement_id, "payload": { "guild_id": guild_id } });
    api.execute_args_body("fuel.transferFuel#1", &args, Target::Gateway, None)?;
    Ok(())
}
