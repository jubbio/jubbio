use crate::app_api::react::Target;
use crate::app_api::{ApiError, AppApi};
use crate::rest::{flatten, to_json};
use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct ApiPlan {
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_bool"
    )]
    pub is_onetime: Option<bool>,
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub id: i64,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub name: String,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub slug: String,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub description: String,
    #[serde(deserialize_with = "crate::rest::lenient::float")]
    pub price: f64,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub currency: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub interval: Option<ApiPlanInterval>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_int"
    )]
    pub interval_count: Option<i64>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_int"
    )]
    pub billing_months: Option<i64>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub monthly_price: Option<String>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub iyzico_pricing_plan_ref: Option<String>,
    #[serde(deserialize_with = "crate::rest::lenient::bool")]
    pub is_active: bool,
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub trial_days: i64,
    #[serde(deserialize_with = "crate::rest::lenient::or_default")]
    pub features: std::collections::HashMap<String, serde_json::Value>,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub created_at: String,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub updated_at: String,
    #[serde(
        rename = "formattedPrice",
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub formatted_price: Option<String>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub subtotal: Option<String>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub tax: Option<String>,
    #[serde(
        rename = "taxRate",
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub tax_rate: Option<String>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub iyzico_product_ref: Option<String>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_bool"
    )]
    pub is_internal_test: Option<bool>,
}

