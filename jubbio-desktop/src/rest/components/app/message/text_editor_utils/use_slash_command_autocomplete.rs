use crate::app_api::react::Target;
use crate::app_api::{ApiError, AppApi};
use crate::rest::{flatten, to_json};
use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct UseSlashCommandAutocompleteProps {
    #[serde(
        rename = "guildId",
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub guild_id: Option<String>,
    #[serde(
        rename = "channelId",
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub channel_id: Option<String>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_bool"
    )]
    pub enabled: Option<bool>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct CommandAutocompleteResponse {
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub id: String,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub token: String,
}

/// `GET /api/v1/guilds/{guildId}/commands`
pub fn list_commands(
    api: &AppApi,
    args0: &UseSlashCommandAutocompleteProps,
) -> Result<Vec<crate::rest::developer::SlashCommand>, ApiError> {
    if args0.guild_id.as_deref().unwrap_or_default().is_empty() {
        let channel = args0.channel_id.as_deref().unwrap_or_default();
        return api.silent_json(reqwest::Method::GET, &format!("/api/v1/dm/{channel}/commands"), None);
    }
    let mut args = serde_json::Map::new();
    flatten(&mut args, args0);
    let response = api.execute_args_body(
        "src/components/app/message/textEditorUtils/useSlashCommandAutocomplete.ts.useSlashCommandAutocomplete#1",
        &Value::Object(args),
        Target::Gateway,
        None,
    )?;
    response.json()
}

/// `POST /api/v1/interactions`
pub fn run_command(
    api: &AppApi,
    args0: &UseSlashCommandAutocompleteProps,
) -> Result<crate::rest::components::app::message::text_editor_utils::types::SlashCommandInteractionResponse, ApiError>
{
    let mut args = serde_json::Map::new();
    flatten(&mut args, args0);
    let response = api.execute_args_body(
        "src/components/app/message/textEditorUtils/useSlashCommandAutocomplete.ts.useSlashCommandAutocomplete#2",
        &Value::Object(args),
        Target::Gateway,
        None,
    )?;
    response.json()
}

/// `POST /api/v1/interactions/autocomplete`
pub fn autocomplete_command_option(
    api: &AppApi,
    args0: &UseSlashCommandAutocompleteProps,
) -> Result<CommandAutocompleteResponse, ApiError> {
    let mut args = serde_json::Map::new();
    flatten(&mut args, args0);
    let response = api.execute_args_body(
        "src/components/app/message/textEditorUtils/useSlashCommandAutocomplete.ts.useSlashCommandAutocomplete#3",
        &Value::Object(args),
        Target::Gateway,
        None,
    )?;
    response.json()
}
