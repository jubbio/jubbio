use crate::app_api::react::Target;
use crate::app_api::{ApiError, AppApi};
use crate::rest::{flatten, to_json};
use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct MediaState {
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_bool"
    )]
    pub video: Option<bool>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_bool"
    )]
    pub screen_share: Option<bool>,
}

/// `POST /api/v1/voice/rooms/{guildId}/{channelId}/media-state`
pub fn notify_media_state(
    api: &AppApi,
    instance_base: Option<&str>,
    state: &MediaState,
    guild_id: &str,
    channel_id: &str,
) -> Result<(), ApiError> {
    let mut args = serde_json::Map::new();
    args.insert("state".into(), to_json(&state));
    args.insert("guildId".into(), to_json(&guild_id));
    args.insert("channelId".into(), to_json(&channel_id));
    let response = api.execute_args_body(
        "src/services/voice/LiveKitClient.ts.LiveKitClient.notifyMediaState#1",
        &Value::Object(args),
        match instance_base {
            Some(base) => Target::Instance(base),
            None => Target::Gateway,
        },
        None,
    )?;
    response.json::<serde_json::Value>().map(|_| ())
}
