use crate::app_api::react::Target;
use crate::app_api::{ApiError, AppApi};
use crate::rest::{flatten, to_json};
use serde::{Deserialize, Serialize};
use serde_json::Value;

/// `GET /api/v1/guilds/{guildId}/soundboard-sounds`
pub fn list_guild_sounds(
    api: &AppApi,
    guild_id: &str,
) -> Result<Vec<crate::rest::types::soundboard::GuildSound>, ApiError> {
    let mut args = serde_json::Map::new();
    args.insert("guildId".into(), to_json(&guild_id));
    let response = api.execute_args_body(
        "soundboard.listGuildSounds#1",
        &Value::Object(args),
        Target::Gateway,
        None,
    )?;
    response.json()
}

/// `POST /api/v1/guilds/{guildId}/soundboard-sounds`
pub fn create_guild_sound(
    api: &AppApi,
    guild_id: &str,
    p: &crate::rest::types::soundboard::GuildSoundCreatePayload,
) -> Result<crate::rest::types::soundboard::GuildSound, ApiError> {
    let form = crate::rest::Multipart::new()
        .text("name", &p.name)
        .file("sound", p.sound.clone())
        .optional_file("image", p.image.as_ref())
        .optional_text("emoji", p.emoji.as_ref().filter(|emoji| !emoji.is_empty()))
        .text("volume", p.volume.to_string())
        .text("duration_ms", p.duration_ms.to_string());
    let mut args = serde_json::Map::new();
    args.insert("guildId".into(), to_json(&guild_id));
    args.insert("p".into(), to_json(&p));
    let response = api.execute_args_body(
        "soundboard.createGuildSound#1",
        &Value::Object(args),
        Target::Gateway,
        Some(form.body()),
    )?;
    response.json()
}

/// `PATCH /api/v1/guilds/{guildId}/soundboard-sounds/{soundId}`
pub fn update_guild_sound(
    api: &AppApi,
    guild_id: &str,
    sound_id: &str,
    p: &crate::rest::types::soundboard::GuildSoundUpdatePayload,
) -> Result<crate::rest::types::soundboard::GuildSound, ApiError> {
    let mut args = serde_json::Map::new();
    args.insert("guildId".into(), to_json(&guild_id));
    args.insert("soundId".into(), to_json(&sound_id));
    args.insert("p".into(), to_json(&p));
    let response = api.execute_args_body(
        "soundboard.updateGuildSound#1",
        &Value::Object(args),
        Target::Gateway,
        None,
    )?;
    response.json()
}

/// `DELETE /api/v1/guilds/{guildId}/soundboard-sounds/{soundId}`
pub fn delete_guild_sound(api: &AppApi, guild_id: &str, sound_id: &str) -> Result<(), ApiError> {
    let mut args = serde_json::Map::new();
    args.insert("guildId".into(), to_json(&guild_id));
    args.insert("soundId".into(), to_json(&sound_id));
    let response = api.execute_args_body(
        "soundboard.deleteGuildSound#1",
        &Value::Object(args),
        Target::Gateway,
        None,
    )?;
    // React accepts both 204 and JSON acknowledgements for DELETE.
    let _ = response;
    Ok(())
}
