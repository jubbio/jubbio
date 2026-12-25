use crate::app_api::react::Target;
use crate::app_api::{ApiError, AppApi};
use crate::rest::{flatten, to_json};
use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Webhook {
    #[serde(default, skip_serializing_if = "Option::is_none", deserialize_with = "crate::rest::lenient::opt_string")]
    pub source_channel_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none", deserialize_with = "crate::rest::lenient::opt_string")]
    pub source_guild_id: Option<String>,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub id: String,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub guild_id: String,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub channel_id: String,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub name: String,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub avatar_url: Option<String>,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub token: String,
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub created_by: i64,
    #[serde(deserialize_with = "crate::rest::lenient::bool")]
    pub is_active: bool,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub last_used_at: Option<String>,
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub rate_limit_remaining: i64,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct UpdateWebhookPayload {
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub avatar: Option<crate::rest::Upload>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub avatar_url: Option<String>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub channel_id: Option<String>,
}

/// `GET /api/v1/guilds/{guildId}/channels/{channelId}/webhooks`
pub fn get_channel_webhooks(api: &AppApi, guild_id: &str, channel_id: &str) -> Result<Vec<Webhook>, ApiError> {
    let mut args = serde_json::Map::new();
    args.insert("guildId".into(), to_json(&guild_id));
    args.insert("channelId".into(), to_json(&channel_id));
    let response = api.execute_args_body(
        "webhooks.getChannelWebhooks#1",
        &Value::Object(args),
        Target::Gateway,
        None,
    )?;
    response.json()
}

/// `POST /api/v1/guilds/{guildId}/channels/{channelId}/webhooks`
pub fn create_webhook(api: &AppApi, guild_id: &str, channel_id: &str) -> Result<Webhook, ApiError> {
    let mut args = serde_json::Map::new();
    args.insert("guildId".into(), to_json(&guild_id));
    args.insert("channelId".into(), to_json(&channel_id));
    let response = api.execute_args_body("webhooks.createWebhook#1", &Value::Object(args), Target::Gateway, None)?;
    response.json()
}

/// `GET /api/v1/guild-webhooks/{webhookId}`
pub fn get_webhook_details(api: &AppApi, webhook_id: &str) -> Result<Webhook, ApiError> {
    let mut args = serde_json::Map::new();
    args.insert("webhookId".into(), to_json(&webhook_id));
    let response = api.execute_args_body(
        "webhooks.getWebhookDetails#1",
        &Value::Object(args),
        Target::Gateway,
        None,
    )?;
    response.json()
}

/// `PATCH /api/v1/guild-webhooks/{webhookId}`
pub fn update_webhook(api: &AppApi, webhook_id: &str, payload: &UpdateWebhookPayload) -> Result<Webhook, ApiError> {
    let form = crate::rest::Multipart::new()
        .optional_text("name", payload.name.as_ref())
        .optional_text("channel_id", payload.channel_id.as_ref())
        .optional_file("avatar", payload.avatar.as_ref())
        .optional_text(
            "avatar_url",
            payload.avatar_url.as_ref().filter(|_| payload.avatar.is_none()),
        );
    let mut args = serde_json::Map::new();
    args.insert("webhookId".into(), to_json(&webhook_id));
    args.insert("payload".into(), to_json(&payload));
    let response = api.execute_args_body(
        "webhooks.updateWebhook#1",
        &Value::Object(args),
        Target::Gateway,
        Some(form.body()),
    )?;
    response.json()
}

/// `DELETE /api/v1/guild-webhooks/{webhookId}`
pub fn delete_webhook(api: &AppApi, webhook_id: &str) -> Result<(), ApiError> {
    let mut args = serde_json::Map::new();
    args.insert("webhookId".into(), to_json(&webhook_id));
    let response = api.execute_args_body("webhooks.deleteWebhook#1", &Value::Object(args), Target::Gateway, None)?;
    response.json::<serde_json::Value>().map(|_| ())
}
