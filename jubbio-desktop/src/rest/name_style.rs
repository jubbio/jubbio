use crate::app_api::react::Target;
use crate::app_api::{ApiError, AppApi};
use crate::rest::{flatten, to_json};
use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct NameStyleAPIGetBatchResponse {
    #[serde(deserialize_with = "crate::rest::lenient::or_default")]
    pub styles: std::collections::HashMap<String, String>,
    #[serde(default)]
    pub effects: std::collections::HashMap<String, Value>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct NameStyleAPISetOwnResponse {
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub name_style: Option<String>,
}

/// `GET /api/v1/auth/users/name-styles`
pub fn get_batch(api: &AppApi, ids: &[i64]) -> Result<NameStyleAPIGetBatchResponse, ApiError> {
    let mut args = serde_json::Map::new();
    args.insert("ids".into(), to_json(&ids));
    let response = api.execute_args_body(
        "nameStyle.nameStyleAPI.getBatch#1",
        &Value::Object(args),
        Target::Gateway,
        None,
    )?;
    response.json()
}

/// `PUT /api/v1/auth/me/name-style`
pub fn set_own(api: &AppApi, style: Option<&str>) -> Result<NameStyleAPISetOwnResponse, ApiError> {
    let mut args = serde_json::Map::new();
    if let Some(value) = style {
        args.insert("style".into(), to_json(&value));
    }
    let response = api.execute_args_body(
        "nameStyle.nameStyleAPI.setOwn#1",
        &Value::Object(args),
        Target::Gateway,
        None,
    )?;
    response.json()
}
