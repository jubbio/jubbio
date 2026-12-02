use crate::app_api::react::Target;
use crate::app_api::{ApiError, AppApi};
use crate::rest::{flatten, to_json};
use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct DeleteGuildTemplateResponse {
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub message: String,
}

/// `POST /api/v1/guilds/{guildId}/template`
pub fn create_guild_template(
    api: &AppApi,
    guild_id: &str,
    payload: &crate::rest::types::template::CreateTemplatePayload,
) -> Result<TemplateCreated, ApiError> {
    let mut args = serde_json::Map::new();
    args.insert("guildId".into(), to_json(&guild_id));
    args.insert("payload".into(), to_json(&payload));
    let response = api.execute_args_body(
        "templates.createGuildTemplate#1",
        &Value::Object(args),
        Target::Gateway,
        None,
    )?;
    let raw: Value = response.json()?;
    let value = raw.get("template").filter(|v| v.is_object()).cloned().unwrap_or(raw);
    serde_json::from_value(value).map(|template| TemplateCreated { template }).map_err(|error| ApiError::local(error.to_string()))
}

/// `GET /api/v1/templates/{code}`
pub fn get_template_by_code(
    api: &AppApi,
    code: &str,
) -> Result<crate::rest::types::template::TemplateResponse, ApiError> {
    let mut args = serde_json::Map::new();
    args.insert("code".into(), to_json(&code));
    let response = api.execute_args_body(
        "templates.getTemplateByCode#1",
        &Value::Object(args),
        Target::Gateway,
        None,
    )?;
    let raw: Value = response.json()?;
    let value = raw.get("template").filter(|v| v.is_object()).cloned().unwrap_or(raw);
    serde_json::from_value(value).map_err(|error| ApiError::local(error.to_string()))
}

/// `GET /api/v1/guilds/{guildId}/template`
pub fn get_guild_template(
    api: &AppApi,
    guild_id: &str,
) -> Result<crate::rest::types::template::TemplateResponse, ApiError> {
    let mut args = serde_json::Map::new();
    args.insert("guildId".into(), to_json(&guild_id));
    let response = api.execute_args_body(
        "templates.getGuildTemplate#1",
        &Value::Object(args),
        Target::Gateway,
        None,
    )?;
    let raw: Value = response.json()?;
    let value = raw.get("template").filter(|v| v.is_object()).cloned().unwrap_or(raw);
    serde_json::from_value(value).map_err(|error| ApiError::local(error.to_string()))
}

/// `PUT /api/v1/guilds/{guildId}/template`
pub fn sync_guild_template(
    api: &AppApi,
    guild_id: &str,
    payload: Option<&crate::rest::types::template::UpdateTemplatePayload>,
) -> Result<TemplateCreated, ApiError> {
    let mut args = serde_json::Map::new();
    args.insert("guildId".into(), to_json(&guild_id));
    if let Some(value) = payload {
        args.insert("payload".into(), to_json(&value));
    }
    let response = api.execute_args_body(
        "templates.syncGuildTemplate#1",
        &Value::Object(args),
        Target::Gateway,
        None,
    )?;
    let raw: Value = response.json()?;
    let value = raw.get("template").filter(|v| v.is_object()).cloned().unwrap_or(raw);
    serde_json::from_value(value).map(|template| TemplateCreated { template }).map_err(|error| ApiError::local(error.to_string()))
}

/// `DELETE /api/v1/guilds/{guildId}/template`
pub fn delete_guild_template(api: &AppApi, guild_id: &str) -> Result<DeleteGuildTemplateResponse, ApiError> {
    let mut args = serde_json::Map::new();
    args.insert("guildId".into(), to_json(&guild_id));
    let response = api.execute_args_body(
        "templates.deleteGuildTemplate#1",
        &Value::Object(args),
        Target::Gateway,
        None,
    )?;
    response.json()
}

/// `POST /api/v1/templates/{code}/use`
pub fn use_template(
    api: &AppApi,
    code: &str,
    payload: &crate::rest::types::template::UseTemplatePayload,
) -> Result<TemplateGuildCreated, ApiError> {
    let mut args = serde_json::Map::new();
    args.insert("code".into(), to_json(&code));
    args.insert("payload".into(), to_json(&payload));
    let response = api.execute_args_body("templates.useTemplate#1", &Value::Object(args), Target::Gateway, None)?;
    response.json()
}

/// `GET /api/v1/discord-templates/{code}`
pub fn get_discord_template(api: &AppApi, code: &str) -> Result<DiscordTemplatePreview, ApiError> {
    let mut args = serde_json::Map::new();
    args.insert("code".into(), to_json(&code));
    let response = api.execute_args_body(
        "templates.getDiscordTemplate#1",
        &Value::Object(args),
        Target::Gateway,
        None,
    )?;
    response.json()
}

/// `POST /api/v1/discord-templates/{code}/use`
pub fn import_discord_template(
    api: &AppApi,
    code: &str,
    name: &str,
) -> Result<DiscordTemplateImported, ApiError> {
    let mut args = serde_json::Map::new();
    args.insert("code".into(), to_json(&code));
    args.insert("name".into(), to_json(&name));
    let response = api.execute_args_body(
        "templates.importDiscordTemplate#1",
        &Value::Object(args),
        Target::Gateway,
        None,
    )?;
    response.json()
}

/// `GET /discord-templates/:code` (`PreviewDiscordTemplate`): the Discord template converted to our format.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct DiscordTemplatePreview {
    pub template: DiscordTemplate,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct DiscordTemplate {
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub code: String,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub name: String,
    pub serialized_guild: crate::rest::types::template::SerializedGuildData,
    /// What could not be carried over (unsupported channel types and the like).
    #[serde(deserialize_with = "crate::rest::lenient::or_default")]
    pub warnings: Vec<String>,
}

/// `TemplateHandler.CreateTemplate / SyncTemplate`: `{ template }` (compact form, without the serialized guild).
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct TemplateCreated {
    #[serde(deserialize_with = "crate::rest::lenient::or_default")]
    pub template: crate::rest::types::template::TemplateCompactResponse,
}

/// `TemplateHandler.UseTemplate` (201): the new guild.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct TemplateGuildCreated {
    #[serde(deserialize_with = "crate::rest::lenient::or_default")]
    pub guild: crate::rest::guilds::Guild,
}

/// `TemplateHandler.ImportDiscordTemplate` (201).
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct DiscordTemplateImported {
    #[serde(deserialize_with = "crate::rest::lenient::bool")]
    pub success: bool,
    #[serde(deserialize_with = "crate::rest::lenient::or_default")]
    pub guild: crate::rest::guilds::Guild,
    #[serde(deserialize_with = "crate::rest::lenient::or_default")]
    pub warnings: Vec<String>,
}
