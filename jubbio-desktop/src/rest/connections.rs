use crate::app_api::react::Target;
use crate::app_api::{ApiError, AppApi};
use crate::rest::{flatten, to_json};
use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct ConnectionProvider {
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub id: String,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub name: String,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub color: String,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub icon: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct UserConnection {
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub id: String,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub r#type: String,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub name: String,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub provider_user_id: String,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub provider_username: String,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub provider_avatar: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub metadata: Option<std::collections::HashMap<String, serde_json::Value>>,
    #[serde(deserialize_with = "crate::rest::lenient::bool")]
    pub is_visible: bool,
    #[serde(deserialize_with = "crate::rest::lenient::bool")]
    pub is_verified: bool,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub connected_at: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct ConnectionsAPIAuthorizeResponse {
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub url: String,
}

/// `GET /api/v1/connections/providers`
pub fn get_providers(api: &AppApi) -> Result<Vec<ConnectionProvider>, ApiError> {
    let mut args = serde_json::Map::new();
    let response = api.execute_args_body(
        "connections.ConnectionsAPI.getProviders#1",
        &Value::Object(args),
        Target::Gateway,
        None,
    )?;
    response.json()
}

/// `GET /api/v1/connections`
pub fn get_user_connections(api: &AppApi) -> Result<Vec<UserConnection>, ApiError> {
    let mut args = serde_json::Map::new();
    let response = api.execute_args_body(
        "connections.ConnectionsAPI.getUserConnections#1",
        &Value::Object(args),
        Target::Gateway,
        None,
    )?;
    response.json()
}

/// `GET /api/v1/connections/{provider}/authorize`
pub fn authorize(api: &AppApi, provider: &str) -> Result<ConnectionsAPIAuthorizeResponse, ApiError> {
    let mut args = serde_json::Map::new();
    args.insert("provider".into(), to_json(&provider));
    let response = api.execute_args_body(
        "connections.ConnectionsAPI.authorize#1",
        &Value::Object(args),
        Target::Gateway,
        None,
    )?;
    response.json()
}

/// `DELETE /api/v1/connections/{provider}`
pub fn disconnect(api: &AppApi, provider: &str) -> Result<(), ApiError> {
    let mut args = serde_json::Map::new();
    args.insert("provider".into(), to_json(&provider));
    let response = api.execute_args_body(
        "connections.ConnectionsAPI.disconnect#1",
        &Value::Object(args),
        Target::Gateway,
        None,
    )?;
    response.json::<serde_json::Value>().map(|_| ())
}

/// `PATCH /api/v1/connections/{provider}/visibility`
pub fn update_visibility(api: &AppApi, provider: &str, is_visible: bool) -> Result<(), ApiError> {
    let mut args = serde_json::Map::new();
    args.insert("provider".into(), to_json(&provider));
    args.insert("isVisible".into(), to_json(&is_visible));
    let response = api.execute_args_body(
        "connections.ConnectionsAPI.updateVisibility#1",
        &Value::Object(args),
        Target::Gateway,
        None,
    )?;
    response.json::<serde_json::Value>().map(|_| ())
}

/// `GET /api/v1/connections/user/{userId}`
pub fn get_user_public_connections(api: &AppApi, user_id: i64) -> Result<Vec<UserConnection>, ApiError> {
    let mut args = serde_json::Map::new();
    args.insert("userId".into(), to_json(&user_id));
    let response = api.execute_args_body(
        "connections.ConnectionsAPI.getUserPublicConnections#1",
        &Value::Object(args),
        Target::Gateway,
        None,
    )?;
    response.json()
}
