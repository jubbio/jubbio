use crate::app_api::react::Target;
use crate::app_api::{ApiError, AppApi};
use crate::rest::{flatten, to_json};
use serde::{Deserialize, Serialize};
use serde_json::Value;

/// `PUT /api/v1/guilds/{serverId}/ownership`
pub fn transfer_ownership_with_password(
    api: &AppApi,
    args0: &serde_json::Value,
    password: Option<&serde_json::Value>,
    access_token: Option<&serde_json::Value>,
) -> Result<crate::rest::guilds::TransferOwnershipResponse, ApiError> {
    let mut args = serde_json::Map::new();
    flatten(&mut args, args0);
    if let Some(value) = password {
        args.insert("password".into(), value.clone());
    }
    if let Some(value) = access_token {
        args.insert("accessToken".into(), value.clone());
    }
    let response = api.execute_args_body(
        "src/components/app/server/settings/OwnershipSettings.tsx.OwnershipSettings#1",
        &Value::Object(args),
        Target::Gateway,
        None,
    )?;
    response.json()
}

/// `PUT /api/v1/guilds/{serverId}/ownership`
pub fn transfer_ownership_with_google(
    api: &AppApi,
    args0: &serde_json::Value,
    id_token: Option<&serde_json::Value>,
    access_token: Option<&serde_json::Value>,
) -> Result<crate::rest::guilds::TransferOwnershipResponse, ApiError> {
    let mut args = serde_json::Map::new();
    flatten(&mut args, args0);
    if let Some(value) = id_token {
        args.insert("idToken".into(), value.clone());
    }
    if let Some(value) = access_token {
        args.insert("accessToken".into(), value.clone());
    }
    let response = api.execute_args_body(
        "src/components/app/server/settings/OwnershipSettings.tsx.OwnershipSettings#2",
        &Value::Object(args),
        Target::Gateway,
        None,
    )?;
    response.json()
}

/// `PUT /api/v1/guilds/{serverId}/ownership`
pub fn confirm_ownership_transfer(
    api: &AppApi,
    args0: &serde_json::Value,
    pending_transfer: Option<&serde_json::Value>,
    code: Option<&serde_json::Value>,
    access_token: Option<&serde_json::Value>,
) -> Result<crate::rest::guilds::TransferOwnershipResponse, ApiError> {
    let mut args = serde_json::Map::new();
    flatten(&mut args, args0);
    if let Some(value) = pending_transfer {
        args.insert("pendingTransfer".into(), value.clone());
    }
    if let Some(value) = code {
        args.insert("code".into(), value.clone());
    }
    if let Some(value) = access_token {
        args.insert("accessToken".into(), value.clone());
    }
    let response = api.execute_args_body(
        "src/components/app/server/settings/OwnershipSettings.tsx.OwnershipSettings#3",
        &Value::Object(args),
        Target::Gateway,
        None,
    )?;
    response.json()
}
