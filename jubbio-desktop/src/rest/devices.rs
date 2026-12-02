use crate::app_api::react::Target;
use crate::app_api::{ApiError, AppApi};
use crate::rest::{flatten, to_json};
use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct DevicesResponse {
    #[serde(deserialize_with = "crate::rest::lenient::or_default")]
    pub devices: Vec<Device>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Device {
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub id: String,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub name: String,
    #[serde(deserialize_with = "crate::rest::lenient::or_default")]
    pub r#type: ItemDeviceType,
    #[serde(deserialize_with = "crate::rest::lenient::bool")]
    pub is_trusted: bool,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub last_used: String,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub created_at: String,
    #[serde(deserialize_with = "crate::rest::lenient::or_default")]
    pub location_data: LocationData,
    #[serde(deserialize_with = "crate::rest::lenient::or_default")]
    pub capabilities: DeviceCapabilities,
}

/// One of: "mobile", "desktop", "tablet", "unknown".
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum ItemDeviceType {
    #[serde(rename = "mobile")]
    Mobile,
    #[serde(rename = "desktop")]
    Desktop,
    #[serde(rename = "tablet")]
    Tablet,
    #[serde(rename = "unknown")]
    Unknown,
    /// A value this client does not know.
    #[default]
    #[serde(other)]
    Other,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct LocationData {
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub city: Option<String>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub region: Option<String>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub country_name: Option<String>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub timezone: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct DeviceCapabilities {
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub browser: String,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub os: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct TrustDeviceResponse {
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub message: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct UntrustDeviceResponse {
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub message: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct RemoveDeviceResponse {
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub message: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct UpdateDeviceNameResponse {
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub message: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct UpdateDeviceTrustResponse {
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub message: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct UpdateDeviceLocationResponse {
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub message: String,
    #[serde(deserialize_with = "crate::rest::lenient::bool")]
    pub success: bool,
    #[serde(deserialize_with = "crate::rest::lenient::or_default")]
    pub location_data: serde_json::Map<String, serde_json::Value>,
}

/// `PUT /auth/devices/push-token`. auth-service answers `sendSuccess('PUSH_TOKEN_SAVED', { device_id })`, that is
/// `{ success, device_id, message }` (the web type nests it under `data`, which the backend never does).
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct SavePushTokenResponse {
    #[serde(deserialize_with = "crate::rest::lenient::bool")]
    pub success: bool,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub message: String,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub device_id: String,
}

/// `GET /api/v1/auth/devices`
pub fn get_devices(api: &AppApi) -> Result<DevicesResponse, ApiError> {
    let mut args = serde_json::Map::new();
    let response = api.execute_args_body("devices.getDevices#1", &Value::Object(args), Target::Gateway, None)?;
    response.json()
}

/// `PATCH /api/v1/auth/devices/{deviceId}/trust`
pub fn trust_device(api: &AppApi, device_id: &str) -> Result<TrustDeviceResponse, ApiError> {
    let mut args = serde_json::Map::new();
    args.insert("deviceId".into(), to_json(&device_id));
    let response = api.execute_args_body("devices.trustDevice#1", &Value::Object(args), Target::Gateway, None)?;
    response.json()
}

/// `PATCH /api/v1/auth/devices/{deviceId}/untrust`
pub fn untrust_device(api: &AppApi, device_id: &str) -> Result<UntrustDeviceResponse, ApiError> {
    let mut args = serde_json::Map::new();
    args.insert("deviceId".into(), to_json(&device_id));
    let response = api.execute_args_body("devices.untrustDevice#1", &Value::Object(args), Target::Gateway, None)?;
    response.json()
}

/// `DELETE /api/v1/auth/devices/{deviceId}`
pub fn remove_device(api: &AppApi, device_id: &str) -> Result<RemoveDeviceResponse, ApiError> {
    let mut args = serde_json::Map::new();
    args.insert("deviceId".into(), to_json(&device_id));
    let response = api.execute_args_body("devices.removeDevice#1", &Value::Object(args), Target::Gateway, None)?;
    response.json()
}

/// `PATCH /api/v1/auth/devices/{deviceId}`
pub fn update_device_name(api: &AppApi, device_id: &str, name: &str) -> Result<UpdateDeviceNameResponse, ApiError> {
    let mut args = serde_json::Map::new();
    args.insert("deviceId".into(), to_json(&device_id));
    args.insert("name".into(), to_json(&name));
    let response = api.execute_args_body(
        "devices.updateDeviceName#1",
        &Value::Object(args),
        Target::Gateway,
        None,
    )?;
    response.json()
}

/// `PATCH /api/v1/auth/devices/{deviceId}/trust`
pub fn update_device_trust(
    api: &AppApi,
    device_id: &str,
    is_trusted: bool,
) -> Result<UpdateDeviceTrustResponse, ApiError> {
    let mut args = serde_json::Map::new();
    args.insert("deviceId".into(), to_json(&device_id));
    args.insert("isTrusted".into(), to_json(&is_trusted));
    let response = api.execute_args_body(
        "devices.updateDeviceTrust#1",
        &Value::Object(args),
        Target::Gateway,
        None,
    )?;
    response.json()
}

/// `PATCH /api/v1/auth/devices/{deviceId}/location`
pub fn update_device_location(
    api: &AppApi,
    device_id: &str,
    location_data: &LocationData,
) -> Result<UpdateDeviceLocationResponse, ApiError> {
    let mut args = serde_json::Map::new();
    args.insert("deviceId".into(), to_json(&device_id));
    args.insert("locationData".into(), to_json(&location_data));
    let response = api.execute_args_body(
        "devices.updateDeviceLocation#1",
        &Value::Object(args),
        Target::Gateway,
        None,
    )?;
    response.json()
}

/// `PUT /api/v1/auth/devices/push-token`
pub fn save_push_token(
    api: &AppApi,
    fcm_token: &str,
    platform: Option<i64>,
) -> Result<SavePushTokenResponse, ApiError> {
    let mut args = serde_json::Map::new();
    args.insert("fcmToken".into(), to_json(&fcm_token));
    if let Some(value) = platform {
        args.insert("platform".into(), to_json(&value));
    }
    let response = api.execute_args_body("devices.savePushToken#1", &Value::Object(args), Target::Gateway, None)?;
    response.json()
}
