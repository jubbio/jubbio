use crate::app_api::react::Target;
use crate::app_api::{ApiError, AppApi};
use crate::rest::{flatten, to_json};
use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct StartupResponse {
    #[serde(deserialize_with = "crate::rest::lenient::or_default")]
    pub sections: std::collections::HashMap<String, StartupSection>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct StartupSection {
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub status: i64,
    pub data: serde_json::Value,
}

/// `GET /api/v1/users/@me/inbox-bootstrap`
pub fn inbox_bootstrap(api: &AppApi) -> Result<StartupResponse, ApiError> {
    let mut args = serde_json::Map::new();
    let response = api.execute_args_body("startup.inboxBootstrap#1", &Value::Object(args), Target::Gateway, None)?;
    response.json()
}
