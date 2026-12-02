use crate::app_api::react::Target;
use crate::app_api::{ApiError, AppApi};
use crate::rest::{flatten, to_json};
use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct GameVerificationRules {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub product_names: Option<Vec<String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub publishers: Option<Vec<String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub path_suffixes: Option<Vec<String>>,
}
