use crate::app_api::react::Target;
use crate::app_api::{ApiError, AppApi};
use crate::rest::{flatten, to_json};
use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct DiscoveryCategory {
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub id: i64,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub key: String,
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub sort_order: i64,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_int"
    )]
    pub guild_count: Option<i64>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub name: Option<String>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub name_tr: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct DiscoveryResponse {
    #[serde(deserialize_with = "crate::rest::lenient::or_default")]
    pub data: Vec<DiscoveryGuild>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub next_cursor: Option<String>,
    #[serde(deserialize_with = "crate::rest::lenient::bool")]
    pub has_more: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub guilds: Option<Vec<serde_json::Value>>,
}

impl DiscoveryResponse {
    /// The guild list, normalized like React `normalizeDiscoveryResponse`
    /// (`api/discovery.ts`): the backend returns either `{ data, next_cursor, has_more }` or
    /// `{ guilds, has_more }`. Prefer `data` when it is populated; otherwise parse the `guilds`
    /// value array into `DiscoveryGuild` (dropping any entry that does not deserialize). Consumes
    /// `self` so the parsed `data` is moved out without a clone.
    pub fn guilds(self) -> Vec<DiscoveryGuild> {
        if !self.data.is_empty() {
            return self.data;
        }
        match self.guilds {
            Some(values) => values
                .into_iter()
                .filter_map(|value| serde_json::from_value::<DiscoveryGuild>(value).ok())
                .collect(),
            None => self.data,
        }
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct DiscoveryGuild {
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub id: String,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub server_tag: Option<crate::server_tag::TagStyle>,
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
    pub avatar_url: Option<String>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub banner_url: Option<String>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub discovery_splash_url: Option<String>,
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub member_count: i64,
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub online_count: i64,
    #[serde(deserialize_with = "crate::rest::lenient::bool")]
    pub is_verified: bool,
    #[serde(deserialize_with = "crate::rest::lenient::bool")]
    pub is_creator: bool,
    #[serde(deserialize_with = "crate::rest::lenient::bool")]
    pub is_live: bool,
    // The server returns a fractional score (e.g. 0.2155), so this is a float, not an int —
    // parsing it as i64 made the WHOLE guild object fail to deserialize and silently drop every
    // discovered server (empty list). React types it as `number`.
    #[serde(deserialize_with = "crate::rest::lenient::float")]
    pub discovery_score: f64,
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub boost_tier: i64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub primary_category: Option<DiscoveryCategory>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub preferred_locale: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct ReportGuildPayload {
    #[serde(deserialize_with = "crate::rest::lenient::or_default")]
    pub reason: ItemGuildReportReason,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub description: Option<String>,
}

/// One of: "inappropriate", "spam", "harassment", "nsfw", "misleading", "other".
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum ItemGuildReportReason {
    #[serde(rename = "inappropriate")]
    Inappropriate,
    #[serde(rename = "spam")]
    Spam,
    #[serde(rename = "harassment")]
    Harassment,
    #[serde(rename = "nsfw")]
    Nsfw,
    #[serde(rename = "misleading")]
    Misleading,
    #[serde(rename = "other")]
    Other2,
    /// A value this client does not know.
    #[default]
    #[serde(other)]
    Other,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct GuildDiscoverySettingsData {
    #[serde(deserialize_with = "crate::rest::lenient::bool")]
    pub is_discoverable: bool,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub primary_category_id: Option<String>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub discovery_splash_url: Option<String>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub name: Option<String>,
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
    pub avatar_url: Option<String>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub banner_url: Option<String>,
    pub splash_url: serde_json::Value,
    pub vanity_url_code: serde_json::Value,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_bool"
    )]
    pub is_public: Option<bool>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_bool"
    )]
    pub is_community: Option<bool>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_bool"
    )]
    pub hide_offline: Option<bool>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_int"
    )]
    pub default_notification_level: Option<i64>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub join_method: Option<String>,
    pub rules_channel_id: serde_json::Value,
    pub system_channel_id: serde_json::Value,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_int"
    )]
    pub system_channel_flags: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tags: Option<Vec<serde_json::Value>>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct DiscoveryEligibility {
    #[serde(deserialize_with = "crate::rest::lenient::bool")]
    pub is_eligible: bool,
    #[serde(deserialize_with = "crate::rest::lenient::or_default")]
    pub checks: Vec<DiscoveryEligibilityCheck>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub last_calculated_at: Option<String>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_bool"
    )]
    pub eligible: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reasons: Option<Vec<String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub requirements: Option<DiscoveryEligibilityRequirements>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct DiscoveryEligibilityCheck {
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub name: String,
    #[serde(deserialize_with = "crate::rest::lenient::bool")]
    pub passed: bool,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub required: String,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub current: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct DiscoveryEligibilityRequirements {
    #[serde(deserialize_with = "crate::rest::lenient::bool")]
    pub has_description: bool,
    #[serde(deserialize_with = "crate::rest::lenient::bool")]
    pub has_icon: bool,
    #[serde(deserialize_with = "crate::rest::lenient::bool")]
    pub has_rules_channel: bool,
    #[serde(deserialize_with = "crate::rest::lenient::bool")]
    pub min_members_met: bool,
    #[serde(deserialize_with = "crate::rest::lenient::bool")]
    pub min_age_met: bool,
    #[serde(deserialize_with = "crate::rest::lenient::bool")]
    pub is_community: bool,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct FeaturedGuildsResponse {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub official: Option<FeaturedGuild>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub developer: Option<FeaturedGuild>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct FeaturedGuild {
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub id: String,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub server_tag: Option<crate::server_tag::TagStyle>,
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
    pub icon_url: Option<String>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub avatar_url: Option<String>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub banner_url: Option<String>,
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub member_count: i64,
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub online_count: i64,
    #[serde(deserialize_with = "crate::rest::lenient::bool")]
    pub is_verified: bool,
    #[serde(deserialize_with = "crate::rest::lenient::bool")]
    pub is_creator: bool,
}
