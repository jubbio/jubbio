use crate::app_api::react::Target;
use crate::app_api::{ApiError, AppApi};
use crate::rest::{flatten, to_json};
use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct SearchParams {
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub content: Option<String>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub author_id: Option<String>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub channel_id: Option<String>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub mentions: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub has: Option<SearchParamsHas>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_bool"
    )]
    pub pinned: Option<bool>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_bool"
    )]
    pub from_bot: Option<bool>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub before: Option<String>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub after: Option<String>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_int"
    )]
    pub limit: Option<i64>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_int"
    )]
    pub offset: Option<i64>,
}

/// One of: "file", "image", "video", "embed", "link".
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum SearchParamsHas {
    #[serde(rename = "file")]
    File,
    #[serde(rename = "image")]
    Image,
    #[serde(rename = "video")]
    Video,
    #[serde(rename = "embed")]
    Embed,
    #[serde(rename = "link")]
    Link,
    /// A value this client does not know.
    #[default]
    #[serde(other)]
    Other,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct SearchResponse {
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub total_count: i64,
    #[serde(deserialize_with = "crate::rest::lenient::or_default")]
    pub messages: Vec<SearchResultItem>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct SearchResultItem {
    #[serde(deserialize_with = "crate::rest::lenient::or_default")]
    pub message: SearchMessage,
    #[serde(deserialize_with = "crate::rest::lenient::or_default")]
    pub before: Vec<SearchMessage>,
    #[serde(deserialize_with = "crate::rest::lenient::or_default")]
    pub after: Vec<SearchMessage>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct SearchMessage {
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_int"
    )]
    pub flags: Option<i64>,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub id: String,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub channel_id: String,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub guild_id: String,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub content: String,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub r#type: String,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub created_at: String,
    #[serde(deserialize_with = "crate::rest::lenient::or_default")]
    pub author: SearchMessageAuthor,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub attachments: Option<Vec<crate::rest::message::ApiAttachmentItem>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub embeds: Option<Vec<SearchMessageEmbeds>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mentions: Option<SearchMessageMentions>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_bool"
    )]
    pub is_pinned: Option<bool>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_bool"
    )]
    pub is_edited: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub forwarded_from: Option<SearchMessageForwardedFrom>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct SearchMessageAuthor {
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub id: i64,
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
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_bool"
    )]
    pub is_bot: Option<bool>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct SearchMessageEmbeds {
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub id: Option<String>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub title: Option<String>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub description: Option<String>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub url: Option<String>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_int"
    )]
    pub color: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub image: Option<SearchMessageEmbedsImage>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub thumbnail: Option<SearchMessageEmbedsThumbnail>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub footer: Option<SearchMessageEmbedsFooter>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub author: Option<crate::rest::message::ApiMessageItemEmbedsAuthor>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fields: Option<Vec<crate::rest::message::ApiMessageItemEmbedsFields>>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub timestamp: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct SearchMessageEmbedsImage {
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub url: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct SearchMessageEmbedsThumbnail {
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub url: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct SearchMessageEmbedsFooter {
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub text: String,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub icon_url: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct SearchMessageMentions {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub users: Option<Vec<SearchMessageMentionsUsers>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub roles: Option<Vec<SearchMessageMentionsRoles>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub channels: Option<Vec<SearchMessageMentionsChannels>>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_bool"
    )]
    pub everyone: Option<bool>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_bool"
    )]
    pub mention_here: Option<bool>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_bool"
    )]
    pub mention_everyone: Option<bool>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct SearchMessageMentionsUsers {
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub id: i64,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub username: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct SearchMessageMentionsRoles {
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub id: String,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub name: String,
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub color: i64,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct SearchMessageMentionsChannels {
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub id: String,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub name: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct SearchMessageForwardedFrom {
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub message_id: String,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub channel_id: String,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub guild_id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub author: Option<SearchMessageAuthor>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub content: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub attachments: Option<Vec<crate::rest::message::ApiAttachmentItem>>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub created_at: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct SearchDMMessagesParams {
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub content: Option<String>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub author_id: Option<String>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub mentions: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub has: Option<SearchParamsHas>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_bool"
    )]
    pub pinned: Option<bool>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_bool"
    )]
    pub from_bot: Option<bool>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub before: Option<String>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub after: Option<String>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_int"
    )]
    pub limit: Option<i64>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_int"
    )]
    pub offset: Option<i64>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct GetMemberMessageHistoryResponse {
    #[serde(deserialize_with = "crate::rest::lenient::or_default")]
    pub messages: Vec<SearchResultItem>,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub next_cursor: String,
}

/// `GET /api/v1/guilds/{guildId}/search`
pub fn search_guild_messages(api: &AppApi, guild_id: &str, params: &SearchParams) -> Result<SearchResponse, ApiError> {
    let mut args = serde_json::Map::new();
    args.insert("guildId".into(), to_json(&guild_id));
    args.insert("params".into(), to_json(&params));
    let response = api.execute_args_body(
        "search.searchGuildMessages#1",
        &Value::Object(args),
        Target::Gateway,
        None,
    )?;
    response.json()
}

/// `GET /api/v1/dm/{channelId}/search`
pub fn search_dm_messages(
    api: &AppApi,
    channel_id: &str,
    params: &SearchDMMessagesParams,
) -> Result<SearchResponse, ApiError> {
    let mut args = serde_json::Map::new();
    args.insert("channelId".into(), to_json(&channel_id));
    args.insert("params".into(), to_json(&params));
    let response = api.execute_args_body("search.searchDMMessages#1", &Value::Object(args), Target::Gateway, None)?;
    response.json()
}

/// `GET /api/v1/guilds/{guildId}/search`
pub fn get_member_message_history(
    api: &AppApi,
    guild_id: &str,
    user_id: i64,
    cursor: Option<&str>,
) -> Result<GetMemberMessageHistoryResponse, ApiError> {
    let mut args = serde_json::Map::new();
    args.insert("guildId".into(), to_json(&guild_id));
    args.insert("userId".into(), to_json(&user_id));
    if let Some(value) = cursor {
        args.insert("cursor".into(), to_json(&value));
    }
    let response = api.execute_args_body(
        "search.getMemberMessageHistory#1",
        &Value::Object(args),
        Target::Gateway,
        None,
    )?;
    response.json()
}
