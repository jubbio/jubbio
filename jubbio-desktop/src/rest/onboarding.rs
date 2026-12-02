use crate::app_api::react::Target;
use crate::app_api::{ApiError, AppApi};
use crate::rest::{flatten, to_json};
use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct OnboardingData {
    #[serde(deserialize_with = "crate::rest::lenient::or_default")]
    pub config: OnboardingConfig,
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub version: i64,
    #[serde(deserialize_with = "crate::rest::lenient::or_default")]
    pub state: OnboardingState,
    #[serde(deserialize_with = "crate::rest::lenient::bool")]
    pub needs_onboarding: bool,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct OnboardingConfig {
    #[serde(deserialize_with = "crate::rest::lenient::bool")]
    pub enabled: bool,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub accent_color: Option<String>,
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub mode: i64,
    #[serde(deserialize_with = "crate::rest::lenient::or_default")]
    pub default_channel_ids: Vec<String>,
    #[serde(deserialize_with = "crate::rest::lenient::or_default")]
    pub prompts: Vec<OnboardingPrompt>,
    #[serde(deserialize_with = "crate::rest::lenient::or_default")]
    pub guide: OnboardingConfigGuide,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct OnboardingPrompt {
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub id: String,
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub r#type: i64,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub title: String,
    #[serde(deserialize_with = "crate::rest::lenient::bool")]
    pub single_select: bool,
    #[serde(deserialize_with = "crate::rest::lenient::bool")]
    pub required: bool,
    #[serde(deserialize_with = "crate::rest::lenient::bool")]
    pub in_onboarding: bool,
    #[serde(deserialize_with = "crate::rest::lenient::or_default")]
    pub options: Vec<OnboardingOption>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct OnboardingOption {
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub id: String,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub title: String,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub description: String,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub emoji: String,
    #[serde(deserialize_with = "crate::rest::lenient::or_default")]
    pub channel_ids: Vec<String>,
    #[serde(deserialize_with = "crate::rest::lenient::or_default")]
    pub role_ids: Vec<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct OnboardingConfigGuide {
    #[serde(deserialize_with = "crate::rest::lenient::bool")]
    pub enabled: bool,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub banner_url: Option<String>,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub welcome: String,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub welcome_author_id: String,
    #[serde(deserialize_with = "crate::rest::lenient::or_default")]
    pub tasks: Vec<OnboardingTask>,
    #[serde(deserialize_with = "crate::rest::lenient::or_default")]
    pub resource_channel_ids: Vec<String>,
    #[serde(deserialize_with = "crate::rest::lenient::or_default")]
    pub resources: Vec<OnboardingResource>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct OnboardingTask {
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub id: String,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub title: String,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub description: String,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub channel_id: String,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub icon_url: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub completion: Option<OnboardingTaskCompletion>,
}

/// One of: "visit", "message".
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum OnboardingTaskCompletion {
    #[serde(rename = "visit")]
    Visit,
    #[serde(rename = "message")]
    Message,
    /// A value this client does not know.
    #[default]
    #[serde(other)]
    Other,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct OnboardingResource {
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub channel_id: String,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub title: String,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub description: String,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub icon_url: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct OnboardingState {
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_bool"
    )]
    pub customized: Option<bool>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub joined_at: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub custom_channel_ids: Option<Vec<String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub hidden_channel_ids: Option<Vec<String>>,
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub revision: i64,
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub version: i64,
    #[serde(deserialize_with = "crate::rest::lenient::or_default")]
    pub answers: std::collections::HashMap<String, Vec<String>>,
    #[serde(deserialize_with = "crate::rest::lenient::or_default")]
    pub channel_ids: Vec<String>,
    #[serde(deserialize_with = "crate::rest::lenient::or_default")]
    pub completed_task_ids: Vec<String>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub completed_at: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct GetOnboardingDraftResponse {
    #[serde(deserialize_with = "crate::rest::lenient::or_default")]
    pub config: OnboardingConfig,
    #[serde(deserialize_with = "crate::rest::lenient::or_default")]
    pub published: OnboardingConfig,
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub version: i64,
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub revision: i64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub channel_blocks: Option<std::collections::HashMap<String, String>>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct RecordOnboardingActivityActivity {
    #[serde(deserialize_with = "crate::rest::lenient::or_default")]
    pub kind: RecordOnboardingActivityActivityKind,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub channel_id: String,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub message_id: Option<String>,
}

/// One of: "visit", "message".
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum RecordOnboardingActivityActivityKind {
    #[serde(rename = "visit")]
    Visit,
    #[serde(rename = "message")]
    Message,
    /// A value this client does not know.
    #[default]
    #[serde(other)]
    Other,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct RecordOnboardingActivityResponse {
    #[serde(deserialize_with = "crate::rest::lenient::or_default")]
    pub state: OnboardingState,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct RespondOnboardingData {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub hidden_channel_ids: Option<Vec<String>>,
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub member_revision: i64,
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub version: i64,
    #[serde(deserialize_with = "crate::rest::lenient::or_default")]
    pub answers: std::collections::HashMap<String, Vec<String>>,
    #[serde(deserialize_with = "crate::rest::lenient::or_default")]
    pub channel_ids: Vec<String>,
    #[serde(deserialize_with = "crate::rest::lenient::or_default")]
    pub completed_task_ids: Vec<String>,
    #[serde(deserialize_with = "crate::rest::lenient::bool")]
    pub complete: bool,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct RespondOnboardingResponse {
    #[serde(deserialize_with = "crate::rest::lenient::or_default")]
    pub state: OnboardingState,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct SaveChannelPrefsResponse {
    #[serde(deserialize_with = "crate::rest::lenient::or_default")]
    pub hidden_channel_ids: Vec<String>,
}

/// One of: "icon", "banner".
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum UploadOnboardingAssetKind {
    #[serde(rename = "icon")]
    Icon,
    #[serde(rename = "banner")]
    Banner,
    /// A value this client does not know.
    #[default]
    #[serde(other)]
    Other,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct UploadOnboardingAssetResponse {
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub url: String,
}

/// `GET /api/v1/guilds/{id}/onboarding`
pub fn get_onboarding(api: &AppApi, id: &str) -> Result<OnboardingData, ApiError> {
    let mut args = serde_json::Map::new();
    args.insert("id".into(), to_json(&id));
    let response = api.execute_args_body(
        "onboarding.getOnboarding#1",
        &Value::Object(args),
        Target::Gateway,
        None,
    )?;
    response.json()
}

/// `GET /api/v1/guilds/{id}/onboarding/draft`
pub fn get_onboarding_draft(api: &AppApi, id: &str) -> Result<GetOnboardingDraftResponse, ApiError> {
    let mut args = serde_json::Map::new();
    args.insert("id".into(), to_json(&id));
    let response = api.execute_args_body(
        "onboarding.getOnboardingDraft#1",
        &Value::Object(args),
        Target::Gateway,
        None,
    )?;
    response.json()
}

/// `PUT /api/v1/guilds/{id}/onboarding/draft`
pub fn save_onboarding_draft(
    api: &AppApi,
    id: &str,
    config: &OnboardingConfig,
    revision: i64,
) -> Result<crate::rest::Ack, ApiError> {
    let mut args = serde_json::Map::new();
    args.insert("id".into(), to_json(&id));
    args.insert("config".into(), to_json(&config));
    args.insert("revision".into(), to_json(&revision));
    let response = api.execute_args_body(
        "onboarding.saveOnboardingDraft#1",
        &Value::Object(args),
        Target::Gateway,
        None,
    )?;
    response.json()
}

/// `POST /api/v1/guilds/{id}/onboarding/publish`
pub fn publish_onboarding(api: &AppApi, id: &str, revision: i64) -> Result<PublishOnboardingResponse, ApiError> {
    let mut args = serde_json::Map::new();
    args.insert("id".into(), to_json(&id));
    args.insert("revision".into(), to_json(&revision));
    let response = api.execute_args_body(
        "onboarding.publishOnboarding#1",
        &Value::Object(args),
        Target::Gateway,
        None,
    )?;
    response.json()
}

/// `POST /api/v1/guilds/{id}/onboarding/task-activity`
pub fn record_onboarding_activity(
    api: &AppApi,
    id: &str,
    activity: &RecordOnboardingActivityActivity,
) -> Result<RecordOnboardingActivityResponse, ApiError> {
    let mut args = serde_json::Map::new();
    args.insert("id".into(), to_json(&id));
    args.insert("activity".into(), to_json(&activity));
    let response = api.execute_args_body(
        "onboarding.recordOnboardingActivity#1",
        &Value::Object(args),
        Target::Gateway,
        None,
    )?;
    response.json()
}

/// `PUT /api/v1/guilds/{id}/onboarding/responses`
pub fn respond_onboarding(
    api: &AppApi,
    id: &str,
    data: &RespondOnboardingData,
) -> Result<RespondOnboardingResponse, ApiError> {
    let mut args = serde_json::Map::new();
    args.insert("id".into(), to_json(&id));
    args.insert("data".into(), to_json(&data));
    let response = api.execute_args_body(
        "onboarding.respondOnboarding#1",
        &Value::Object(args),
        Target::Gateway,
        None,
    )?;
    response.json()
}

/// `PUT /api/v1/guilds/{id}/channel-prefs`
pub fn save_channel_prefs(
    api: &AppApi,
    id: &str,
    hidden_channel_ids: &[String],
) -> Result<SaveChannelPrefsResponse, ApiError> {
    let mut args = serde_json::Map::new();
    args.insert("id".into(), to_json(&id));
    args.insert("hiddenChannelIds".into(), to_json(&hidden_channel_ids));
    let response = api.execute_args_body(
        "onboarding.saveChannelPrefs#1",
        &Value::Object(args),
        Target::Gateway,
        None,
    )?;
    response.json()
}

/// `POST /api/v1/guilds/{id}/onboarding/assets`
pub fn upload_onboarding_asset(
    api: &AppApi,
    id: &str,
    file: &crate::rest::Upload,
    kind: Option<&UploadOnboardingAssetKind>,
) -> Result<UploadOnboardingAssetResponse, ApiError> {
    let mut form = crate::rest::Multipart::new().file("image", file.clone());
    if matches!(kind, Some(UploadOnboardingAssetKind::Banner)) {
        form = form.text("kind", "banner");
    }
    let mut args = serde_json::Map::new();
    args.insert("id".into(), to_json(&id));
    if let Some(value) = kind {
        args.insert("kind".into(), to_json(&value));
    }
    let response = api.execute_args_body(
        "onboarding.uploadOnboardingAsset#1",
        &Value::Object(args),
        Target::Gateway,
        Some(form.body()),
    )?;
    response.json()
}

/// `POST /guilds/:id/onboarding/publish`.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct PublishOnboardingResponse {
    #[serde(deserialize_with = "crate::rest::lenient::bool")]
    pub success: bool,
    /// The version number the published configuration now has.
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub version: i64,
}
