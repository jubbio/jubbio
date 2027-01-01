use crate::app_api::react::Target;
use crate::app_api::{ApiError, AppApi};
use crate::rest::{flatten, to_json};
use serde::{Deserialize, Serialize};
use serde_json::Value;

/// Multipart fields of message.ts/dm.ts, shared without changing their endpoint routing.
pub(crate) fn message_form(
    content: &str,
    reply_to_id: Option<&str>,
    nonce: Option<&str>,
    expires_in_seconds: Option<i64>,
    expires_at: Option<&str>,
    files: &[crate::rest::Upload],
) -> Result<crate::rest::Multipart, ApiError> {
    #[derive(Serialize)]
    struct AttachmentMetadata<'a> {
        filename: &'a str,
        #[serde(skip_serializing_if = "Option::is_none")]
        width: Option<u32>,
        #[serde(skip_serializing_if = "Option::is_none")]
        height: Option<u32>,
    }
    let mut form = crate::rest::Multipart::new()
        .text("content", crate::chat::emoji::to_shortcodes(content))
        .optional_text("reply_to_id", reply_to_id)
        .optional_text("nonce", nonce.filter(|value| !value.is_empty()))
        .optional_text("expires_in_seconds", expires_in_seconds.filter(|value| *value != 0))
        .optional_text("expires_at", expires_at.filter(|value| !value.is_empty()));
    let mut metadata = Vec::with_capacity(files.len());
    for file in files {
        let dimensions = image::ImageReader::new(std::io::Cursor::new(&file.bytes))
            .with_guessed_format()
            .ok()
            .and_then(|reader| reader.into_dimensions().ok());
        metadata.push(AttachmentMetadata {
            filename: &file.file_name,
            width: dimensions.map(|size| size.0),
            height: dimensions.map(|size| size.1),
        });
        form = form.file("files", file.clone());
    }
    form.json("attachments", &metadata)
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct ApiAttachmentItem {
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub id: String,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub message_id: String,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub filename: String,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub content_type: String,
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub size: i64,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub url: String,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub created_at: String,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_int"
    )]
    pub width: Option<i64>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_int"
    )]
    pub height: Option<i64>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub thumbnail_url: Option<String>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub proxy_url: Option<String>,
    #[serde(deserialize_with = "crate::rest::lenient::bool")]
    pub is_spoiler: bool,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct GetMessagesParams {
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
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub after: Option<String>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub around: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct GetChannelMessagesResponse {
    #[serde(deserialize_with = "crate::rest::lenient::or_default")]
    pub messages: Vec<ApiMessageItem>,
    #[serde(deserialize_with = "crate::rest::lenient::or_default")]
    pub page_info: PageInfo,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct ApiMessageItem {
    // Legacy React/gateway field. The current REST MessageResponse identifies
    // the author through `author.id` and does not emit a top-level author_id.
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_int"
    )]
    pub author_id: Option<i64>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub expires_at: Option<String>,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub id: String,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub channel_id: String,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub guild_id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub author: Option<ApiUserMetadata>,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub content: String,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub content_type: String,
    #[serde(deserialize_with = "crate::rest::lenient::bool")]
    pub is_edited: bool,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub edited_at: Option<String>,
    #[serde(deserialize_with = "crate::rest::lenient::bool")]
    pub is_pinned: bool,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub pinned_at: Option<String>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub pinned_by: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reply_to: Option<Box<ApiMessageItem>>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub webhook_id: Option<String>,
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub flags: i64,
    #[serde(default, skip_serializing_if = "Option::is_none", deserialize_with = "crate::rest::lenient::opt_bool")]
    pub view_once_opened: Option<bool>,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub r#type: String,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub created_at: String,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub updated_at: String,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub deleted_at: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub attachments: Option<Vec<ApiAttachmentItem>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mentions: Option<ApiMentions>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub embeds: Option<Vec<ApiMessageItemEmbeds>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub forwarded_from: Option<ApiMessageItemForwardedFrom>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reactions: Option<Vec<ApiMessageItemReactionsItem>>,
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
    pub nonce: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub components: Option<Vec<ApiActionRow>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub poll: Option<crate::rest::polls::Poll>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct ApiUserMetadata {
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
        deserialize_with = "crate::rest::lenient::opt_int"
    )]
    pub color: Option<i64>,
    #[serde(deserialize_with = "crate::rest::lenient::bool")]
    pub is_booster: bool,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub boosted_since: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct ApiMentionItem {
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub id: i64,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub username: String,
}

