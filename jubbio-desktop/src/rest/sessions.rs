use crate::app_api::react::Target;
use crate::app_api::{ApiError, AppApi};
use crate::rest::{flatten, to_json};
use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct SessionsResponse {
    #[serde(deserialize_with = "crate::rest::lenient::or_default")]
    pub sessions: Vec<Session>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Session {
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub id: String,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub device_id: String,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub ip_address: String,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub user_agent: String,
    #[serde(deserialize_with = "crate::rest::lenient::or_default")]
    pub session_type: SessionSessionType,
    #[serde(deserialize_with = "crate::rest::lenient::bool")]
    pub is_active: bool,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub created_at: String,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub last_activity: String,
    #[serde(deserialize_with = "crate::rest::lenient::or_default")]
    pub session_data: std::collections::HashMap<String, serde_json::Value>,
    #[serde(deserialize_with = "crate::rest::lenient::or_default")]
    pub security_context: std::collections::HashMap<String, serde_json::Value>,
}

/// One of: "web", "mobile", "desktop".
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum SessionSessionType {
    #[serde(rename = "web")]
    Web,
    #[serde(rename = "mobile")]
    Mobile,
    #[serde(rename = "desktop")]
    Desktop,
    /// A value this client does not know.
    #[default]
    #[serde(other)]
    Other,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct EndAllSessionsResponse {
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub message: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct UpdateSessionDataResponse {
    #[serde(deserialize_with = "crate::rest::lenient::or_default")]
    pub session_data: std::collections::HashMap<String, serde_json::Value>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct PatchSessionDataResponse {
    #[serde(deserialize_with = "crate::rest::lenient::or_default")]
    pub session_data: std::collections::HashMap<String, serde_json::Value>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct UpdateSecurityContextResponse {
    #[serde(deserialize_with = "crate::rest::lenient::or_default")]
    pub security_context: std::collections::HashMap<String, serde_json::Value>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct PatchSecurityContextResponse {
    #[serde(deserialize_with = "crate::rest::lenient::or_default")]
    pub security_context: std::collections::HashMap<String, serde_json::Value>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct SessionStats {
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub total_sessions: i64,
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub active_sessions: i64,
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub inactive_sessions: i64,
    #[serde(deserialize_with = "crate::rest::lenient::or_default")]
    pub sessions_by_type: std::collections::HashMap<String, i64>,
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub total_devices: i64,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub most_common_ip: String,
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub average_session_duration_minutes: i64,
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub sessions_last_24h: i64,
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub last_activity_timestamp: i64,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct DeviceActivity {
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub device_id: String,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub device_name: String,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub device_type: String,
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub total_sessions: i64,
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub active_sessions: i64,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub last_used: String,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub created_at: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct SessionLimit {
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub current_sessions: i64,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub max_sessions: String,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_float"
    )]
    pub usage_percentage: Option<f64>,
}

/// `GET /api/v1/auth/sessions`
pub fn get_sessions(api: &AppApi) -> Result<SessionsResponse, ApiError> {
    let mut args = serde_json::Map::new();
    let response = api.execute_args_body("sessions.getSessions#1", &Value::Object(args), Target::Gateway, None)?;
    response.json()
}

/// `DELETE /api/v1/auth/sessions/{sessionId}`
pub fn end_session(api: &AppApi, session_id: &str) -> Result<(), ApiError> {
    let mut args = serde_json::Map::new();
    args.insert("sessionId".into(), to_json(&session_id));
    let response = api.execute_args_body("sessions.endSession#1", &Value::Object(args), Target::Gateway, None)?;
    response.json::<serde_json::Value>().map(|_| ())
}

/// `DELETE /api/v1/auth/sessions`
pub fn end_all_sessions(api: &AppApi) -> Result<EndAllSessionsResponse, ApiError> {
    let mut args = serde_json::Map::new();
    let response = api.execute_args_body("sessions.endAllSessions#1", &Value::Object(args), Target::Gateway, None)?;
    response.json()
}

/// `PUT /api/v1/auth/sessions/{sessionId}/data`
pub fn update_session_data(
    api: &AppApi,
    session_id: &str,
    session_data: &std::collections::HashMap<String, serde_json::Value>,
) -> Result<UpdateSessionDataResponse, ApiError> {
    let mut args = serde_json::Map::new();
    args.insert("sessionId".into(), to_json(&session_id));
    args.insert("sessionData".into(), to_json(&session_data));
    let response = api.execute_args_body(
        "sessions.updateSessionData#1",
        &Value::Object(args),
        Target::Gateway,
        None,
    )?;
    response.json()
}

/// `PATCH /api/v1/auth/sessions/{sessionId}/data`
pub fn patch_session_data(
    api: &AppApi,
    session_id: &str,
    session_data: &std::collections::HashMap<String, serde_json::Value>,
) -> Result<PatchSessionDataResponse, ApiError> {
    let mut args = serde_json::Map::new();
    args.insert("sessionId".into(), to_json(&session_id));
    args.insert("sessionData".into(), to_json(&session_data));
    let response = api.execute_args_body(
        "sessions.patchSessionData#1",
        &Value::Object(args),
        Target::Gateway,
        None,
    )?;
    response.json()
}

/// `PUT /api/v1/auth/sessions/{sessionId}/security`
pub fn update_security_context(
    api: &AppApi,
    session_id: &str,
    security_context: &std::collections::HashMap<String, serde_json::Value>,
) -> Result<UpdateSecurityContextResponse, ApiError> {
    let mut args = serde_json::Map::new();
    args.insert("sessionId".into(), to_json(&session_id));
    args.insert("securityContext".into(), to_json(&security_context));
    let response = api.execute_args_body(
        "sessions.updateSecurityContext#1",
        &Value::Object(args),
        Target::Gateway,
        None,
    )?;
    response.json()
}

/// `PATCH /api/v1/auth/sessions/{sessionId}/security`
pub fn patch_security_context(
    api: &AppApi,
    session_id: &str,
    security_context: &std::collections::HashMap<String, serde_json::Value>,
) -> Result<PatchSecurityContextResponse, ApiError> {
    let mut args = serde_json::Map::new();
    args.insert("sessionId".into(), to_json(&session_id));
    args.insert("securityContext".into(), to_json(&security_context));
    let response = api.execute_args_body(
        "sessions.patchSecurityContext#1",
        &Value::Object(args),
        Target::Gateway,
        None,
    )?;
    response.json()
}

/// `GET /api/v1/auth/analytics/session-stats`
pub fn get_session_stats(api: &AppApi) -> Result<SessionStats, ApiError> {
    let mut args = serde_json::Map::new();
    let response = api.execute_args_body(
        "sessions.getSessionStats#1",
        &Value::Object(args),
        Target::Gateway,
        None,
    )?;
    response.json()
}

/// `GET /api/v1/auth/analytics/device-activity`
pub fn get_device_activity(api: &AppApi) -> Result<Vec<DeviceActivity>, ApiError> {
    let mut args = serde_json::Map::new();
    let response = api.execute_args_body(
        "sessions.getDeviceActivity#1",
        &Value::Object(args),
        Target::Gateway,
        None,
    )?;
    response.json()
}

/// `GET /api/v1/auth/analytics/session-limit`
pub fn get_session_limit(api: &AppApi) -> Result<SessionLimit, ApiError> {
    let mut args = serde_json::Map::new();
    let response = api.execute_args_body(
        "sessions.getSessionLimit#1",
        &Value::Object(args),
        Target::Gateway,
        None,
    )?;
    response.json()
}
