//! clientLogs.controller.js submitLogs. Local IndexedDB ids/flushed flags are not wire fields.
use crate::app_api::react::{Request, RequestBody};
use crate::app_api::{ApiError, AppApi};
use reqwest::header::{HeaderMap, HeaderValue, AUTHORIZATION, CONTENT_TYPE};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ClientLogLevel {
    Error,
    Warn,
}
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ClientLogCategory {
    Voice,
    Ws,
    Api,
    Render,
    Unhandled,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ClientLogEntry {
    pub level: ClientLogLevel,
    pub category: ClientLogCategory,
    pub message: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub stack: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub source: Option<String>,
    /// The backend deliberately stores arbitrary structured diagnostic metadata.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub metadata: Option<HashMap<String, serde_json::Value>>,
    pub url: String,
    #[serde(rename = "userAgent")]
    pub user_agent: String,
    pub timestamp: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ClientLogsAccepted {
    pub success: bool,
    pub message: String,
    pub accepted: i64,
}

pub fn report_errors(
    api: &AppApi,
    entries: &[ClientLogEntry],
    token: Option<&str>,
) -> Result<ClientLogsAccepted, ApiError> {
    let mut headers = HeaderMap::new();
    headers.insert(CONTENT_TYPE, HeaderValue::from_static("application/json"));
    if let Some(token) = token {
        let mut value = HeaderValue::from_str(&format!("Bearer {token}"))
            .map_err(|_| ApiError::local("invalid authorization header"))?;
        value.set_sensitive(true);
        headers.insert(AUTHORIZATION, value);
    }
    api.execute_react(
        "src/services/errorLogService.ts.ErrorLogService.flush#1",
        Request {
            headers,
            body: Some(RequestBody::Json(serde_json::json!({"logs": entries}))),
            ..Default::default()
        },
    )?
    .json()
}
