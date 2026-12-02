use crate::app_api::react::Target;
use crate::app_api::{ApiError, AppApi};
use crate::rest::{flatten, to_json};
use serde::{Deserialize, Serialize};
use serde_json::Value;

/// One of: "get", "post", "patch".
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum ModerationRequestMethod {
    #[serde(rename = "get")]
    Get,
    #[serde(rename = "post")]
    Post,
    #[serde(rename = "patch")]
    Patch,
    /// A value this client does not know.
    #[default]
    #[serde(other)]
    Other,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct ModerationRequestResponse {
    #[serde(deserialize_with = "crate::rest::lenient::bool")]
    pub success: bool,
    pub data: serde_json::Value,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct ModerationStatus {
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub user_id: String,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub revision: String,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub server_now: String,
    #[serde(deserialize_with = "crate::rest::lenient::bool")]
    pub restricted: bool,
    #[serde(deserialize_with = "crate::rest::lenient::or_default")]
    pub sanctions: Vec<Sanction>,
    #[serde(deserialize_with = "crate::rest::lenient::or_default")]
    pub appeals: Vec<Appeal>,
    #[serde(default, deserialize_with = "crate::rest::lenient::or_default")]
    pub is_bot: bool,
    #[serde(default, deserialize_with = "crate::rest::lenient::or_default")]
    pub owned_bot_user_ids: Vec<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Sanction {
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub id: String,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub user_id: Option<String>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub guild_id: Option<String>,
    #[serde(deserialize_with = "crate::rest::lenient::or_default")]
    pub restrictions: Vec<Restriction>,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub reason: String,
    #[serde(deserialize_with = "crate::rest::lenient::or_default")]
    pub status: SanctionStatus,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub expires_at: Option<String>,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub created_at: String,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub created_by: Option<String>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub private_reason: Option<String>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_whole"
    )]
    pub remaining_seconds: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub email_notification: Option<SanctionEmailNotification>,
}

/// One of: "account.warning", "account.suspend", "account.close", "account.read_only", "message.send", "message.react", "dm.send", "friend.request", "voice.join", "voice.speak", "voice.camera", "voice.stream", "guild.create", "guild.join", "profile.edit", "app.use", "app.manage", "bot.manage", "payment.purchase".
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum RestrictionKind {
    #[serde(rename = "account.warning")]
    AccountWarning,
    #[serde(rename = "account.suspend")]
    AccountSuspend,
    #[serde(rename = "account.close")]
    AccountClose,
    #[serde(rename = "account.read_only")]
    AccountReadOnly,
    #[serde(rename = "message.send")]
    MessageSend,
    #[serde(rename = "message.react")]
    MessageReact,
    #[serde(rename = "dm.send")]
    DmSend,
    #[serde(rename = "friend.request")]
    FriendRequest,
    #[serde(rename = "voice.join")]
    VoiceJoin,
    #[serde(rename = "voice.speak")]
    VoiceSpeak,
    #[serde(rename = "voice.camera")]
    VoiceCamera,
    #[serde(rename = "voice.stream")]
    VoiceStream,
    #[serde(rename = "guild.create")]
    GuildCreate,
    #[serde(rename = "guild.join")]
    GuildJoin,
    #[serde(rename = "profile.edit")]
    ProfileEdit,
    #[serde(rename = "app.use")]
    AppUse,
    #[serde(rename = "app.manage")]
    AppManage,
    #[serde(rename = "bot.manage")]
    BotManage,
    #[serde(rename = "payment.purchase")]
    PaymentPurchase,
    /// A value this client does not know.
    #[default]
    #[serde(other)]
    Other,
}

pub type Restriction = RestrictionKind;

/// One of: "active", "pending_approval", "expired", "revoked".
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum SanctionStatus {
    #[serde(rename = "active")]
    Active,
    #[serde(rename = "pending_approval")]
    PendingApproval,
    #[serde(rename = "expired")]
    Expired,
    #[serde(rename = "revoked")]
    Revoked,
    /// A value this client does not know.
    #[default]
    #[serde(other)]
    Other,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct SanctionEmailNotification {
    #[serde(deserialize_with = "crate::rest::lenient::or_default")]
    pub status: SanctionEmailNotificationStatus,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub sent_at: Option<String>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub last_error: Option<String>,
}

/// One of: "pending", "sent", "failed", "skipped".
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum SanctionEmailNotificationStatus {
    #[serde(rename = "pending")]
    Pending,
    #[serde(rename = "sent")]
    Sent,
    #[serde(rename = "failed")]
    Failed,
    #[serde(rename = "skipped")]
    Skipped,
    /// A value this client does not know.
    #[default]
    #[serde(other)]
    Other,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Appeal {
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub id: String,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub sanction_id: String,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub body: String,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub status: String,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub response: Option<String>,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub created_at: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct SubmitModerationReportResponse {
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub id: String,
}

/// `? /api/v1/moderation{path}`
pub fn moderation_request<T: serde::de::DeserializeOwned>(
    api: &AppApi,
    method: &ModerationRequestMethod,
    path: &str,
    data: Option<&serde_json::Value>,
) -> Result<T, ApiError> {
    let mut args = serde_json::Map::new();
    args.insert("method".into(), to_json(&method));
    args.insert("path".into(), to_json(&path));
    if let Some(value) = data {
        args.insert("data".into(), to_json(&value));
    }
    let response = api.execute_args_body(
        "moderation.moderationRequest#1",
        &Value::Object(args),
        Target::Gateway,
        None,
    )?;
    response.json::<crate::rest::Data<T>>().map(|response| response.data)
}

/// `GET /api/v1/moderation/me`
pub fn get_moderation_status(api: &AppApi) -> Result<ModerationStatus, ApiError> {
    let mut args = serde_json::Map::new();
    let response = api.execute_args_body(
        "moderation.getModerationStatus#1",
        &Value::Object(args),
        Target::Gateway,
        None,
    )?;
    response
        .json::<crate::rest::Data<ModerationStatus>>()
        .map(|response| response.data)
}

/// `POST /api/v1/moderation/me/sanctions/{id}/appeals`
pub fn submit_appeal(api: &AppApi, id: &str, body: &str) -> Result<Appeal, ApiError> {
    let mut args = serde_json::Map::new();
    args.insert("id".into(), to_json(&id));
    args.insert("body".into(), to_json(&body));
    let response = api.execute_args_body("moderation.submitAppeal#1", &Value::Object(args), Target::Gateway, None)?;
    response
        .json::<crate::rest::Data<Appeal>>()
        .map(|response| response.data)
}

/// `POST /api/v1/moderation/reports`
pub fn submit_moderation_report(
    api: &AppApi,
    target_type: &str,
    target_id: &str,
    reason: &str,
    description: Option<&str>,
) -> Result<SubmitModerationReportResponse, ApiError> {
    let mut args = serde_json::Map::new();
    args.insert("target_type".into(), to_json(&target_type));
    args.insert("target_id".into(), to_json(&target_id));
    args.insert("reason".into(), to_json(&reason));
    if let Some(value) = description {
        args.insert("description".into(), to_json(&value));
    }
    let response = api.execute_args_body(
        "moderation.submitModerationReport#1",
        &Value::Object(args),
        Target::Gateway,
        None,
    )?;
    response
        .json::<crate::rest::Data<SubmitModerationReportResponse>>()
        .map(|response| response.data)
}
