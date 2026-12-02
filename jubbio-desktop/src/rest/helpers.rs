use crate::app_api::react::Target;
use crate::app_api::{ApiError, AppApi};
use crate::rest::{flatten, to_json};
use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct CachedApiGetOptions {
    #[serde(
        rename = "ttlMs",
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_int"
    )]
    pub ttl_ms: Option<i64>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_bool"
    )]
    pub force: Option<bool>,
}

/// `GET {url}`
pub fn api_get<T: serde::de::DeserializeOwned>(api: &AppApi, url: &str) -> Result<T, ApiError> {
    let mut args = serde_json::Map::new();
    args.insert("url".into(), to_json(&url));
    let response = api.execute_args_body("helpers.apiGet#1", &Value::Object(args), Target::Gateway, None)?;
    response.json()
}

/// `POST {url}`
pub fn api_post<T: serde::de::DeserializeOwned>(
    api: &AppApi,
    url: &str,
    data: Option<&serde_json::Value>,
) -> Result<T, ApiError> {
    let mut args = serde_json::Map::new();
    args.insert("url".into(), to_json(&url));
    if let Some(value) = data {
        args.insert("data".into(), to_json(&value));
    }
    let response = api.execute_args_body("helpers.apiPost#1", &Value::Object(args), Target::Gateway, None)?;
    response.json()
}

/// `PATCH {url}`
pub fn api_patch<T: serde::de::DeserializeOwned>(
    api: &AppApi,
    url: &str,
    data: Option<&serde_json::Value>,
) -> Result<T, ApiError> {
    let mut args = serde_json::Map::new();
    args.insert("url".into(), to_json(&url));
    if let Some(value) = data {
        args.insert("data".into(), to_json(&value));
    }
    let response = api.execute_args_body("helpers.apiPatch#1", &Value::Object(args), Target::Gateway, None)?;
    response.json()
}

/// `PUT {url}`
pub fn api_put<T: serde::de::DeserializeOwned>(
    api: &AppApi,
    url: &str,
    data: Option<&serde_json::Value>,
) -> Result<T, ApiError> {
    let mut args = serde_json::Map::new();
    args.insert("url".into(), to_json(&url));
    if let Some(value) = data {
        args.insert("data".into(), to_json(&value));
    }
    let response = api.execute_args_body("helpers.apiPut#1", &Value::Object(args), Target::Gateway, None)?;
    response.json()
}

/// `DELETE {url}`
pub fn api_delete<T: serde::de::DeserializeOwned>(api: &AppApi, url: &str) -> Result<T, ApiError> {
    let mut args = serde_json::Map::new();
    args.insert("url".into(), to_json(&url));
    let response = api.execute_args_body("helpers.apiDelete#1", &Value::Object(args), Target::Gateway, None)?;
    response.json()
}

/// `GET {url}`
pub fn cached_api_get<T: serde::de::DeserializeOwned>(
    api: &AppApi,
    cache_key: &str,
    url: &str,
    options: Option<&CachedApiGetOptions>,
) -> Result<T, ApiError> {
    let mut args = serde_json::Map::new();
    args.insert("cacheKey".into(), to_json(&cache_key));
    args.insert("url".into(), to_json(&url));
    if let Some(value) = options {
        args.insert("options".into(), to_json(&value));
    }
    let response = api.execute_args_body("helpers.cachedApiGet#1", &Value::Object(args), Target::Gateway, None)?;
    response.json()
}
