use crate::app_api::react::Target;
use crate::app_api::{ApiError, AppApi};
use crate::rest::{flatten, to_json};
use serde::{Deserialize, Serialize};
use serde_json::Value;

/// The web's `changelogPlatform()` for this client (`CLIENT_TYPE` "desktop"): the server filters the release notes by it, and
/// without it only the notes written for "web" and "all" are found.
const PLATFORM: &str = "desktop";

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct FetchLatestChangelogResponse {
    pub entry: serde_json::Value,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct ChangelogEntryData {
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub id: i64,
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub version: i64,
    #[serde(deserialize_with = "crate::rest::lenient::or_default")]
    pub platforms: Vec<String>,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub published_at: String,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub title: String,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub subtitle: Option<String>,
    #[serde(deserialize_with = "crate::rest::lenient::or_default")]
    pub slides: Vec<ChangelogSlideData>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct ChangelogSlideData {
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub id: i64,
    #[serde(deserialize_with = "crate::rest::lenient::or_default")]
    pub r#type: ChangelogSlideDataType,
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub position: i64,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub title: String,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub description: String,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub image_url: Option<String>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub video_url: Option<String>,
}

/// One of: "hero", "feature", "improvement", "fix".
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum ChangelogSlideDataType {
    #[serde(rename = "hero")]
    Hero,
    #[serde(rename = "feature")]
    Feature,
    #[serde(rename = "improvement")]
    Improvement,
    #[serde(rename = "fix")]
    Fix,
    /// A value this client does not know.
    #[default]
    #[serde(other)]
    Other,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct DismissChangelogResponse {
    #[serde(deserialize_with = "crate::rest::lenient::bool")]
    pub success: bool,
}

/// `GET /api/v1/changelog/latest`
pub fn fetch_latest_changelog(api: &AppApi) -> Result<FetchLatestChangelogResponse, ApiError> {
    let mut args = serde_json::Map::new();
    args.insert("platform".into(), Value::String(PLATFORM.into()));
    let response = api.execute_args_body(
        "changelog.fetchLatestChangelog#1",
        &Value::Object(args),
        Target::Gateway,
        None,
    )?;
    response.json()
}

/// `POST /api/v1/users/@me/changelog/dismiss`
pub fn dismiss_changelog(api: &AppApi) -> Result<DismissChangelogResponse, ApiError> {
    let mut args = serde_json::Map::new();
    let response = api.execute_args_body(
        "changelog.dismissChangelog#1",
        &Value::Object(args),
        Target::Gateway,
        None,
    )?;
    response.json()
}

/// One row of the release history (no slides).
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct ChangelogSummaryData {
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub id: i64,
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub version: i64,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub published_at: String,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub title: String,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub subtitle: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct ChangelogHistoryPage {
    #[serde(deserialize_with = "crate::rest::lenient::or_default")]
    pub entries: Vec<ChangelogSummaryData>,
    /// Cursor for the next (older) page; `None` on the last page.
    #[serde(deserialize_with = "crate::rest::lenient::or_default")]
    pub next_before: Option<i64>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct FetchChangelogEntryResponse {
    pub entry: ChangelogEntryData,
}

/// `GET /api/v1/changelog/entries` (newest first; `before` is a version for older pages)
pub fn fetch_changelog_history(api: &AppApi, before: Option<i64>) -> Result<ChangelogHistoryPage, ApiError> {
    let mut args = serde_json::Map::new();
    args.insert("platform".into(), Value::String(PLATFORM.into()));
    args.insert("before".into(), to_json(&before));
    let response = api.execute_args_body(
        "changelog.fetchChangelogHistory#1",
        &Value::Object(args),
        Target::Gateway,
        None,
    )?;
    response.json()
}

/// `GET /api/v1/changelog/entries/{version}`
pub fn fetch_changelog_entry(api: &AppApi, version: i64) -> Result<FetchChangelogEntryResponse, ApiError> {
    let mut args = serde_json::Map::new();
    args.insert("platform".into(), Value::String(PLATFORM.into()));
    args.insert("version".into(), to_json(&version));
    let response = api.execute_args_body(
        "changelog.fetchChangelogEntry#1",
        &Value::Object(args),
        Target::Gateway,
        None,
    )?;
    response.json()
}
