use crate::app_api::react::Target;
use crate::app_api::{ApiError, AppApi};
use crate::rest::{flatten, to_json};
use serde::{Deserialize, Serialize};
use serde_json::Value;

/// One of: "android", "ios", "windows", "macos", "linux", "web".
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum ItemPlatform {
    #[serde(rename = "android")]
    Android,
    #[serde(rename = "ios")]
    Ios,
    #[serde(rename = "windows")]
    Windows,
    #[serde(rename = "macos")]
    Macos,
    #[serde(rename = "linux")]
    Linux,
    #[serde(rename = "web")]
    Web,
    /// A value this client does not know.
    #[default]
    #[serde(other)]
    Other,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct VersionInfo {
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub min: String,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub latest: String,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub url: Option<String>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub msg: Option<String>,
}

/// `GET /api/v1/auth/versions/{platform}`
pub fn get_version_info(api: &AppApi, platform: &ItemPlatform) -> Result<VersionInfo, ApiError> {
    let mut args = serde_json::Map::new();
    args.insert("platform".into(), to_json(&platform));
    let response = api.execute_args_body("version.getVersionInfo#1", &Value::Object(args), Target::Gateway, None)?;
    response.json()
}
