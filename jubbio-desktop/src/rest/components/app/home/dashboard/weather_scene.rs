use crate::app_api::react::Target;
use crate::app_api::{ApiError, AppApi};
use crate::rest::{flatten, to_json};
use serde::{Deserialize, Serialize};
use serde_json::Value;

/// One of: "clear", "partly", "cloudy", "fog", "drizzle", "rain", "freezing", "snow", "storm".
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum ItemCondition {
    #[serde(rename = "clear")]
    Clear,
    #[serde(rename = "partly")]
    Partly,
    #[serde(rename = "cloudy")]
    Cloudy,
    #[serde(rename = "fog")]
    Fog,
    #[serde(rename = "drizzle")]
    Drizzle,
    #[serde(rename = "rain")]
    Rain,
    #[serde(rename = "freezing")]
    Freezing,
    #[serde(rename = "snow")]
    Snow,
    #[serde(rename = "storm")]
    Storm,
    /// A value this client does not know.
    #[default]
    #[serde(other)]
    Other,
}
