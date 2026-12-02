use crate::app_api::react::Target;
use crate::app_api::{ApiError, AppApi};
use crate::rest::{flatten, to_json};
use serde::{Deserialize, Serialize};
use serde_json::Value;

/// One of: "daily-login", "daily-messages", "daily-voice".
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum ItemDailyTaskId {
    #[serde(rename = "daily-login")]
    DailyLogin,
    #[serde(rename = "daily-messages")]
    DailyMessages,
    #[serde(rename = "daily-voice")]
    DailyVoice,
    /// A value this client does not know.
    #[default]
    #[serde(other)]
    Other,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct ReferralAPIClaimTaskResponse {
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub id: String,
    #[serde(rename = "taskId", default, deserialize_with = "crate::rest::lenient::or_default")]
    pub task_id: ItemDailyTaskId,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub day: String,
    #[serde(deserialize_with = "crate::rest::lenient::float")]
    pub amount: f64,
    #[serde(rename = "alreadyClaimed", default, deserialize_with = "crate::rest::lenient::bool")]
    pub already_claimed: bool,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct ReferralSummary {
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub code: String,
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub balance: i64,
    #[serde(deserialize_with = "crate::rest::lenient::or_default")]
    pub counts: std::collections::HashMap<String, i64>,
    #[serde(deserialize_with = "crate::rest::lenient::or_default")]
    pub packages: Vec<ReferralPackage>,
    #[serde(deserialize_with = "crate::rest::lenient::or_default")]
    pub entries: Vec<ReferralSummaryEntries>,
    #[serde(rename = "dailyTasks", default, skip_serializing_if = "Option::is_none")]
    pub daily_tasks: Option<Vec<DailyJubitTask>>,
    #[serde(deserialize_with = "crate::rest::lenient::or_default")]
    pub rules: ReferralSummaryRules,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct ReferralPackage {
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub id: String,
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub duration_days: i64,
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub cost: i64,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_bool"
    )]
    pub enabled: Option<bool>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct ReferralSummaryEntries {
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub id: String,
    #[serde(deserialize_with = "crate::rest::lenient::float")]
    pub amount: f64,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub created_at: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub kind: Option<ReferralSummaryEntriesKind>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub task_id: Option<ItemDailyTaskId>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub reason: Option<String>,
}

/// One of: "signup", "invite", "redemption", "task", "companion".
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum ReferralSummaryEntriesKind {
    #[serde(rename = "signup")]
    Signup,
    #[serde(rename = "invite")]
    Invite,
    #[serde(rename = "redemption")]
    Redemption,
    #[serde(rename = "task")]
    Task,
    #[serde(rename = "companion")]
    Companion,
    /// A value this client does not know.
    #[default]
    #[serde(other)]
    Other,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct DailyJubitTask {
    #[serde(deserialize_with = "crate::rest::lenient::or_default")]
    pub id: ItemDailyTaskId,
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub reward: i64,
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub target: i64,
    #[serde(deserialize_with = "crate::rest::lenient::float")]
    pub progress: f64,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub day: String,
    #[serde(rename = "resetsAt", default, deserialize_with = "crate::rest::lenient::string")]
    pub resets_at: String,
    #[serde(deserialize_with = "crate::rest::lenient::bool")]
    pub eligible: bool,
    #[serde(deserialize_with = "crate::rest::lenient::bool")]
    pub claimable: bool,
    #[serde(deserialize_with = "crate::rest::lenient::bool")]
    pub claimed: bool,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct ReferralSummaryRules {
    #[serde(rename = "minAgeDays", default, deserialize_with = "crate::rest::lenient::int")]
    pub min_age_days: i64,
    #[serde(rename = "minActiveDays", default, deserialize_with = "crate::rest::lenient::int")]
    pub min_active_days: i64,
    #[serde(rename = "pointsPerInvite", default, deserialize_with = "crate::rest::lenient::int")]
    pub points_per_invite: i64,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct ReferralAPIRedeemResponse {
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub id: String,
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub duration_days: i64,
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub cost: i64,
}

/// `POST /api/v1/auth/tasks/claim`
pub fn claim_task(
    api: &AppApi,
    task_id: &ItemDailyTaskId,
    day: &str,
) -> Result<ReferralAPIClaimTaskResponse, ApiError> {
    let mut args = serde_json::Map::new();
    args.insert("taskId".into(), to_json(&task_id));
    args.insert("day".into(), to_json(&day));
    let response = api.execute_args_body(
        "referrals.referralAPI.claimTask#1",
        &Value::Object(args),
        Target::Gateway,
        None,
    )?;
    response.json()
}

/// `GET /api/v1/auth/referrals`
pub fn summary(api: &AppApi) -> Result<ReferralSummary, ApiError> {
    let mut args = serde_json::Map::new();
    let response = api.execute_args_body(
        "referrals.referralAPI.summary#1",
        &Value::Object(args),
        Target::Gateway,
        None,
    )?;
    response.json()
}

/// `POST /api/v1/auth/referrals/redeem`
pub fn redeem(
    api: &AppApi,
    package_id: &str,
    idempotency_key: &str,
    expected_cost: i64,
) -> Result<ReferralAPIRedeemResponse, ApiError> {
    let mut args = serde_json::Map::new();
    args.insert("packageId".into(), to_json(&package_id));
    args.insert("idempotencyKey".into(), to_json(&idempotency_key));
    args.insert("expectedCost".into(), to_json(&expected_cost));
    let response = api.execute_args_body(
        "referrals.referralAPI.redeem#1",
        &Value::Object(args),
        Target::Gateway,
        None,
    )?;
    response.json()
}