/// One of: "MONTHLY", "YEARLY".
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum ApiPlanInterval {
    #[serde(rename = "MONTHLY")]
    MONTHLY,
    #[serde(rename = "YEARLY")]
    YEARLY,
    /// A value this client does not know.
    #[default]
    #[serde(other)]
    Other,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct GetPlansResponse {
    #[serde(deserialize_with = "crate::rest::lenient::bool")]
    pub success: bool,
    #[serde(deserialize_with = "crate::rest::lenient::or_default")]
    pub plans: Vec<GetPlansResponsePlansItem>,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub message: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct GetPlansResponsePlansItem {
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub iyzico_pricing_plan_ref: Option<String>,
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub trial_days: i64,
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub billing_months: i64,
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub id: i64,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub name: String,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub slug: String,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub description: String,
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub price: i64,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub currency: String,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub interval: String,
    #[serde(deserialize_with = "crate::rest::lenient::or_default")]
    pub features: GetPlansResponsePlansItemFeatures,
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub interval_count: i64,
    #[serde(deserialize_with = "crate::rest::lenient::bool")]
    pub is_onetime: bool,
    #[serde(deserialize_with = "crate::rest::lenient::bool")]
    pub is_active: bool,
    #[serde(deserialize_with = "crate::rest::lenient::float")]
    pub monthly_price: f64,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct GetPlansResponsePlansItemFeatures {
    #[serde(rename = "profileBanner", default, deserialize_with = "crate::rest::lenient::bool")]
    pub profile_banner: bool,
    #[serde(rename = "serverProfile", default, deserialize_with = "crate::rest::lenient::bool")]
    pub server_profile: bool,
    #[serde(rename = "crossGuildEmoji", default, deserialize_with = "crate::rest::lenient::bool")]
    pub cross_guild_emoji: bool,
    #[serde(deserialize_with = "crate::rest::lenient::bool")]
    pub badge: bool,
    #[serde(rename = "customTheme", default, deserialize_with = "crate::rest::lenient::bool")]
    pub custom_theme: bool,
    #[serde(rename = "profileTheme", default, deserialize_with = "crate::rest::lenient::bool")]
    pub profile_theme: bool,
    #[serde(rename = "uploadLimit", default, deserialize_with = "crate::rest::lenient::string")]
    pub upload_limit: String,
    #[serde(rename = "maxGuilds", default, deserialize_with = "crate::rest::lenient::int")]
    pub max_guilds: i64,
    #[serde(rename = "maxOwnedGuilds", default, deserialize_with = "crate::rest::lenient::int")]
    pub max_owned_guilds: i64,
    #[serde(rename = "maxDMs", default, deserialize_with = "crate::rest::lenient::int")]
    pub max_d_ms: i64,
    #[serde(rename = "maxMessageLength", default, deserialize_with = "crate::rest::lenient::int")]
    pub max_message_length: i64,
    #[serde(rename = "emojiSlots", default, deserialize_with = "crate::rest::lenient::int")]
    pub emoji_slots: i64,
    #[serde(rename = "animatedAvatar", default, deserialize_with = "crate::rest::lenient::bool")]
    pub animated_avatar: bool,
    #[serde(rename = "fuelAmount", default, deserialize_with = "crate::rest::lenient::int")]
    pub fuel_amount: i64,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct SubscribeResponse {
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub code: String,
    #[serde(
        rename = "paymentType",
        default,
        deserialize_with = "crate::rest::lenient::or_default"
    )]
    pub payment_type: SubscribeResponsePaymentType,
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

/// One of: "iyzico", "iyzico_onetime", "gift".
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum SubscribeResponsePaymentType {
    #[serde(rename = "iyzico")]
    Iyzico,
    #[serde(rename = "iyzico_onetime")]
    IyzicoOnetime,
    #[serde(rename = "gift")]
    Gift,
    /// A value this client does not know.
    #[default]
    #[serde(other)]
    Other,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct SubscribeGiftParams {
    #[serde(rename = "planId", default, deserialize_with = "crate::rest::lenient::int")]
    pub plan_id: i64,
    #[serde(
        rename = "recipientUserId",
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_int"
    )]
    pub recipient_user_id: Option<i64>,
    #[serde(
        rename = "recipientUsername",
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub recipient_username: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct GiftSubscribeResponse {
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub code: String,
    #[serde(rename = "paymentType", default, deserialize_with = "crate::rest::lenient::string")]
    pub payment_type: String,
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
    #[serde(rename = "planName", default, deserialize_with = "crate::rest::lenient::string")]
    pub plan_name: String,
    #[serde(rename = "planSlug", default, deserialize_with = "crate::rest::lenient::string")]
    pub plan_slug: String,
    #[serde(rename = "recipientUserId", default, deserialize_with = "crate::rest::lenient::int")]
    pub recipient_user_id: i64,
    #[serde(
        rename = "recipientUsername",
        default,
        deserialize_with = "crate::rest::lenient::string"
    )]
    pub recipient_username: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct CancelResponse {
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub code: String,
    #[serde(deserialize_with = "crate::rest::lenient::bool")]
    pub success: bool,
    #[serde(rename = "cancelledAt", default, deserialize_with = "crate::rest::lenient::string")]
    pub cancelled_at: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct StatusResponse {
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub code: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub subscription: Option<ApiSubscription>,
    #[serde(rename = "testPlan", default, skip_serializing_if = "Option::is_none")]
    pub test_plan: Option<ApiPlan>,
    #[serde(rename = "fuelSubscriptions", default, skip_serializing_if = "Option::is_none")]
    pub fuel_subscriptions: Option<Vec<StatusResponseFuelSubscriptions>>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_bool"
    )]
    pub success: Option<bool>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub message: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct ApiSubscription {
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub id: i64,
    #[serde(deserialize_with = "crate::rest::lenient::or_default")]
    pub plan: ApiSubscriptionPlan,
    #[serde(deserialize_with = "crate::rest::lenient::or_default")]
    pub status: ApiSubscriptionStatus,
    #[serde(deserialize_with = "crate::rest::lenient::or_default")]
    pub source: ApiSubscriptionSource,
    #[serde(
        rename = "autoRenew",
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_bool"
    )]
    pub auto_renew: Option<bool>,
    #[serde(
        rename = "currentPeriodStart",
        default,
        deserialize_with = "crate::rest::lenient::string"
    )]
    pub current_period_start: String,
    #[serde(
        rename = "currentPeriodEnd",
        default,
        deserialize_with = "crate::rest::lenient::string"
    )]
    pub current_period_end: String,
    #[serde(
        rename = "subscribedSince",
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub subscribed_since: Option<String>,
    #[serde(rename = "giftedBy", default)]
    pub gifted_by: serde_json::Value,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct ApiSubscriptionPlan {
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub id: i64,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub name: String,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub slug: String,
}

