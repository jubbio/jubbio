use crate::app_api::react::Target;
use crate::app_api::{ApiError, AppApi};
use crate::rest::{flatten, to_json};
use serde::{Deserialize, Serialize};
use serde_json::Value;

/// One of: "bird", "bean", "round".
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum ItemCharacterId {
    #[serde(rename = "bird")]
    Bird,
    #[serde(rename = "bean")]
    Bean,
    #[serde(rename = "round")]
    Round,
    /// A value this client does not know.
    #[default]
    #[serde(other)]
    Other,
}
