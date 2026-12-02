use crate::app_api::react::Target;
use crate::app_api::{ApiError, AppApi};
use crate::rest::{flatten, to_json};
use serde::{Deserialize, Serialize};
use serde_json::Value;

/// `GET /api/v1/voice/rooms/{guildId}/{channelId}/stream-preview/{userId}`
/// Ok when the voice service authorised the viewer (see the body for the one 404 that counts).
pub fn check_access(api: &AppApi, guild_id: &str, channel_id: &str, user_id: i64) -> Result<(), ApiError> {
    let mut args = serde_json::Map::new();
    args.insert("guildId".into(), to_json(&guild_id));
    args.insert("channelId".into(), to_json(&channel_id));
    args.insert("userId".into(), to_json(&user_id));
    let response = api.execute_args_body(
        "streamPreview.streamPreviewAPI.checkAccess#1",
        &Value::Object(args),
        Target::Gateway,
        None,
    )?;
    // 200 with the JPEG, or 404 with STREAM_PREVIEW_IMAGE_MISSING (the stream runs but has no thumbnail yet) both
    // prove that the voice service itself let this user watch. A gateway 404 or any other answer must not.
    if response.status.is_success() {
        return Ok(());
    }
    let body: Value = serde_json::from_slice(&response.body).unwrap_or(Value::Null);
    if response.status.as_u16() == 404
        && body.get("code").and_then(Value::as_str) == Some("STREAM_PREVIEW_IMAGE_MISSING")
    {
        return Ok(());
    }
    Err(ApiError::local("Stream preview authorization failed".to_string()))
}

/// `GET /api/v1/voice/rooms/{guildId}/{channelId}/stream-preview/{userId}`
/// Answers the JPEG itself (`image/jpeg`), not JSON.
pub fn get(api: &AppApi, guild_id: &str, channel_id: &str, user_id: i64) -> Result<Vec<u8>, ApiError> {
    let mut args = serde_json::Map::new();
    args.insert("guildId".into(), to_json(&guild_id));
    args.insert("channelId".into(), to_json(&channel_id));
    args.insert("userId".into(), to_json(&user_id));
    let response = api.execute_args_body(
        "streamPreview.streamPreviewAPI.get#1",
        &Value::Object(args),
        Target::Gateway,
        None,
    )?;
    let is_jpeg = response
        .headers
        .get(reqwest::header::CONTENT_TYPE)
        .and_then(|value| value.to_str().ok())
        .is_some_and(|value| value.starts_with("image/jpeg"));
    let bytes = response.bytes()?;
    if !is_jpeg {
        return Err(ApiError::local("Invalid preview image".to_string()));
    }
    Ok(bytes)
}

/// `PUT /api/v1/voice/rooms/{guildId}/{channelId}/stream-preview`
pub fn upload(
    api: &AppApi,
    guild_id: &str,
    channel_id: &str,
    track_sid: &str,
    image: &crate::rest::Upload,
) -> Result<(), ApiError> {
    let mut args = serde_json::Map::new();
    args.insert("guildId".into(), to_json(&guild_id));
    args.insert("channelId".into(), to_json(&channel_id));
    args.insert("trackSid".into(), to_json(&track_sid));
    let response = api.execute_args_body(
        "streamPreview.streamPreviewAPI.upload#1",
        &Value::Object(args),
        Target::Gateway,
        Some(image.body()),
    )?;
    // 204 No Content
    response.json()
}

/// `DELETE /api/v1/voice/rooms/{guildId}/{channelId}/stream-preview`
pub fn remove(api: &AppApi, guild_id: &str, channel_id: &str, track_sid: &str) -> Result<(), ApiError> {
    let mut args = serde_json::Map::new();
    args.insert("guildId".into(), to_json(&guild_id));
    args.insert("channelId".into(), to_json(&channel_id));
    args.insert("trackSid".into(), to_json(&track_sid));
    let response = api.execute_args_body(
        "streamPreview.streamPreviewAPI.remove#1",
        &Value::Object(args),
        Target::Gateway,
        None,
    )?;
    // 204 No Content
    response.json()
}