/// One of: "active", "cancelled", "expired".
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum ApiSubscriptionStatus {
    #[serde(rename = "active")]
    Active,
    #[serde(rename = "cancelled")]
    Cancelled,
    #[serde(rename = "expired")]
    Expired,
    /// A value this client does not know.
    #[default]
    #[serde(other)]
    Other,
}

/// One of: "iyzico", "gift", "gift_purchase", "admin", "free", "google_play", "app_store".
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum ApiSubscriptionSource {
    #[serde(rename = "iyzico")]
    Iyzico,
    #[serde(rename = "gift")]
    Gift,
    #[serde(rename = "gift_purchase")]
    GiftPurchase,
    #[serde(rename = "admin")]
    Admin,
    #[serde(rename = "free")]
    Free,
    #[serde(rename = "google_play")]
    GooglePlay,
    #[serde(rename = "app_store")]
    AppStore,
    /// A value this client does not know.
    #[default]
    #[serde(other)]
    Other,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct StatusResponseFuelSubscriptionsPlan {
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub id: i64,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub name: String,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub slug: String,
    #[serde(rename = "fuelAmount", default, deserialize_with = "crate::rest::lenient::float")]
    pub fuel_amount: f64,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct StatusResponseFuelSubscriptions {
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub id: i64,
    #[serde(deserialize_with = "crate::rest::lenient::or_default")]
    pub status: ApiSubscriptionStatus,
    #[serde(deserialize_with = "crate::rest::lenient::or_default")]
    pub source: ApiSubscriptionSource,
    #[serde(
        rename = "autoRenew",
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_bool"
    )]
    pub auto_renew: Option<bool>,
    #[serde(
        rename = "currentPeriodStart",
        default,
        deserialize_with = "crate::rest::lenient::string"
    )]
    pub current_period_start: String,
    #[serde(
        rename = "currentPeriodEnd",
        default,
        deserialize_with = "crate::rest::lenient::string"
    )]
    pub current_period_end: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub plan: Option<StatusResponseFuelSubscriptionsPlan>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct ApiPayment {
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub id: i64,
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub subscription_id: i64,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub amount: String,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub currency: String,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub status: String,
    // SubscriptionPayment.js and subscription_payments migrations: pending/failed
    // payments have no provider ID or paid_at timestamp.
    pub iyzico_payment_id: Option<String>,
    pub iyzico_payment_ref: Option<String>,
    pub failure_reason: Option<String>,
    pub paid_at: Option<String>,
    pub created_at: Option<String>,
    pub benefit_period_start: Option<String>,
    pub benefit_period_end: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct GetPaymentsResponse {
    #[serde(deserialize_with = "crate::rest::lenient::bool")]
    pub success: bool,
    #[serde(deserialize_with = "crate::rest::lenient::or_default")]
    pub payments: Vec<ApiPayment>,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub message: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct GiftValidation {
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub code: String,
    #[serde(deserialize_with = "crate::rest::lenient::bool")]
    pub valid: bool,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub status: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub plan: Option<GiftValidationPlan>,
    #[serde(
        rename = "durationDays",
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_int"
    )]
    pub duration_days: Option<i64>,
    #[serde(
        rename = "expiresAt",
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub expires_at: Option<String>,
    #[serde(
        rename = "isExpired",
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_bool"
    )]
    pub is_expired: Option<bool>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub message: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct GiftValidationPlan {
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub id: i64,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub name: String,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub slug: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct GiftRedeemResponse {
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub code: String,
    #[serde(deserialize_with = "crate::rest::lenient::or_default")]
    pub subscription: GiftRedeemResponseSubscription,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct GiftRedeemResponseSubscription {
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub id: i64,
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub user_id: i64,
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub plan_id: i64,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub status: String,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub source: String,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub current_period_start: String,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub current_period_end: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct ChangePlanResponse {
    #[serde(deserialize_with = "crate::rest::lenient::bool")]
    pub success: bool,
    #[serde(rename = "isUpgrade", default, deserialize_with = "crate::rest::lenient::bool")]
    pub is_upgrade: bool,
    #[serde(rename = "oldPlan", default, deserialize_with = "crate::rest::lenient::or_default")]
    pub old_plan: ChangePlanResponseOldPlan,
    #[serde(rename = "newPlan", default, deserialize_with = "crate::rest::lenient::or_default")]
    pub new_plan: ChangePlanResponseNewPlan,
    #[serde(
        rename = "currentPeriodEnd",
        default,
        deserialize_with = "crate::rest::lenient::string"
    )]
    pub current_period_end: String,
    #[serde(rename = "newPeriodEnd", default, deserialize_with = "crate::rest::lenient::string")]
    pub new_period_end: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct ChangePlanResponseOldPlan {
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub id: i64,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub name: String,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub slug: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct ChangePlanResponseNewPlan {
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub id: i64,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub name: String,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub slug: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct FuelRestorePurchase {
    #[serde(deserialize_with = "crate::rest::lenient::or_default")]
    pub store: FuelRestorePurchaseStore,
    #[serde(rename = "productId", default, deserialize_with = "crate::rest::lenient::string")]
    pub product_id: String,
    #[serde(
        rename = "purchaseToken",
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub purchase_token: Option<String>,
    #[serde(
        rename = "transactionId",
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub transaction_id: Option<String>,
    #[serde(
        rename = "originalTransactionId",
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub original_transaction_id: Option<String>,
}

/// One of: "google_play", "app_store".
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum FuelRestorePurchaseStore {
    #[serde(rename = "google_play")]
    GooglePlay,
    #[serde(rename = "app_store")]
    AppStore,
    /// A value this client does not know.
    #[default]
    #[serde(other)]
    Other,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct FuelRestoreResult {
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub restored: i64,
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub failed: i64,
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub compensated: i64,
    #[serde(deserialize_with = "crate::rest::lenient::or_default")]
    pub results: Vec<FuelRestoreResultResults>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct FuelRestoreResultResults {
    #[serde(deserialize_with = "crate::rest::lenient::or_default")]
    pub store: FuelRestorePurchaseStore,
    #[serde(rename = "productId", default, deserialize_with = "crate::rest::lenient::string")]
    pub product_id: String,
    #[serde(
        rename = "purchaseToken",
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub purchase_token: Option<String>,
    #[serde(
        rename = "transactionId",
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub transaction_id: Option<String>,
    #[serde(
        rename = "originalTransactionId",
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub original_transaction_id: Option<String>,
    #[serde(deserialize_with = "crate::rest::lenient::bool")]
    pub restored: bool,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_bool"
    )]
    pub duplicate: Option<bool>,
    #[serde(
        rename = "compensatedByAdmin",
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_bool"
    )]
    pub compensated_by_admin: Option<bool>,
    #[serde(
        rename = "adminGrantId",
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_int"
    )]
    pub admin_grant_id: Option<i64>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_float"
    )]
    pub amount: Option<f64>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub error: Option<String>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub message: Option<String>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub reason: Option<String>,
}

