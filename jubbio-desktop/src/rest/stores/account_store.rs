//! Account HTTP requests, independent of Zustand callbacks and rendered state.
use crate::app_api::react::{Request, RequestBody};
use crate::app_api::{ApiError, AppApi};
use crate::rest::auth::{LinkedAccountsResponse, SwitchAccountResponse};
use crate::rest::hooks::use_auth_store::native_headers;
use serde::{Deserialize, Serialize};

/// auth.controller.js switchAccount: native clients authenticate the target session
/// with its refresh token (not a serialized UI account object).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NativeSwitchAccountRequest {
    pub session_id: String,
    pub refresh_token: String,
}

pub fn fetch_accounts(api: &AppApi, installation_id: Option<&str>) -> Result<LinkedAccountsResponse, ApiError> {
    api.execute_react(
        "src/stores/accountStore.ts.fetchAccounts#1",
        Request {
            headers: native_headers(installation_id)?,
            ..Default::default()
        },
    )?
    .json()
}

pub fn switch_account(
    api: &AppApi,
    request: &NativeSwitchAccountRequest,
    installation_id: Option<&str>,
) -> Result<SwitchAccountResponse, ApiError> {
    api.execute_react(
        "src/stores/accountStore.ts.switchAccount#1",
        Request {
            headers: native_headers(installation_id)?,
            body: Some(RequestBody::Json(crate::rest::to_json(request))),
            ..Default::default()
        },
    )?
    .json()
}
