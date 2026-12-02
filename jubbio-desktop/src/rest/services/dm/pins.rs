use crate::app_api::react::Target;
use crate::app_api::{ApiError, AppApi};
use crate::rest::{flatten, to_json};
use serde::{Deserialize, Serialize};
use serde_json::Value;

mod state;
pub use state::DMPinState;

/// The same request as toggleDMPin, with a typed response so the store can apply its version.
pub fn set_dm_pin(api: &AppApi, channel: &str, pinned: bool) -> Result<DMPinState, ApiError> {
    #[derive(Deserialize)]
    struct Response { success: bool, pin: DMPinState }
    let response: Response = api.execute_react("src/services/dm/pins.ts.toggleDMPin#1", crate::app_api::react::Request {
        bindings: &[("channelId", channel)],
        body: Some(crate::app_api::react::RequestBody::Json(serde_json::json!({"pinned": pinned}))),
        ..Default::default()
    })?.json()?;
    if !response.success || response.pin.channel_id != channel || !response.pin.valid() {
        return Err(ApiError::local(crate::i18n::tr("auth.unexpectedError")));
    }
    Ok(response.pin)
}

/// `PATCH /api/v1/users/@me/channels/{channelId}/pin`
pub fn toggle_dm_pin(api: &AppApi, channel_id: &str, channel: Option<&serde_json::Value>) -> Result<(), ApiError> {
    let mut args = serde_json::Map::new();
    args.insert("channelId".into(), to_json(&channel_id));
    if let Some(value) = channel {
        args.insert("channel".into(), value.clone());
    }
    let response = api.execute_args_body(
        "src/services/dm/pins.ts.toggleDMPin#1",
        &Value::Object(args),
        Target::Gateway,
        None,
    )?;
    response.json::<serde_json::Value>().map(|_| ())
}

/// `POST /api/v1/users/@me/channels/pins/import`
pub fn import_legacy_dm_pins(api: &AppApi, pins: Option<&serde_json::Value>) -> Result<(), ApiError> {
    let mut args = serde_json::Map::new();
    if let Some(value) = pins {
        args.insert("pins".into(), value.clone());
    }
    let response = api.execute_args_body(
        "src/services/dm/pins.ts.importLegacyDMPins#1",
        &Value::Object(args),
        Target::Gateway,
        None,
    )?;
    response.json::<serde_json::Value>().map(|_| ())
}