/// `GET /api/v1/auth/subscriptions/plans`
pub fn get_plans(api: &AppApi, r#type: Option<&str>) -> Result<GetPlansResponse, ApiError> {
    let mut args = serde_json::Map::new();
    if let Some(value) = r#type {
        args.insert("type".into(), to_json(&value));
    }
    let response = api.execute_args_body("subscriptions.getPlans#1", &Value::Object(args), Target::Gateway, None)?;
    response.json()
}

/// `POST /api/v1/auth/subscriptions/subscribe`
pub fn subscribe(
    api: &AppApi,
    plan_id: i64,
    confirm_prepaid_conversion: Option<bool>,
) -> Result<SubscribeResponse, ApiError> {
    let mut args = serde_json::Map::new();
    args.insert("planId".into(), to_json(&plan_id));
    if let Some(value) = confirm_prepaid_conversion {
        args.insert("confirmPrepaidConversion".into(), to_json(&value));
    }
    let response = api.execute_args_body("subscriptions.subscribe#1", &Value::Object(args), Target::Gateway, None)?;
    response.json()
}

/// `POST /api/v1/auth/subscriptions/subscribe/gift`
pub fn subscribe_gift(api: &AppApi, params: &SubscribeGiftParams) -> Result<GiftSubscribeResponse, ApiError> {
    let mut args = serde_json::Map::new();
    args.insert("params".into(), to_json(&params));
    let response = api.execute_args_body(
        "subscriptions.subscribeGift#1",
        &Value::Object(args),
        Target::Gateway,
        None,
    )?;
    response.json()
}

