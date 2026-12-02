use crate::app_api::react::Target;
use crate::app_api::{ApiError, AppApi};
use crate::rest::{flatten, to_json};
use serde::{Deserialize, Serialize};
use serde_json::Value;

/// `POST /api/v1/apps/inbox/{notification.id}/ack`
pub fn acknowledge_notification(
    api: &AppApi,
    notification: Option<&serde_json::Value>,
) -> Result<crate::rest::Ack, ApiError> {
    let mut args = serde_json::Map::new();
    if let Some(value) = notification {
        args.insert("notification".into(), value.clone());
    }
    let response = api.execute_args_body(
        "src/hooks/useAppNotifications.ts.useAppNotifications.receive#1",
        &Value::Object(args),
        Target::Gateway,
        None,
    )?;
    response.json()
}

/// `GET /api/v1/apps/inbox`
pub fn sync_inbox(api: &AppApi) -> Result<crate::rest::Data<Vec<crate::rest::apps::AppInboxRow>>, ApiError> {
    let mut args = serde_json::Map::new();
    let response = api.execute_args_body(
        "src/hooks/useAppNotifications.ts.useAppNotifications.sync#1",
        &Value::Object(args),
        Target::Gateway,
        None,
    )?;
    response.json()
}
