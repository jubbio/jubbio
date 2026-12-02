use crate::app_api::react::Target;
use crate::app_api::{ApiError, AppApi};
use crate::rest::{flatten, to_json};
use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct GetUnreadMessagesOptions {}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct GetUnreadsResponse {
    #[serde(deserialize_with = "crate::rest::lenient::or_default")]
    pub unreads: Vec<UnreadMessage>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct UnreadMessage {
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub channel_id: String,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub message_id: String,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub content: String,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub r#type: String,
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub created_at: i64,
    #[serde(deserialize_with = "crate::rest::lenient::bool")]
    pub has_attachments: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub author: Option<UnreadMessageAuthor>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_int"
    )]
    pub unread_count: Option<i64>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_int"
    )]
    pub mention_count: Option<i64>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub guild_id: Option<String>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub guild_name: Option<String>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub channel_name: Option<String>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub application_id: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct UnreadMessageAuthor {
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub id: i64,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub username: String,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub display_name: String,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub avatar_url: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct GetRecentMentionsParams {
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_int"
    )]
    pub limit: Option<i64>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub before: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub filter: Option<GetRecentMentionsParamsFilter>,
}

/// One of: "unread", "all".
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum GetRecentMentionsParamsFilter {
    #[serde(rename = "unread")]
    Unread,
    #[serde(rename = "all")]
    All,
    /// A value this client does not know.
    #[default]
    #[serde(other)]
    Other,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct GetMentionsResponse {
    #[serde(deserialize_with = "crate::rest::lenient::or_default")]
    pub mentions: Vec<InboxMention>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub next_cursor: Option<String>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_int"
    )]
    pub total_count: Option<i64>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct InboxMention {
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub id: String,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub message_id: String,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub channel_id: String,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub guild_id: Option<String>,
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub author_id: i64,
    #[serde(deserialize_with = "crate::rest::lenient::or_default")]
    pub author: InboxMentionAuthor,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub content: String,
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub mention_type: i64,
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub created_at: i64,
    #[serde(deserialize_with = "crate::rest::lenient::bool")]
    pub read: bool,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_bool"
    )]
    pub has_attachments: Option<bool>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub application_id: Option<String>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub guild_name: Option<String>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub channel_name: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct InboxMentionAuthor {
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
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub avatar_url: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct UnreadMentionCountResponse {
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub count: i64,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct InboxReadAllResult {
    #[serde(deserialize_with = "crate::rest::lenient::bool")]
    pub success: bool,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub before: String,
    #[serde(deserialize_with = "crate::rest::lenient::or_default")]
    pub markers: crate::rest::services::inbox::model::InboxMarkers,
    #[serde(deserialize_with = "crate::rest::lenient::or_default")]
    pub read_states: Vec<crate::rest::types::unread::ReadStateEntry>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct GetBookmarksParams {
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_int"
    )]
    pub limit: Option<i64>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub before: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct GetBookmarksResponse {
    #[serde(deserialize_with = "crate::rest::lenient::or_default")]
    pub bookmarks: Vec<Bookmark>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub next_cursor: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Bookmark {
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub id: String,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub message_id: String,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub channel_id: String,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub guild_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub author: Option<BookmarkAuthor>,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub content: String,
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub created_at: i64,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_int"
    )]
    pub message_created_at: Option<i64>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_bool"
    )]
    pub has_attachments: Option<bool>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_bool"
    )]
    pub deleted: Option<bool>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct BookmarkAuthor {
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub id: i64,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub username: String,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub display_name: String,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub avatar_url: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct AddBookmarkData {
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub message_id: String,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub channel_id: String,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub guild_id: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct CheckBookmarkResponse {
    #[serde(deserialize_with = "crate::rest::lenient::bool")]
    pub bookmarked: bool,
}

/// `GET /api/v1/users/@me/unreads`
pub fn get_unread_messages(
    api: &AppApi,
    channel_ids: &[String],
    options: Option<&GetUnreadMessagesOptions>,
) -> Result<GetUnreadsResponse, ApiError> {
    let mut args = serde_json::Map::new();
    args.insert("channelIds".into(), to_json(&channel_ids));
    if let Some(value) = options {
        args.insert("options".into(), to_json(&value));
    }
    let response = api.execute_args_body("inbox.getUnreadMessages#1", &Value::Object(args), Target::Gateway, None)?;
    response.json()
}

/// `GET /api/v1/users/@me/mentions`
pub fn get_recent_mentions(
    api: &AppApi,
    params: Option<&GetRecentMentionsParams>,
) -> Result<GetMentionsResponse, ApiError> {
    let mut args = serde_json::Map::new();
    if let Some(value) = params {
        args.insert("params".into(), to_json(&value));
    }
    let response = api.execute_args_body("inbox.getRecentMentions#1", &Value::Object(args), Target::Gateway, None)?;
    response.json()
}

/// `GET /api/v1/users/@me/mentions/count`
pub fn get_unread_mention_count(api: &AppApi) -> Result<UnreadMentionCountResponse, ApiError> {
    let mut args = serde_json::Map::new();
    let response = api.execute_args_body(
        "inbox.getUnreadMentionCount#1",
        &Value::Object(args),
        Target::Gateway,
        None,
    )?;
    response.json()
}

/// `POST /api/v1/users/@me/mentions/read`
pub fn mark_mentions_as_read(api: &AppApi, mention_ids: &[String]) -> Result<(), ApiError> {
    let mut args = serde_json::Map::new();
    args.insert("mentionIds".into(), to_json(&mention_ids));
    let response = api.execute_args_body(
        "inbox.markMentionsAsRead#1",
        &Value::Object(args),
        Target::Gateway,
        None,
    )?;
    response.json::<serde_json::Value>().map(|_| ())
}

/// `POST /api/v1/users/@me/mentions/read-all`
pub fn mark_all_mentions_as_read(api: &AppApi) -> Result<(), ApiError> {
    let mut args = serde_json::Map::new();
    let response = api.execute_args_body(
        "inbox.markAllMentionsAsRead#1",
        &Value::Object(args),
        Target::Gateway,
        None,
    )?;
    response.json::<serde_json::Value>().map(|_| ())
}

/// `POST /api/v1/users/@me/inbox/read-all`
pub fn mark_inbox_all_as_read(api: &AppApi, include_apps: Option<bool>) -> Result<InboxReadAllResult, ApiError> {
    let mut args = serde_json::Map::new();
    if let Some(value) = include_apps {
        args.insert("includeApps".into(), to_json(&value));
    }
    let response = api.execute_args_body(
        "inbox.markInboxAllAsRead#1",
        &Value::Object(args),
        Target::Gateway,
        None,
    )?;
    response.json()
}

/// `GET /api/v1/users/@me/bookmarks`
pub fn get_bookmarks(api: &AppApi, params: Option<&GetBookmarksParams>) -> Result<GetBookmarksResponse, ApiError> {
    let mut args = serde_json::Map::new();
    if let Some(value) = params {
        args.insert("params".into(), to_json(&value));
    }
    let response = api.execute_args_body("inbox.getBookmarks#1", &Value::Object(args), Target::Gateway, None)?;
    response.json()
}

/// `POST /api/v1/users/@me/bookmarks`
pub fn add_bookmark(api: &AppApi, data: &AddBookmarkData) -> Result<(), ApiError> {
    let mut args = serde_json::Map::new();
    args.insert("data".into(), to_json(&data));
    let response = api.execute_args_body("inbox.addBookmark#1", &Value::Object(args), Target::Gateway, None)?;
    response.json::<serde_json::Value>().map(|_| ())
}

/// `DELETE /api/v1/users/@me/bookmarks/{messageId}`
pub fn remove_bookmark(api: &AppApi, message_id: &str) -> Result<(), ApiError> {
    let mut args = serde_json::Map::new();
    args.insert("messageId".into(), to_json(&message_id));
    let response = api.execute_args_body("inbox.removeBookmark#1", &Value::Object(args), Target::Gateway, None)?;
    response.json::<serde_json::Value>().map(|_| ())
}

/// `GET /api/v1/users/@me/bookmarks/check/{messageId}`
pub fn check_bookmark(api: &AppApi, message_id: &str) -> Result<CheckBookmarkResponse, ApiError> {
    let mut args = serde_json::Map::new();
    args.insert("messageId".into(), to_json(&message_id));
    let response = api.execute_args_body("inbox.checkBookmark#1", &Value::Object(args), Target::Gateway, None)?;
    response.json()
}
