use crate::app_api::react::Target;
use crate::app_api::{ApiError, AppApi};
use crate::rest::{flatten, to_json};
use serde::{Deserialize, Serialize};
use serde_json::Value;

/// `GET /api/v1/guilds/{guildId}/emojis`
pub fn list_guild_emojis(api: &AppApi, guild_id: &str) -> Result<Vec<crate::rest::types::emoji::GuildEmoji>, ApiError> {
    let mut args = serde_json::Map::new();
    args.insert("guildId".into(), to_json(&guild_id));
    let response = api.execute_args_body("emojis.listGuildEmojis#1", &Value::Object(args), Target::Gateway, None)?;
    response.json()
}

/// `GET /api/v1/emojis/{emojiId}`
pub fn get_guild_emoji(api: &AppApi, emoji_id: &str) -> Result<crate::rest::types::emoji::GuildEmoji, ApiError> {
    let mut args = serde_json::Map::new();
    args.insert("emojiId".into(), to_json(&emoji_id));
    let response = api.execute_args_body("emojis.getGuildEmoji#1", &Value::Object(args), Target::Gateway, None)?;
    response.json()
}

/// `POST /api/v1/guilds/{guildId}/emojis`
pub fn create_guild_emoji(
    api: &AppApi,
    guild_id: &str,
    name: &str,
    image: &crate::rest::Upload,
) -> Result<crate::rest::types::emoji::GuildEmoji, ApiError> {
    let form = crate::rest::Multipart::new()
        .text("name", name)
        .file("image", image.clone());
    let mut args = serde_json::Map::new();
    args.insert("guildId".into(), to_json(&guild_id));
    args.insert("name".into(), to_json(&name));
    let response = api.execute_args_body(
        "emojis.createGuildEmoji#1",
        &Value::Object(args),
        Target::Gateway,
        Some(form.body()),
    )?;
    response.json()
}

/// `PATCH /api/v1/guilds/{guildId}/emojis/{emojiId}`
pub fn update_guild_emoji(
    api: &AppApi,
    guild_id: &str,
    emoji_id: &str,
    payload: &crate::rest::types::emoji::GuildEmojiUpdatePayload,
) -> Result<crate::rest::types::emoji::GuildEmoji, ApiError> {
    let mut args = serde_json::Map::new();
    args.insert("guildId".into(), to_json(&guild_id));
    args.insert("emojiId".into(), to_json(&emoji_id));
    args.insert("payload".into(), to_json(&payload));
    let response = api.execute_args_body("emojis.updateGuildEmoji#1", &Value::Object(args), Target::Gateway, None)?;
    response.json()
}

/// `DELETE /api/v1/guilds/{guildId}/emojis/{emojiId}`
pub fn delete_guild_emoji(api: &AppApi, guild_id: &str, emoji_id: &str) -> Result<(), ApiError> {
    let mut args = serde_json::Map::new();
    args.insert("guildId".into(), to_json(&guild_id));
    args.insert("emojiId".into(), to_json(&emoji_id));
    let response = api.execute_args_body("emojis.deleteGuildEmoji#1", &Value::Object(args), Target::Gateway, None)?;
    response.json::<serde_json::Value>().map(|_| ())
}
