use crate::app_api::react::Target;
use crate::app_api::{ApiError, AppApi};
use crate::rest::{flatten, to_json};
use serde::{Deserialize, Serialize};
use serde_json::Value;

/// `GET {instance.url}/api/health`
pub fn check_instance_health(
    api: &AppApi,
    instance: &crate::rest::stores::instance_store::JoinedInstance,
) -> Result<(), ApiError> {
    let mut args = serde_json::Map::new();
    args.insert("instance".into(), to_json(&instance));
    let response = api.execute_args_body(
        "src/services/instanceConnection.ts.checkInstanceHealth#1",
        &Value::Object(args),
        Target::External,
        None,
    )?;
    // The web client only asks whether the answer is a 2xx; the body is not read.
    response.bytes().map(|_| ())
}
