use crate::app_api::react::Target;
use crate::app_api::{ApiError, AppApi};
use crate::rest::{flatten, to_json};
use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct ReactionSummary {
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub emoji: String,
    #[serde(deserialize_with = "crate::rest::lenient::or_default")]
    pub users: Vec<ReactionUser>,
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub total_count: i64,
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub others_count: i64,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct ReactionUser {
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub user_id: i64,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub username: String,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub display_name: Option<String>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub avatar_url: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct ReactionDetailsResponse {
    #[serde(deserialize_with = "crate::rest::lenient::or_default")]
    pub emojis: Vec<ReactionEmoji>,
    #[serde(deserialize_with = "crate::rest::lenient::or_default")]
    pub users: Vec<ReactionUser>,
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub total_count: i64,
    #[serde(deserialize_with = "crate::rest::lenient::or_default")]
    pub page_info: ReactionDetailsResponsePageInfo,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct ReactionEmoji {
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub emoji: String,
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub count: i64,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct ReactionDetailsResponsePageInfo {
    #[serde(deserialize_with = "crate::rest::lenient::bool")]
    pub has_next: bool,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub next_cursor: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct AdminRemoveAllReactionsForEmojiResponse {
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub removed_count: i64,
}

/// `GET /api/v1/messages/{String(messageId).trim()}/reactions/{normalizeReactionEmojiForSend(String(emoji).trim())}/summary`
pub fn get_reaction_summary(api: &AppApi, message_id: &str, emoji: &str) -> Result<ReactionSummary, ApiError> {
    let mut args = serde_json::Map::new();
    args.insert("messageId".into(), to_json(&message_id));
    args.insert("emoji".into(), to_json(&emoji));
    let response = api.execute_args_body(
        "reactions.getReactionSummary#1",
        &Value::Object(args),
        Target::Gateway,
        None,
    )?;
    response.json()
}

/// `GET /api/v1/messages/{messageId}/reactions?{params.toString()}`
pub fn get_reaction_details(
    api: &AppApi,
    message_id: &str,
    emoji: Option<&str>,
    cursor: Option<&str>,
) -> Result<ReactionDetailsResponse, ApiError> {
    let normalized = emoji.map(|value| crate::chat::emoji::reaction_for_send(value.trim()));
    let mut query = Vec::new();
    if let Some(value) = normalized.as_deref().filter(|value| !value.is_empty()) {
        query.push(("emoji", value));
    }
    if let Some(value) = cursor.filter(|value| !value.is_empty()) {
        query.push(("cursor", value));
    }
    let response = api.execute_react(
        "reactions.getReactionDetails#1",
        crate::app_api::react::Request {
            route: 1,
            bindings: &[("messageId", message_id)],
            query: Some(&query),
            ..Default::default()
        },
    )?;
    response.json()
}

/// `DELETE /api/v1/guilds/{guildId}/channels/{channelId}/messages/{messageId}/reactions/{normalizeReactionEmojiForSend(String(emoji).trim())}/{targetUserId}`
pub fn admin_remove_reaction(
    api: &AppApi,
    guild_id: &str,
    channel_id: &str,
    message_id: &str,
    emoji: &str,
    target_user_id: &str,
) -> Result<(), ApiError> {
    let mut args = serde_json::Map::new();
    args.insert("guildId".into(), to_json(&guild_id));
    args.insert("channelId".into(), to_json(&channel_id));
    args.insert("messageId".into(), to_json(&message_id));
    args.insert("emoji".into(), to_json(&emoji));
    args.insert("targetUserId".into(), to_json(&target_user_id));
    let response = api.execute_args_body(
        "reactions.adminRemoveReaction#1",
        &Value::Object(args),
        Target::Gateway,
        None,
    )?;
    response.json::<serde_json::Value>().map(|_| ())
}

/// `DELETE /api/v1/guilds/{guildId}/channels/{channelId}/messages/{messageId}/reactions/{normalizeReactionEmojiForSend(String(emoji).trim())}`
pub fn admin_remove_all_reactions_for_emoji(
    api: &AppApi,
    guild_id: &str,
    channel_id: &str,
    message_id: &str,
    emoji: &str,
) -> Result<AdminRemoveAllReactionsForEmojiResponse, ApiError> {
    let mut args = serde_json::Map::new();
    args.insert("guildId".into(), to_json(&guild_id));
    args.insert("channelId".into(), to_json(&channel_id));
    args.insert("messageId".into(), to_json(&message_id));
    args.insert("emoji".into(), to_json(&emoji));
    let response = api.execute_args_body(
        "reactions.adminRemoveAllReactionsForEmoji#1",
        &Value::Object(args),
        Target::Gateway,
        None,
    )?;
    response.json()
}

/// `ReactionHandler.AdminRemoveAllReactionsForEmoji / AdminRemoveAllReactions`.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct RemovedReactions {
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub removed_count: i64,
}