/// models `MentionsResponse`
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct ApiMentions {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub users: Option<Vec<ApiMentionItem>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub roles: Option<Vec<ApiMentionRole>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub channels: Option<Vec<ApiMentionChannel>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mention_here: Option<bool>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct ApiMentionRole {
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub id: String,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub name: String,
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub color: i64,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct ApiMentionChannel {
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub id: String,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub name: String,
}

/// an action row of buttons / selects (`ActionRowResponse`)
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct ApiActionRow {
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub r#type: i64,
    #[serde(deserialize_with = "crate::rest::lenient::or_default")]
    pub components: Vec<ApiComponent>,
}

/// `ComponentResponse`
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct ApiComponent {
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub r#type: i64,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_int"
    )]
    pub style: Option<i64>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub label: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub emoji: Option<ApiComponentEmoji>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub custom_id: Option<String>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub url: Option<String>,
    #[serde(deserialize_with = "crate::rest::lenient::bool")]
    pub disabled: bool,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub placeholder: Option<String>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_int"
    )]
    pub min_values: Option<i64>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_int"
    )]
    pub max_values: Option<i64>,
    #[serde(deserialize_with = "crate::rest::lenient::or_default")]
    pub options: Vec<ApiComponentOption>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct ApiComponentEmoji {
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
    pub name: Option<String>,
    #[serde(deserialize_with = "crate::rest::lenient::bool")]
    pub animated: bool,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct ApiComponentOption {
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub label: String,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub value: String,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub description: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub emoji: Option<ApiComponentEmoji>,
    #[serde(deserialize_with = "crate::rest::lenient::bool")]
    pub default: bool,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct ApiMessageItemEmbeds {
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
    pub message_id: Option<String>,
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
    pub footer: Option<ApiMessageItemEmbedsFooter>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub image: Option<ApiMessageItemEmbedsImage>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub thumbnail: Option<ApiMessageItemEmbedsThumbnail>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub author: Option<ApiMessageItemEmbedsAuthor>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fields: Option<Vec<ApiMessageItemEmbedsFields>>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub created_at: Option<String>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub timestamp: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct ApiMessageItemEmbedsFooter {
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
pub struct ApiMessageItemEmbedsImage {
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub url: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct ApiMessageItemEmbedsThumbnail {
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub url: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct ApiMessageItemEmbedsAuthor {
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub name: String,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub url: Option<String>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub icon_url: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct ApiMessageItemEmbedsFields {
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub name: String,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub value: String,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_bool"
    )]
    pub inline: Option<bool>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct ApiMessageItemForwardedFrom {
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub message_id: String,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub channel_id: String,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub guild_id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub author: Option<ApiUserMetadata>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub content: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub attachments: Option<Vec<ApiAttachmentItem>>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub created_at: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct PageInfo {
    #[serde(deserialize_with = "crate::rest::lenient::bool")]
    pub has_next: bool,
    #[serde(deserialize_with = "crate::rest::lenient::bool")]
    pub has_prev: bool,
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub limit: i64,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub next_cursor: String,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub prev_cursor: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct SendMessagePayload {
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_int"
    )]
    pub expires_in_seconds: Option<i64>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub expires_at: Option<String>,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub content: String,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub reply_to_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub files: Option<Vec<crate::rest::Upload>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mentions: Option<MentionPayload>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub command: Option<CommandPayload>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub gif: Option<SendMessagePayloadGif>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub poll: Option<PollPayload>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub nonce: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct MentionPayload {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub users: Option<Vec<MentionPayloadUsers>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub roles: Option<Vec<String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub channels: Option<Vec<String>>,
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
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct MentionPayloadUsers {
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub id: i64,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub username: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct CommandPayload {
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub name: String,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub application_id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub options: Option<Vec<CommandPayloadOptions>>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct CommandPayloadOptions {
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub name: String,
    pub value: serde_json::Value,
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub r#type: i64,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct SendMessagePayloadGif {
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub url: String,
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub width: i64,
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub height: i64,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub filename: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct PollPayload {
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub question: String,
    #[serde(deserialize_with = "crate::rest::lenient::or_default")]
    pub answers: Vec<PollPayloadAnswers>,
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub duration_minutes: i64,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_bool"
    )]
    pub allow_multiselect: Option<bool>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_bool"
    )]
    pub is_anonymous: Option<bool>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_bool"
    )]
    pub hide_results_until_vote: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub allowed_role_ids: Option<Vec<String>>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_int"
    )]
    pub min_votes_to_reveal: Option<i64>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct PollPayloadAnswers {
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub text: String,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub emoji_name: Option<String>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub emoji_id: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct EditMessagePayload {
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub content: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mentions: Option<MentionPayload>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct GetChannelMessagesOpts {
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_bool"
    )]
    pub force: Option<bool>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct ApiMessageItemReactionsItem {
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub emoji_id: String,
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub count: i64,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub emoji: String,
    #[serde(deserialize_with = "crate::rest::lenient::bool")]
    pub me: bool,
}

/// `GET /api/v1/guilds/{guildId}/channels/{channelId}/messages`
pub fn get_channel_messages(
    api: &AppApi,
    guild_id: &str,
    channel_id: &str,
    params: Option<&GetMessagesParams>,
    opts: Option<&GetChannelMessagesOpts>,
) -> Result<GetChannelMessagesResponse, ApiError> {
    let mut args = serde_json::Map::new();
    args.insert("guildId".into(), to_json(&guild_id));
    args.insert("channelId".into(), to_json(&channel_id));
    if let Some(value) = params {
        args.insert("params".into(), to_json(&value));
    }
    if let Some(value) = opts {
        args.insert("opts".into(), to_json(&value));
    }
    let response = api.execute_args_body(
        "message.getChannelMessages#1",
        &Value::Object(args),
        Target::Gateway,
        None,
    )?;
    response.json()
}

/// `POST /api/v1/guilds/{guildId}/channels/{channelId}/messages`
pub fn send_channel_message_with_uploads(
    api: &AppApi,
    guild_id: &str,
    channel_id: &str,
    payload: &SendMessagePayload,
    direct: Option<&super::direct_uploads::Batch>,
) -> Result<ApiMessageItem, ApiError> {
    if direct.is_none() {
        return send_channel_message(api, guild_id, channel_id, payload);
    }
    let mut args = serde_json::Map::new();
    args.insert("guildId".into(), to_json(&guild_id));
    args.insert("channelId".into(), to_json(&channel_id));
    args.insert("payload".into(), to_json(&payload));
    if let Some(value) = direct {
        args.insert("direct".into(), to_json(value));
    }
    let response = api.execute_args_body(
        "message.sendChannelMessage#1",
        &Value::Object(args),
        Target::Gateway,
        None,
    )?;
    response.json()
}

/// `POST /api/v1/guilds/{guildId}/channels/{channelId}/messages`
pub fn send_channel_message_multipart(
    api: &AppApi,
    guild_id: &str,
    channel_id: &str,
    payload: &SendMessagePayload,
) -> Result<ApiMessageItem, ApiError> {
    let mut form = message_form(
        &payload.content,
        payload.reply_to_id.as_deref(),
        payload.nonce.as_deref(),
        payload.expires_in_seconds,
        payload.expires_at.as_deref(),
        payload.files.as_deref().unwrap_or_default(),
    )?;
    if let Some(mentions) = &payload.mentions {
        form = form.json("mentions", mentions)?;
    }
    if let Some(command) = &payload.command {
        form = form.json("command", command)?;
    }
    let mut args = serde_json::Map::new();
    args.insert("guildId".into(), to_json(&guild_id));
    args.insert("channelId".into(), to_json(&channel_id));
    args.insert("payload".into(), to_json(&payload));
    let response = api.execute_args_body(
        "message.sendChannelMessage#2",
        &Value::Object(args),
        Target::Gateway,
        Some(form.body()),
    )?;
    response.json()
}

/// `POST /api/v1/guilds/{guildId}/channels/{channelId}/messages`
pub fn send_channel_message(
    api: &AppApi,
    guild_id: &str,
    channel_id: &str,
    payload: &SendMessagePayload,
) -> Result<ApiMessageItem, ApiError> {
    if payload.files.as_ref().is_some_and(|files| !files.is_empty()) {
        return send_channel_message_multipart(api, guild_id, channel_id, payload);
    }
    let mut args = serde_json::Map::new();
    args.insert("guildId".into(), to_json(&guild_id));
    args.insert("channelId".into(), to_json(&channel_id));
    args.insert("payload".into(), to_json(&payload));
    let response = api.execute_args_body(
        "message.sendChannelMessage#3",
        &Value::Object(args),
        Target::Gateway,
        None,
    )?;
    response.json()
}

/// `PATCH /api/v1/guilds/{guildId}/channels/{channelId}/messages/{messageId}`
pub fn edit_channel_message(
    api: &AppApi,
    guild_id: &str,
    channel_id: &str,
    message_id: &str,
    payload: &EditMessagePayload,
) -> Result<ApiMessageItem, ApiError> {
    let mut args = serde_json::Map::new();
    args.insert("guildId".into(), to_json(&guild_id));
    args.insert("channelId".into(), to_json(&channel_id));
    args.insert("messageId".into(), to_json(&message_id));
    args.insert("payload".into(), to_json(&payload));
    let response = api.execute_args_body(
        "message.editChannelMessage#1",
        &Value::Object(args),
        Target::Gateway,
        None,
    )?;
    response.json()
}

/// `DELETE /api/v1/guilds/{guildId}/channels/{channelId}/messages/{messageId}`
pub fn delete_channel_message(
    api: &AppApi,
    guild_id: &str,
    channel_id: &str,
    message_id: &str,
) -> Result<(), ApiError> {
    let mut args = serde_json::Map::new();
    args.insert("guildId".into(), to_json(&guild_id));
    args.insert("channelId".into(), to_json(&channel_id));
    args.insert("messageId".into(), to_json(&message_id));
    let response = api.execute_args_body(
        "message.deleteChannelMessage#1",
        &Value::Object(args),
        Target::Gateway,
        None,
    )?;
    response.json::<serde_json::Value>().map(|_| ())
}

/// `POST /api/v1/guilds/{guildId}/channels/{channelId}/messages/{messageId}/pin`
pub fn pin_channel_message(
    api: &AppApi,
    guild_id: &str,
    channel_id: &str,
    message_id: &str,
) -> Result<ApiMessageItem, ApiError> {
    let mut args = serde_json::Map::new();
    args.insert("guildId".into(), to_json(&guild_id));
    args.insert("channelId".into(), to_json(&channel_id));
    args.insert("messageId".into(), to_json(&message_id));
    let response = api.execute_args_body(
        "message.pinChannelMessage#1",
        &Value::Object(args),
        Target::Gateway,
        None,
    )?;
    response.json()
}

/// `DELETE /api/v1/guilds/{guildId}/channels/{channelId}/messages/{messageId}/pin`
pub fn unpin_channel_message(
    api: &AppApi,
    guild_id: &str,
    channel_id: &str,
    message_id: &str,
) -> Result<ApiMessageItem, ApiError> {
    let mut args = serde_json::Map::new();
    args.insert("guildId".into(), to_json(&guild_id));
    args.insert("channelId".into(), to_json(&channel_id));
    args.insert("messageId".into(), to_json(&message_id));
    let response = api.execute_args_body(
        "message.unpinChannelMessage#1",
        &Value::Object(args),
        Target::Gateway,
        None,
    )?;
    response.json()
}

/// `GET /api/v1/guilds/{guildId}/channels/{channelId}/messages/pinned`
pub fn get_pinned_messages(api: &AppApi, guild_id: &str, channel_id: &str) -> Result<Vec<ApiMessageItem>, ApiError> {
    let mut args = serde_json::Map::new();
    args.insert("guildId".into(), to_json(&guild_id));
    args.insert("channelId".into(), to_json(&channel_id));
    let response = api.execute_args_body(
        "message.getPinnedMessages#1",
        &Value::Object(args),
        Target::Gateway,
        None,
    )?;
    response.json()
}

/// `POST /api/v1/guilds/{guildId}/channels/{channelId}/messages/{messageId}/forward`
pub fn forward_message(
    api: &AppApi,
    guild_id: &str,
    channel_id: &str,
    message_id: &str,
    target_channel_id: &str,
    target_guild_id: Option<&str>,
) -> Result<ApiMessageItem, ApiError> {
    let mut args = serde_json::Map::new();
    args.insert("guildId".into(), to_json(&guild_id));
    args.insert("channelId".into(), to_json(&channel_id));
    args.insert("messageId".into(), to_json(&message_id));
    args.insert("targetChannelId".into(), to_json(&target_channel_id));
    if let Some(value) = target_guild_id {
        args.insert("targetGuildId".into(), to_json(&value));
    }
    let response = api.execute_args_body("message.forwardMessage#1", &Value::Object(args), Target::Gateway, None)?;
    response.json()
}

/// `PATCH /api/v1/guilds/{guildId}/channels/{channelId}/messages/{messageId}/suppress-embeds`
pub fn suppress_message_embeds(
    api: &AppApi,
    guild_id: &str,
    channel_id: &str,
    message_id: &str,
) -> Result<(), ApiError> {
    let mut args = serde_json::Map::new();
    args.insert("guildId".into(), to_json(&guild_id));
    args.insert("channelId".into(), to_json(&channel_id));
    args.insert("messageId".into(), to_json(&message_id));
    let response = api.execute_args_body(
        "message.suppressMessageEmbeds#1",
        &Value::Object(args),
        Target::Gateway,
        None,
    )?;
    response.json::<serde_json::Value>().map(|_| ())
}
