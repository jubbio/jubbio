use crate::app_api::react::Target;
use crate::app_api::{ApiError, AppApi};
use crate::rest::{flatten, to_json};
use serde::{Deserialize, Serialize};
use serde_json::Value;

/// `POST /api/v1/guilds`
pub fn create_guild(
    api: &AppApi,
    instance_base: &str,
    args0: &serde_json::Value,
    name: Option<&serde_json::Value>,
) -> Result<crate::rest::guilds::CreateGuildResponse, ApiError> {
    let mut args = serde_json::Map::new();
    flatten(&mut args, args0);
    if let Some(value) = name {
        args.insert("name".into(), value.clone());
    }
    let response = api.execute_args_body(
        "src/components/app/instance/CreateInstanceGuildModal.tsx.CreateInstanceGuildModal#1",
        &Value::Object(args),
        Target::Instance(instance_base),
        None,
    )?;
    response.json()
}