/// `POST /api/v1/auth/subscriptions/cancel`
pub fn cancel_subscription(api: &AppApi, reason: Option<&str>) -> Result<CancelResponse, ApiError> {
    let mut args = serde_json::Map::new();
    if let Some(value) = reason {
        args.insert("reason".into(), to_json(&value));
    }
    let response = api.execute_args_body(
        "subscriptions.cancelSubscription#1",
        &Value::Object(args),
        Target::Gateway,
        None,
    )?;
    response.json()
}

/// `GET /api/v1/auth/subscriptions/status`
pub fn get_subscription_status(api: &AppApi) -> Result<StatusResponse, ApiError> {
    let mut args = serde_json::Map::new();
    let response = api.execute_args_body(
        "subscriptions.getSubscriptionStatus#1",
        &Value::Object(args),
        Target::Gateway,
        None,
    )?;
    response.json()
}

/// `GET /api/v1/auth/subscriptions/payments`
pub fn get_payments(api: &AppApi) -> Result<Vec<ApiPayment>, ApiError> {
    let mut args = serde_json::Map::new();
    let response = api.execute_args_body(
        "subscriptions.getPayments#1",
        &Value::Object(args),
        Target::Gateway,
        None,
    )?;
    response.json::<GetPaymentsResponse>().map(|response| response.payments)
}

/// `GET /api/v1/auth/subscriptions/gifts/validate`
pub fn validate_gift_code(api: &AppApi, code: &str) -> Result<GiftValidation, ApiError> {
    let mut args = serde_json::Map::new();
    args.insert("code".into(), to_json(&code));
    let response = api.execute_args_body(
        "subscriptions.validateGiftCode#1",
        &Value::Object(args),
        Target::Gateway,
        None,
    )?;
    response.json()
}

/// `POST /api/v1/auth/subscriptions/gifts/redeem`
pub fn redeem_gift_code(api: &AppApi, code: &str) -> Result<GiftRedeemResponse, ApiError> {
    let mut args = serde_json::Map::new();
    args.insert("code".into(), to_json(&code));
    let response = api.execute_args_body(
        "subscriptions.redeemGiftCode#1",
        &Value::Object(args),
        Target::Gateway,
        None,
    )?;
    response.json()
}

/// `POST /api/v1/auth/subscriptions/change-plan`
pub fn change_plan(api: &AppApi, plan_id: i64) -> Result<ChangePlanResponse, ApiError> {
    let mut args = serde_json::Map::new();
    args.insert("planId".into(), to_json(&plan_id));
    let response = api.execute_args_body(
        "subscriptions.changePlan#1",
        &Value::Object(args),
        Target::Gateway,
        None,
    )?;
    response.json()
}

/// `POST /api/v1/auth/subscriptions/restore-fuel-purchases`
pub fn restore_fuel_purchases(api: &AppApi, purchases: &[FuelRestorePurchase]) -> Result<FuelRestoreResult, ApiError> {
    let mut args = serde_json::Map::new();
    args.insert("purchases".into(), to_json(&purchases));
    let response = api.execute_args_body(
        "subscriptions.restoreFuelPurchases#1",
        &Value::Object(args),
        Target::Gateway,
        None,
    )?;
    response.json()
}
