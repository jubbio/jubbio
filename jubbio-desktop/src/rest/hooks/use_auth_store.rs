//! The hook's two native refresh requests. Zustand's `get`/`set` callbacks are
//! UI implementation details and must never be serialized into an HTTP API.
use crate::app_api::react::{Request, RequestBody};
use crate::app_api::{ApiError, AppApi};
use crate::rest::auth::RefreshResponse;
use reqwest::header::{HeaderMap, HeaderValue, CONTENT_TYPE};
use serde::{Deserialize, Serialize};

/// auth.controller.js refresh: native clients supply the refresh token in JSON.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NativeRefreshRequest {
    pub refresh_token: String,
}

pub(crate) fn native_headers(installation_id: Option<&str>) -> Result<HeaderMap, ApiError> {
    let mut headers = HeaderMap::new();
    headers.insert(CONTENT_TYPE, HeaderValue::from_static("application/json"));
    headers.insert("x-client-type", HeaderValue::from_static("desktop"));
    if let Some(id) = installation_id {
        headers.insert(
            "x-installation-id",
            HeaderValue::from_str(id).map_err(|_| ApiError::local("invalid installation id header"))?,
        );
    }
    Ok(headers)
}

pub fn refresh_session_token(
    api: &AppApi,
    request: &NativeRefreshRequest,
    installation_id: Option<&str>,
) -> Result<RefreshResponse, ApiError> {
    api.execute_react(
        "src/hooks/useAuthStore.ts.refreshToken#1",
        Request {
            headers: native_headers(installation_id)?,
            body: Some(RequestBody::Json(crate::rest::to_json(request))),
            ..Default::default()
        },
    )?
    .json()
}

pub fn bootstrap_session(
    api: &AppApi,
    request: &NativeRefreshRequest,
    installation_id: Option<&str>,
) -> Result<RefreshResponse, ApiError> {
    api.execute_react(
        "src/hooks/useAuthStore.ts.bootstrapAuth#1",
        Request {
            headers: native_headers(installation_id)?,
            body: Some(RequestBody::Json(crate::rest::to_json(request))),
            ..Default::default()
        },
    )?
    .json()
}
