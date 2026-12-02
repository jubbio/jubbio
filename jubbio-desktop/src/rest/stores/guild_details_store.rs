use crate::app_api::react::Target;
use crate::app_api::{ApiError, AppApi};
use crate::rest::{flatten, to_json};
use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct GuildThemeConfig {
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub accent_color: Option<String>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub sidebar_color: Option<String>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub header_color: Option<String>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub background_color: Option<String>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub text_color: Option<String>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_int"
    )]
    pub hue: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub intensity: Option<GuildThemeConfigIntensity>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mode: Option<GuildThemeConfigMode>,
}

/// One of: "vivid", "pastel".
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum GuildThemeConfigIntensity {
    #[serde(rename = "vivid")]
    Vivid,
    #[serde(rename = "pastel")]
    Pastel,
    /// A value this client does not know.
    #[default]
    #[serde(other)]
    Other,
}

/// One of: "dark", "light".
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum GuildThemeConfigMode {
    #[serde(rename = "dark")]
    Dark,
    #[serde(rename = "light")]
    Light,
    /// A value this client does not know.
    #[default]
    #[serde(other)]
    Other,
}
