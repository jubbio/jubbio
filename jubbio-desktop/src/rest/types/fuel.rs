use crate::app_api::react::Target;
use crate::app_api::{ApiError, AppApi};
use crate::rest::{flatten, to_json};
use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct FuelReminder {
    pub placement_id: String,
    pub guild_id: String,
    pub guild_name: String,
    pub amount: i64,
    pub in_grace: bool,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct FuelTransfer {
    pub placement_id: String,
    pub guild_id: String,
    pub guild_name: String,
    pub amount: i64,
    pub source: ItemFuelSource,
    pub expires_at: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct UserFuelState {
    pub transfers: Vec<FuelTransfer>,
    #[serde(deserialize_with = "crate::rest::lenient::or_default")]
    pub subscription: FuelSubscription,
    #[serde(deserialize_with = "crate::rest::lenient::or_default")]
    pub inventory: FuelInventory,
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub total_placeable: i64,
    #[serde(deserialize_with = "crate::rest::lenient::bool")]
    pub nexus_active: bool,
    #[serde(deserialize_with = "crate::rest::lenient::or_default")]
    pub streak: FuelStreak,
    #[serde(deserialize_with = "crate::rest::lenient::or_default")]
    pub placements: Vec<FuelPlacement>,
    pub recent_renewals: Vec<FuelRenewal>,
    pub refill_reminders: Vec<FuelReminder>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub placements_pagination: Option<PlacementsPagination>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct FuelSubscription {
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub total_slots: i64,
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub placed: i64,
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub available: i64,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct FuelInventory {
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub balance: i64,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct FuelStreak {
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub current: i64,
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub longest: i64,
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub next_bonus: i64,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct FuelRenewal {
    pub guild_id: String,
    pub guild_name: String,
    pub amount: i64,
    pub created_at: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct FuelPlacement {
    pub withdrawable_at: Option<String>,
    pub guild_name: String,
    pub auto_renew: bool,
    pub period_ends_at: Option<String>,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub placement_id: String,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub guild_id: String,
    #[serde(deserialize_with = "crate::rest::lenient::float")]
    pub amount: f64,
    #[serde(deserialize_with = "crate::rest::lenient::or_default")]
    pub source: ItemFuelSource,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub next_renewal_at: Option<String>,
    #[serde(deserialize_with = "crate::rest::lenient::bool")]
    pub in_grace: bool,
}

/// One of: "subscription", "purchased", "bonus".
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum ItemFuelSource {
    #[serde(rename = "subscription")]
    Subscription,
    #[serde(rename = "purchased")]
    Purchased,
    #[serde(rename = "bonus")]
    Bonus,
    /// A value this client does not know.
    #[default]
    #[serde(other)]
    Other,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct PlacementsPagination {
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub page: i64,
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub limit: i64,
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub total_count: i64,
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub total_pages: i64,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct GuildFuelStatus {
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub fuel_level: i64,
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub boost_tier: i64,
    #[serde(deserialize_with = "crate::rest::lenient::or_default")]
    pub tier_thresholds: TierThresholds,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub next_tier: Option<NextTierInfo>,
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub guild_xp: i64,
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub guild_level: i64,
    #[serde(deserialize_with = "crate::rest::lenient::or_default")]
    pub level_progress: LevelProgress,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct TierThresholds {
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub tier1: i64,
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub tier2: i64,
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub tier3: i64,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct NextTierInfo {
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub tier: i64,
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub required: i64,
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub remaining: i64,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct LevelProgress {
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub current_level: i64,
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub current_xp: i64,
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub current_level_xp: i64,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_int"
    )]
    pub next_level_xp: Option<i64>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_int"
    )]
    pub next_level: Option<i64>,
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub xp_in_current_level: i64,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_int"
    )]
    pub xp_needed_for_next: Option<i64>,
    #[serde(deserialize_with = "crate::rest::lenient::bool")]
    pub is_max_level: bool,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct GuildBooster {
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub user_id: i64,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub username: Option<String>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub display_name: Option<String>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub avatar_url: Option<String>,
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub active_fuel: i64,
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub alltime_contributions: i64,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct PlaceFuelPayload {
    pub auto_renew: bool,
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub amount: i64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub source: Option<ItemFuelSource>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct PlaceFuelResponse {
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub placement_id: String,
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub new_fuel_level: i64,
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub boost_tier: i64,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub next_renewal_at: Option<String>,
}
