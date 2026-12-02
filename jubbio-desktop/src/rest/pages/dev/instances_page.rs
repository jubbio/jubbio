use crate::app_api::react::Target;
use crate::app_api::{ApiError, AppApi};
use crate::rest::{flatten, to_json};
use serde::{Deserialize, Serialize};
use serde_json::Value;

/// `GET /api/v1/federation/instances/me`
pub fn list_own_instances(api: &AppApi) -> Result<OwnInstancesResponse, ApiError> {
    let mut args = serde_json::Map::new();
    let response = api.execute_args_body(
        "src/pages/dev/InstancesPage.tsx.InstancesPage.fetchInstances#1",
        &Value::Object(args),
        Target::Gateway,
        None,
    )?;
    response.json()
}

/// `POST /api/v1/federation/instances/register`
pub fn register_instance(
    api: &AppApi,
    name: Option<&serde_json::Value>,
    url: Option<&serde_json::Value>,
    description: Option<&serde_json::Value>,
) -> Result<RegisterInstanceResponse, ApiError> {
    let mut args = serde_json::Map::new();
    if let Some(value) = name {
        args.insert("name".into(), value.clone());
    }
    if let Some(value) = url {
        args.insert("url".into(), value.clone());
    }
    if let Some(value) = description {
        args.insert("description".into(), value.clone());
    }
    let response = api.execute_args_body(
        "src/pages/dev/InstancesPage.tsx.InstancesPage.handleCreate#1",
        &Value::Object(args),
        Target::Gateway,
        None,
    )?;
    response.json()
}

/// `DELETE /api/v1/federation/instances/{deleteTarget.id}`
pub fn delete_instance(
    api: &AppApi,
    delete_target: Option<&serde_json::Value>,
) -> Result<DeleteInstanceResponse, ApiError> {
    let mut args = serde_json::Map::new();
    if let Some(value) = delete_target {
        args.insert("deleteTarget".into(), value.clone());
    }
    let response = api.execute_args_body(
        "src/pages/dev/InstancesPage.tsx.InstancesPage.handleDelete#1",
        &Value::Object(args),
        Target::Gateway,
        None,
    )?;
    response.json()
}

/// `Instance.toOwnerProfile()` of auth-service.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct OwnedInstance {
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub id: String,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub name: String,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub url: String,
    #[serde(deserialize_with = "crate::rest::lenient::opt_string")]
    pub description: Option<String>,
    #[serde(deserialize_with = "crate::rest::lenient::opt_string")]
    pub icon_url: Option<String>,
    #[serde(deserialize_with = "crate::rest::lenient::opt_string")]
    pub api_key: Option<String>,
    #[serde(deserialize_with = "crate::rest::lenient::bool")]
    pub is_public: bool,
    #[serde(deserialize_with = "crate::rest::lenient::bool")]
    pub is_verified: bool,
    /// `pending`, `active`, `suspended` or `revoked`.
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub status: String,
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub member_count: i64,
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub online_count: i64,
    #[serde(deserialize_with = "crate::rest::lenient::opt_string")]
    pub last_heartbeat: Option<String>,
    #[serde(deserialize_with = "crate::rest::lenient::opt_string")]
    pub version: Option<String>,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub created_at: String,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub updated_at: String,
}

/// `GET /federation/instances/me`.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct OwnInstancesResponse {
    #[serde(deserialize_with = "crate::rest::lenient::or_default")]
    pub instances: Vec<OwnedInstance>,
}

/// `POST /federation/instances/register` (201). The secret is shown only this once.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct RegisterInstanceResponse {
    pub instance: OwnedInstance,
    #[serde(rename = "apiKey", deserialize_with = "crate::rest::lenient::string")]
    pub api_key: String,
    #[serde(rename = "apiSecret", deserialize_with = "crate::rest::lenient::string")]
    pub api_secret: String,
}

/// `DELETE /federation/instances/:id`: `{ message }`.
pub type DeleteInstanceResponse = crate::rest::Ack;
