use crate::app_api::react::Target;
use crate::app_api::{ApiError, AppApi};
use crate::rest::{flatten, to_json};
use serde::{Deserialize, Serialize};
use serde_json::Value;

/// `POST /api/v1/voice/rooms/{guildId}/{channelId}/cinema-lights`
pub fn set_cinema_lights(
    api: &AppApi,
    guild_id: &str,
    channel_id: &str,
    value_local: Option<&serde_json::Value>,
) -> Result<CinemaLightsResponse, ApiError> {
    let mut args = serde_json::Map::new();
    args.insert("guildId".into(), to_json(&guild_id));
    args.insert("channelId".into(), to_json(&channel_id));
    if let Some(value) = value_local {
        args.insert("value".into(), value.clone());
    }
    let response = api.execute_args_body(
        "src/components/app/server/social/useCinemaLighting.ts.useCinemaLighting#1",
        &Value::Object(args),
        Target::Gateway,
        None,
    )?;
    response.json()
}

/// `POST /voice/rooms/:guildId/:channelId/cinema-lights` (`PostCinemaLights`).
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct CinemaLightsResponse {
    #[serde(deserialize_with = "crate::rest::lenient::bool")]
    pub success: bool,
    #[serde(deserialize_with = "crate::rest::lenient::bool")]
    pub lights_off: bool,
}
