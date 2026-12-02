use crate::app_api::react::Target;
use crate::app_api::{ApiError, AppApi};
use crate::rest::{flatten, to_json};
use serde::{Deserialize, Serialize};
use serde_json::Value;

/// `GET /api/v1/federation/device-code/{normalized}`
pub fn get_device_code(api: &AppApi) -> Result<DeviceCodeInfo, ApiError> {
    let mut args = serde_json::Map::new();
    let response = api.execute_args_body(
        "src/pages/SetupInstancePage.tsx.SetupInstancePage#1",
        &Value::Object(args),
        Target::Gateway,
        None,
    )?;
    response.json()
}

/// `POST /api/v1/federation/device-authorize`
pub fn authorize_device(
    api: &AppApi,
    device_data: Option<&serde_json::Value>,
    name: Option<&serde_json::Value>,
    description: Option<&serde_json::Value>,
) -> Result<DeviceAuthorized, ApiError> {
    let mut args = serde_json::Map::new();
    if let Some(value) = device_data {
        args.insert("deviceData".into(), value.clone());
    }
    if let Some(value) = name {
        args.insert("name".into(), value.clone());
    }
    if let Some(value) = description {
        args.insert("description".into(), value.clone());
    }
    let response = api.execute_args_body(
        "src/pages/SetupInstancePage.tsx.SetupInstancePage.handleAuthorize#1",
        &Value::Object(args),
        Target::Gateway,
        None,
    )?;
    response.json()
}

/// `POST /api/v1/federation/device-deny`
pub fn deny_device(api: &AppApi, device_data: Option<&serde_json::Value>) -> Result<crate::rest::Ack, ApiError> {
    let mut args = serde_json::Map::new();
    if let Some(value) = device_data {
        args.insert("deviceData".into(), value.clone());
    }
    let response = api.execute_args_body(
        "src/pages/SetupInstancePage.tsx.SetupInstancePage.handleDeny#1",
        &Value::Object(args),
        Target::Gateway,
        None,
    )?;
    response.json()
}

/// `GET /federation/device-code/:code` (`getDeviceCodeInfo`).
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct DeviceCodeInfo {
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub user_code: String,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub instance_url: String,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub expires_at: String,
}

/// `POST /federation/device-authorize`.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct DeviceAuthorized {
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub message: String,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub instance_name: String,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub instance_url: String,
}
