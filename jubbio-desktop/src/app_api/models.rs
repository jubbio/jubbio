//! Request and response types. Field names and JSON keys mirror the web app's `src/api/*.ts` interfaces.
//! Structs use `#[serde(default)]` so missing optional fields decode to their defaults.
//! Ids the web types declare as `string` are `String` (decoded with `de_id`, which also accepts a JSON
//! number). User ids are `i64` because the web types use `number` for them.

use serde::{Deserialize, Deserializer, Serialize};
use serde_json::Value;

fn integer<'de, D: Deserializer<'de>>(d: D) -> Result<i64, D::Error> {
    // Value-based so a FLOAT (`1.0`/`2.0`), int, or numeric string all coerce to i64. The server's
    // READY payload sends some id/count fields as floating-point numbers, which the old
    // `NumberOrText<i64>` untagged enum rejected ("did not match any variant of untagged enum").
    let value = Value::deserialize(d)?;
    match value_to_int_string(&value) {
        Some(text) => text.parse::<i64>().map_err(|_| serde::de::Error::custom("invalid integer")),
        None => Err(serde::de::Error::custom("expected integer, float, or numeric string")),
    }
}

/// Coerce a JSON value to a numeric string the caller can `.parse()` into any integer type.
/// Accepts an int, a FLOAT (the server sends `1.0`/`2.0` for some integer fields — truncated
/// toward zero), or a numeric string. Returns `None` for null/missing/non-numeric.
fn value_to_int_string(v: &Value) -> Option<String> {
    match v {
        Value::Number(n) => {
            if let Some(i) = n.as_i64() {
                Some(i.to_string())
            } else if let Some(u) = n.as_u64() {
                Some(u.to_string())
            } else {
                n.as_f64().map(|f| (f as i64).to_string())
            }
        }
        Value::String(s) => {
            let t = s.trim();
            if t.parse::<i64>().is_ok() || t.parse::<u64>().is_ok() {
                Some(t.to_owned())
            } else {
                t.parse::<f64>().ok().map(|f| (f as i64).to_string())
            }
        }
        _ => None,
    }
}

fn optional_integer<'de, D, T>(d: D) -> Result<Option<T>, D::Error>
where
    D: Deserializer<'de>,
    T: Deserialize<'de> + std::str::FromStr,
{
    let value = Option::<Value>::deserialize(d)?;
    let Some(value) = value else { return Ok(None) };
    if value.is_null() {
        return Ok(None);
    }
    match value_to_int_string(&value) {
        Some(text) => text
            .parse::<T>()
            .map(Some)
            .map_err(|_| serde::de::Error::custom("invalid integer")),
        None => Ok(None),
    }
}

/// `#[serde(default)]` only covers a missing key. This also accepts an explicit `null`.
pub(crate) fn null_default<'de, D, T>(d: D) -> Result<T, D::Error>
where
    D: Deserializer<'de>,
    T: Default + Deserialize<'de>,
{
    Ok(Option::<T>::deserialize(d)?.unwrap_or_default())
}

fn lenient_integer<'de, D: Deserializer<'de>>(d: D) -> Result<i64, D::Error> {
    Ok(optional_integer::<D, i64>(d)?.unwrap_or_default())
}

/// An optional whole number the gateway may send as `533.0` (a float), a string or `null`.
fn optional_whole<'de, D: Deserializer<'de>>(d: D) -> Result<Option<i64>, D::Error> {
    optional_integer::<D, i64>(d)
}



fn value_to_string(v: &Value) -> String {
    match v {
        Value::String(s) => s.clone(),
        Value::Number(n) => n.to_string(),
        Value::Bool(b) => b.to_string(),
        _ => String::new(),
    }
}

/// Accepts a JSON string or number as a `String`. `null` becomes "".
pub fn de_id<'de, D: Deserializer<'de>>(d: D) -> Result<String, D::Error> {
    let v = Value::deserialize(d)?;
    Ok(value_to_string(&v))
}

/// A timestamp as text: the gateway sends RFC 3339 text, or a unix time as a number (`1795693025.0`); null is "".
pub fn de_timestamp<'de, D: Deserializer<'de>>(d: D) -> Result<String, D::Error> {
    let v = Value::deserialize(d)?;
    Ok(timestamp_text(&v).unwrap_or_default())
}

pub fn de_opt_timestamp<'de, D: Deserializer<'de>>(d: D) -> Result<Option<String>, D::Error> {
    let v = Option::<Value>::deserialize(d)?;
    Ok(v.as_ref().and_then(timestamp_text))
}

fn timestamp_text(v: &Value) -> Option<String> {
    match v {
        Value::String(text) if !text.is_empty() => Some(text.clone()),
        Value::Number(n) => {
            let seconds = n.as_f64()?;
            // milliseconds past year 5138 as seconds
            let millis = if seconds > 1.0e11 { seconds } else { seconds * 1000.0 };
            chrono::DateTime::from_timestamp_millis(millis as i64).map(|d| d.to_rfc3339_opts(chrono::SecondsFormat::Millis, true))
        }
        _ => None,
    }
}

/// Vec field that treats JSON `null` as an empty list.
pub fn de_null_vec<'de, D, T>(d: D) -> Result<Vec<T>, D::Error>
where
    D: Deserializer<'de>,
    T: Deserialize<'de>,
{
    Ok(Option::<Vec<T>>::deserialize(d)?.unwrap_or_default())
}

/// Like `de_id`, but `null` becomes `None`.
pub fn de_opt_id<'de, D: Deserializer<'de>>(d: D) -> Result<Option<String>, D::Error> {
    let v = Option::<Value>::deserialize(d)?;
    Ok(match v {
        None | Some(Value::Null) => None,
        Some(other) => Some(value_to_string(&other)),
    })
}

// ---- Query params ----

/// Query for `GET .../messages` (guild channel) and `GET /api/v1/dm/{id}/messages`.
#[derive(Debug, Clone, Default)]
pub struct MessageQuery {
    pub limit: Option<u32>,
    pub before: Option<String>,
    pub after: Option<String>,
    pub around: Option<String>,
}

impl MessageQuery {
    pub fn history_page() -> Self {
        Self { limit: Some(30), ..Self::default() }
    }
}

/// Query for `GET /api/v1/users/@me/mentions`. `limit` defaults to 25 like `inbox.ts`.
#[derive(Debug, Clone, Default)]
pub struct MentionsQuery {
    pub limit: Option<u32>,
    pub before: Option<String>,
    /// "unread" or "all"
    pub filter: Option<String>,
}

// ---- Current user ----

/// `GET /api/v1/auth/me`
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct CurrentUser {
    pub role: Option<String>,
    #[serde(deserialize_with = "integer")]
    pub id: i64,
    pub username: String,
    pub display_name: Option<String>,
    pub email: Option<String>,
    pub avatar_url: Option<String>,
    pub banner_url: Option<String>,
    pub profile_theme: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mini_background: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub avatar_effect: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub profile_effect: Option<String>,
    pub allow_direct_messages: Option<String>,
    pub bio: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pronouns: Option<String>,
    pub settings: Value,
    pub subscription: Option<Value>,
    pub presence_status: Value,
    pub custom_status: Option<Value>,
    /// What the server still lists as being played.
    pub activities: Value,
    /// `email_verified` / `google_linked` / `created_at` of `GET /auth/me` (profile settings).
    pub email_verified: Option<bool>,
    pub google_linked: bool,
    pub apple_linked: bool,
    pub has_password: Option<bool>,
    pub created_at: Option<String>,
}

/// `GET /api/v1/auth/me/pending-count`
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct PendingCount {
    #[serde(deserialize_with = "integer")]
    pub pending_requests_count: i64,
    pub cached: bool,
}

// ---- Guilds ----

/// Item of `GET /api/v1/guilds` and `GET /api/v1/guilds/{id}`.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct GuildSummary {
    #[serde(deserialize_with = "de_id")]
    pub id: String,
    #[serde(deserialize_with = "null_default")]
    pub name: String,
    pub avatar_url: Option<String>,
    pub banner_url: Option<String>,
    #[serde(default, deserialize_with = "optional_integer")]
    pub member_count: Option<i64>,
    #[serde(deserialize_with = "null_default")]
    pub hide_offline: bool,
    /// Web sends a string or a number; kept as the decimal string.
    #[serde(deserialize_with = "de_opt_id")]
    pub permissions: Option<String>,
    pub is_owner: Option<bool>,
    pub is_verified: Option<bool>,
    pub is_creator: Option<bool>,
    #[serde(default, deserialize_with = "optional_integer")]
    pub default_notification_level: Option<i64>,
    pub is_live: Option<bool>,
}

// ---- Channels ----

/// A numeric channel kind can also appear in a cached channel list.
fn de_channel_type<'de, D: Deserializer<'de>>(d: D) -> Result<String, D::Error> {
    let kind = de_id(d)?;
    Ok(match kind.as_str() {
        "5" | "10" => "announcement".to_owned(),
        "13" => "stage".to_owned(),
        "23" => "url".to_owned(),
        _ => kind,
    })
}

/// Channel item inside `ChannelCategory`. JSON key `type` is exposed as `channel_type`.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct Channel {
    #[serde(deserialize_with = "de_id")]
    pub id: String,
    #[serde(deserialize_with = "null_default")]
    pub name: String,
    #[serde(rename = "type", deserialize_with = "de_channel_type")]
    pub channel_type: String,
    #[serde(deserialize_with = "de_opt_id")]
    pub app_installation_id: Option<String>,
    pub app_version: Option<String>,
    #[serde(deserialize_with = "de_id")]
    pub fractional_position: String,
    #[serde(deserialize_with = "null_default")]
    pub is_private: bool,
    #[serde(deserialize_with = "null_default")]
    pub is_nsfw: bool,
    pub topic: Option<String>,
    pub avatar_url: Option<String>,
    #[serde(deserialize_with = "de_opt_id")]
    pub category_id: Option<String>,
    #[serde(deserialize_with = "de_opt_id")]
    pub parent_id: Option<String>,
    #[serde(deserialize_with = "optional_integer")]
    pub slowmode_seconds: Option<i64>,
    #[serde(deserialize_with = "optional_integer")]
    pub user_limit: Option<i64>,
    #[serde(deserialize_with = "de_opt_id")]
    pub last_message_id: Option<String>,
    #[serde(deserialize_with = "optional_integer")]
    pub allow_permissions: Option<u64>,
    #[serde(deserialize_with = "optional_integer")]
    pub deny_permissions: Option<u64>,
    #[serde(deserialize_with = "optional_integer")]
    pub effective_permissions: Option<u64>,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct ScheduledMessage {
    #[serde(deserialize_with = "de_id")]
    pub id: String,
    #[serde(deserialize_with = "de_id")]
    pub channel_id: String,
    pub content: String,
    pub scheduled_at: String,
    pub status: String,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct ScheduledMessages {
    #[serde(deserialize_with = "de_null_vec")]
    pub items: Vec<ScheduledMessage>,
}

/// Item of `GET /api/v1/guilds/{id}/channels`.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct ChannelCategory {
    #[serde(deserialize_with = "de_id")]
    pub category_id: String,
    #[serde(deserialize_with = "null_default")]
    pub category_name: String,
    #[serde(deserialize_with = "lenient_integer")]
    pub category_position: i64,
    pub fractional_position: Option<String>,
    #[serde(deserialize_with = "de_null_vec")]
    pub channels: Vec<Channel>,
}

// ---- Messages (guild channels and DMs share these shapes) ----

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct UserMeta {
    #[serde(default, deserialize_with = "null_default")]
    pub is_bot: bool,
    #[serde(default, deserialize_with = "null_default")]
    pub bot: bool,
    #[serde(deserialize_with = "integer")]
    pub id: i64,
    #[serde(deserialize_with = "null_default")]
    pub username: String,
    pub display_name: Option<String>,
    pub avatar_url: Option<String>,
    #[serde(deserialize_with = "optional_whole")]
    pub color: Option<i64>,
    #[serde(deserialize_with = "de_opt_timestamp")]
    pub created_at: Option<String>,
    /// React `author.is_booster`: the author is boosting this guild (shows the booster badge).
    #[serde(default, deserialize_with = "null_default")]
    pub is_booster: bool,
    /// React `author.boosted_since`: ISO date the author began boosting (booster badge tooltip).
    pub boosted_since: Option<String>,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct Attachment {
    #[serde(alias = "attachment_id", deserialize_with = "de_id")]
    pub id: String,
    #[serde(deserialize_with = "de_id")]
    pub message_id: String,
    #[serde(deserialize_with = "null_default")]
    pub filename: String,
    #[serde(deserialize_with = "null_default")]
    pub content_type: String,
    #[serde(deserialize_with = "lenient_integer")]
    pub size: i64,
    #[serde(deserialize_with = "null_default")]
    pub url: String,
    #[serde(deserialize_with = "de_timestamp")]
    pub created_at: String,
    #[serde(deserialize_with = "optional_whole")]
    pub width: Option<i64>,
    #[serde(deserialize_with = "optional_whole")]
    pub height: Option<i64>,
    pub thumbnail_url: Option<String>,
}

/// Message item from `GET/POST/PATCH .../messages`, `GET /api/v1/dm/{id}/messages`, and the DM send routes.
/// `mentions`, `embeds`, `reply_to` and `forwarded_from` are kept as raw JSON because the web app
/// reads them with several shapes.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct Message {
    #[serde(deserialize_with = "de_null_vec")]
    pub author_role_ids: Vec<String>,
    #[serde(deserialize_with = "de_null_vec")]
    pub sticker_items: Vec<super::stickers::Sticker>,
    #[serde(deserialize_with = "null_default")]
    pub deferred: bool,
    #[serde(deserialize_with = "de_opt_id")]
    pub interaction_id: Option<String>,
    pub interaction_metadata: Option<Value>,
    /// Components v2 text blocks are part of the copyable message text too.
    pub components: Option<Vec<Value>>,
    #[serde(deserialize_with = "null_default")]
    pub ephemeral: bool,
    #[serde(deserialize_with = "de_id")]
    pub id: String,
    #[serde(deserialize_with = "de_id")]
    pub channel_id: String,
    /// Empty for DM messages (web sends `guild_id: null`).
    #[serde(deserialize_with = "de_id")]
    pub guild_id: String,
    #[serde(deserialize_with = "de_id")]
    pub author_id: String,
    pub author: Option<UserMeta>,
    #[serde(deserialize_with = "null_default")]
    pub content: String,
    #[serde(deserialize_with = "null_default")]
    pub content_type: String,
    #[serde(deserialize_with = "null_default")]
    pub is_edited: bool,
    #[serde(deserialize_with = "de_opt_timestamp")]
    pub edited_at: Option<String>,
    #[serde(deserialize_with = "null_default")]
    pub is_pinned: bool,
    #[serde(default, deserialize_with = "de_opt_timestamp")]
    pub pin_expires_at: Option<String>,
    #[serde(deserialize_with = "de_opt_timestamp")]
    pub pinned_at: Option<String>,
    #[serde(deserialize_with = "de_opt_id")]
    pub pinned_by: Option<String>,
    pub reply_to: Option<Value>,
    #[serde(deserialize_with = "de_opt_id")]
    pub webhook_id: Option<String>,
    /// React `message.application_id`: a non-zero value marks the sender as a bot/application.
    #[serde(default, deserialize_with = "de_opt_id")]
    pub application_id: Option<String>,
    #[serde(deserialize_with = "lenient_integer")]
    pub flags: i64,
    #[serde(deserialize_with = "null_default")]
    pub view_once_opened: bool,
    /// JSON key `type` ("default", "reply", "system", ...).
    #[serde(rename = "type", deserialize_with = "null_default")]
    pub message_type: String,
    #[serde(deserialize_with = "de_timestamp")]
    pub created_at: String,
    #[serde(deserialize_with = "de_timestamp")]
    pub updated_at: String,
    #[serde(deserialize_with = "de_opt_timestamp")]
    pub deleted_at: Option<String>,
    #[serde(deserialize_with = "de_opt_timestamp")]
    pub expires_at: Option<String>,
    #[serde(deserialize_with = "de_null_vec")]
    pub attachments: Vec<Attachment>,
    /// Older responses use an array of users. Grouped mentions include roles,
    /// channels and the everyone/here flags in a JSON object.
    pub mentions: Value,
    pub embeds: Value,
    /// Poll payload (web `Message.poll`). Kept as raw JSON like `embeds`; decoded in the renderer.
    pub poll: Option<Value>,
    pub forwarded_from: Option<Value>,
    #[serde(deserialize_with = "null_default")]
    pub reactions: Vec<Reaction>,
}

/// One emoji reaction of a message: who reacted is not listed, only how many and whether it was us.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct Reaction {
    #[serde(deserialize_with = "null_default")]
    pub emoji: String,
    #[serde(deserialize_with = "lenient_integer")]
    pub count: i64,
    pub me: bool,
}

/// `page_info` in message and DM list responses.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct PageInfo {
    pub has_next: bool,
    pub has_prev: bool,
    pub limit: i64,
    pub next_cursor: String,
    pub prev_cursor: String,
}

/// `GET /api/v1/guilds/{g}/channels/{c}/messages` and `GET /api/v1/dm/{c}/messages`.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct MessagesPage {
    #[serde(deserialize_with = "de_null_vec")]
    pub messages: Vec<Message>,
    pub page_info: PageInfo,
}

#[cfg(test)]
mod message_tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn channel_list_survives_null_fields() {
        let list: Vec<ChannelCategory> = serde_json::from_value(json!([{
            "category_id": 0, "category_name": null, "category_position": null,
            "channels": [{"id": 1, "name": "genel", "type": "text", "fractional_position": null,
                          "is_private": null, "is_nsfw": null, "topic": null}]
        }, {"category_id": "9", "category_name": "Boş", "category_position": 2, "channels": null}]))
        .unwrap();
        assert_eq!(list[0].channels[0].name, "genel");
        assert!(list[1].channels.is_empty());
    }

    #[test]
    fn message_history_accepts_legacy_and_grouped_mentions() {
        let grouped = json!({
            "users": [{"id": "770", "username": "peer"}],
            "roles": [{"id": "42", "name": "moderator"}],
            "channels": [{"id": "43", "name": "general"}],
            "mention_everyone": true,
        });
        let legacy = json!([{"id": 771, "username": "other"}]);
        let page: MessagesPage = serde_json::from_value(json!({
            "messages": [
                {"id":"101", "content":"grouped", "mentions":grouped},
                {"id":"102", "content":"legacy", "mentions":legacy},
                {"id":"103", "content":"no mentions", "mentions":null}
            ],
            "page_info": {}
        }))
        .unwrap();
        assert_eq!(page.messages[0].mentions, grouped);
        assert_eq!(page.messages[1].mentions, legacy);
        assert!(page.messages[2].mentions.is_null());
    }
}

/// Body for `POST .../messages` (guild channel) and `POST /api/v1/messages/dm/{c}`.
/// Attachments (multipart / direct upload) are not ported; this is the JSON-only path.
#[derive(Debug, Clone, Default, Serialize)]
pub struct SendMessageBody {
    /// Caller must convert unicode emoji to shortcodes first (web: `unicodeToShortcode`).
    pub content: String,
    pub reply_to_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub expires_in_seconds: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub expires_at: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub nonce: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mentions: Option<Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub command: Option<Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub gif: Option<Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub poll: Option<Value>,
}

/// Body for `PATCH .../messages/{m}` and `PATCH /api/v1/dm/{c}/messages/{m}`.
#[derive(Debug, Clone, Default, Serialize)]
pub struct EditMessageBody {
    pub content: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mentions: Option<Value>,
}

/// Body for `POST /api/v1/messages/dm`.
#[derive(Debug, Clone, Default, Serialize)]
pub struct SendDmBody {
    pub recipient_user_id: String,
    pub content: String,
}

// ---- DM channels ----

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Presence {
    #[serde(deserialize_with = "null_default")]
    pub status: String,
    #[serde(deserialize_with = "null_default")]
    pub updated_at: String,
    #[serde(deserialize_with = "lenient_integer")]
    pub epoch: i64,
    pub mobile_online: Option<bool>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct DMParticipant {
    pub staff_badge: Option<Value>,
    pub is_bot: Option<bool>,
    #[serde(deserialize_with = "de_opt_id")]
    pub application_id: Option<String>,
    #[serde(deserialize_with = "integer")]
    pub user_id: i64,
    #[serde(deserialize_with = "null_default")]
    pub username: String,
    #[serde(deserialize_with = "null_default")]
    pub display_name: String,
    pub avatar_url: Option<String>,
    pub banner_url: Option<String>,
    pub profile_theme: Option<String>,
    pub bio: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pronouns: Option<String>,
    pub muted_until: Option<String>,
    #[serde(deserialize_with = "de_opt_id")]
    pub last_read_message_id: Option<String>,
    pub allow_direct_messages: Option<String>,
    pub is_blocked: Option<bool>,
    pub is_blocked_by: Option<bool>,
    pub is_blocked_by_me: Option<bool>,
    pub is_blocking_me: Option<bool>,
    pub presence: Option<Presence>,
    pub custom_status: Option<Value>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct DMLastMessage {
    #[serde(deserialize_with = "de_id")]
    pub id: String,
    #[serde(deserialize_with = "null_default")]
    pub content: String,
    #[serde(rename = "type", deserialize_with = "null_default")]
    pub message_type: String,
    /// Web types this as number or string.
    pub created_at: Value,
    pub has_attachments: Option<bool>,
    pub author: Option<UserMeta>,
    /// READY sends `[{id, username}]`, live events `{users: [...]}`.
    pub mentions: Value,
}

/// Item of `GET /api/v1/users/@me/channels`. `GET /api/v1/users/{id}/dm` returns a subset of these fields.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct DMChannel {
    pub notification_settings: Option<crate::rest::services::dm::notifications::DMNotificationSettings>,
    #[serde(deserialize_with = "de_id")]
    pub id: String,
    #[serde(deserialize_with = "de_id")]
    pub channel_id: String,
    #[serde(deserialize_with = "null_default")]
    pub is_group: bool,
    pub name: Option<String>,
    pub icon: Option<String>,
    #[serde(deserialize_with = "optional_integer")]
    pub owner_id: Option<i64>,
    #[serde(deserialize_with = "de_opt_id")]
    pub last_message_at: Option<String>,
    #[serde(deserialize_with = "de_opt_id")]
    pub last_read_message_id: Option<String>,
    #[serde(deserialize_with = "null_default")]
    pub created_at: String,
    pub pinned_at: Option<String>,
    pub pin_updated_at: Option<String>,
    pub participant: Option<DMParticipant>,
    #[serde(deserialize_with = "de_null_vec")]
    pub participants: Vec<DMParticipant>,
    pub active_call: Option<Value>,
    pub last_message: Option<DMLastMessage>,
}

impl DMChannel {
    /// REST gives us a peer, while gateway events may carry both members.
    /// Only groups can be opened without another recipient.
    pub(crate) fn resolve_peer(&mut self, me: i64) -> bool {
        if self.is_group {
            return true;
        }
        let other = |p: &DMParticipant| p.user_id > 0 && p.user_id != me;
        if !self.participant.as_ref().is_some_and(other) {
            self.participant = self.participants.iter().find(|p| other(p)).cloned();
        }
        self.participant.is_some()
    }
}

// ---- Friends ----

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct FriendMetadata {
    #[serde(deserialize_with = "integer")]
    pub id: i64,
    #[serde(deserialize_with = "null_default")]
    pub username: String,
    #[serde(deserialize_with = "null_default")]
    pub display_name: String,
    pub avatar_url: Option<String>,
    pub banner_url: Option<String>,
    pub profile_theme: Option<String>,
    pub bio: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pronouns: Option<String>,
    pub allow_direct_messages: Option<String>,
}

/// Item of `GET /api/v1/friends` and `GET /api/v1/friends/search`.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Friend {
    #[serde(deserialize_with = "integer")]
    pub friend_id: i64,
    #[serde(deserialize_with = "null_default")]
    pub is_favorite: bool,
    #[serde(deserialize_with = "null_default")]
    pub is_blocked: bool,
    #[serde(deserialize_with = "null_default")]
    pub is_blocked_by: bool,
    pub note: Option<String>,
    #[serde(deserialize_with = "null_default")]
    pub created_at: String,
    #[serde(deserialize_with = "null_default")]
    pub friend_metadata: FriendMetadata,
    pub presence: Option<Presence>,
    pub custom_status: Option<Value>,
}

/// Item of `GET /api/v1/friends/requests` (with metadata) and `GET /api/v1/friends/requests/sent`.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct FriendRequest {
    #[serde(deserialize_with = "de_id")]
    pub id: String,
    pub from_user_id: i64,
    pub to_user_id: i64,
    /// "pending", "accepted" or "rejected"
    pub status: String,
    pub message: Option<String>,
    pub created_at: String,
    pub from_user_metadata: Option<FriendMetadata>,
    pub to_user_metadata: Option<FriendMetadata>,
}

/// Paged list wrapper used by `/api/v1/friends` (`data` + paging fields).
#[derive(Debug, Clone, Deserialize)]
#[serde(default)]
pub struct Paged<T: serde::de::DeserializeOwned> {
    #[serde(deserialize_with = "de_null_vec")]
    pub data: Vec<T>,
    #[serde(deserialize_with = "integer")]
    pub page: i64,
    #[serde(deserialize_with = "integer")]
    pub per_page: i64,
    #[serde(deserialize_with = "integer")]
    pub total: i64,
    #[serde(deserialize_with = "integer")]
    pub total_pages: i64,
    pub has_next: bool,
    pub has_prev: bool,
}

// Manual impl: a derived one would require `T: Default`.
impl<T: serde::de::DeserializeOwned> Default for Paged<T> {
    fn default() -> Self {
        Self {
            data: Vec::new(),
            page: 0,
            per_page: 0,
            total: 0,
            total_pages: 0,
            has_next: false,
            has_prev: false,
        }
    }
}

/// Response of `POST /api/v1/friends/requests`, `PUT .../requests/{id}`, `DELETE .../requests/{id}`.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct FriendRequestResponse {
    pub message: String,
    pub request: Option<FriendRequest>,
    #[serde(deserialize_with = "de_opt_id")]
    pub request_id: Option<String>,
    pub status: Option<String>,
}

/// Response of `DELETE /api/v1/friends/{id}`.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct RemoveFriendResponse {
    pub friend_id: i64,
    pub message: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct FriendSuggestion {
    #[serde(deserialize_with = "integer")]
    pub user_id: i64,
    pub mutual_count: i64,
    pub user_metadata: FriendMetadata,
}

/// Response of `GET /api/v1/friends/suggestions`.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct FriendSuggestions {
    pub count: i64,
    pub limit: i64,
    #[serde(deserialize_with = "de_null_vec")]
    pub suggestions: Vec<FriendSuggestion>,
}

/// Body for `POST /api/v1/friends/requests`.
#[derive(Debug, Clone, Default, Serialize)]
pub struct FriendRequestBody {
    pub username: String,
}

/// Body for `PUT /api/v1/friends/requests/{id}`.
#[derive(Debug, Clone, Default, Serialize)]
pub struct RespondFriendRequestBody {
    /// "accepted" or "rejected"
    pub status: String,
}

// ---- Inbox: mentions and unreads (the web app has no separate notifications module) ----

/// Item of `GET /api/v1/users/@me/mentions`.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct InboxMention {
    #[serde(deserialize_with = "de_id")]
    pub id: String,
    #[serde(deserialize_with = "de_id")]
    pub message_id: String,
    #[serde(deserialize_with = "de_id")]
    pub channel_id: String,
    #[serde(deserialize_with = "de_opt_id")]
    pub guild_id: Option<String>,
    pub author_id: i64,
    pub author: Option<UserMeta>,
    pub content: String,
    /// 0 = direct, 1 = role, 2 = everyone
    pub mention_type: i64,
    /// Unix timestamp.
    pub created_at: i64,
    pub read: bool,
    pub has_attachments: Option<bool>,
    #[serde(deserialize_with = "de_opt_id")]
    pub application_id: Option<String>,
    pub guild_name: Option<String>,
    pub channel_name: Option<String>,
}

/// Response of `GET /api/v1/users/@me/mentions`.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct MentionsResponse {
    #[serde(deserialize_with = "de_null_vec")]
    pub mentions: Vec<InboxMention>,
    pub next_cursor: Option<String>,
}

/// Response of `GET /api/v1/users/@me/mentions/count`.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct MentionCount {
    pub count: i64,
}

/// Body for `POST /api/v1/users/@me/mentions/read`.
#[derive(Debug, Clone, Default, Serialize)]
pub struct MarkMentionsBody {
    pub mention_ids: Vec<String>,
}

/// Item of `GET /api/v1/users/@me/unreads`.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct UnreadMessage {
    #[serde(deserialize_with = "de_id")]
    pub channel_id: String,
    #[serde(deserialize_with = "de_id")]
    pub message_id: String,
    pub content: String,
    #[serde(rename = "type")]
    pub message_type: String,
    /// Unix ms.
    pub created_at: i64,
    pub has_attachments: bool,
    pub author: Option<UserMeta>,
    pub unread_count: Option<i64>,
    pub mention_count: Option<i64>,
    #[serde(deserialize_with = "de_opt_id")]
    pub guild_id: Option<String>,
    pub guild_name: Option<String>,
    pub channel_name: Option<String>,
    #[serde(deserialize_with = "de_opt_id")]
    pub application_id: Option<String>,
}

/// Response of `GET /api/v1/users/@me/unreads`.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct UnreadsResponse {
    #[serde(deserialize_with = "de_null_vec")]
    pub unreads: Vec<UnreadMessage>,
}

#[cfg(test)]
mod channel_tests {
    use super::*;

    #[test]
    fn channel_categories_accept_numeric_strings_from_the_api() {
        let categories: Vec<ChannelCategory> = serde_json::from_value(serde_json::json!([{
            "category_id": "862023025395264",
            "category_name": "Sohbet",
            "category_position": "862023025395264",
            "channels": [{
                "id": "862023025395265",
                "name": "genel",
                "type": "text",
                "allow_permissions": "862023025395264",
                "effective_permissions": "18446744073709551615",
                "deny_permissions": 0,
                "slowmode_seconds": "5",
                "user_limit": null
            }]
        }]))
        .unwrap();
        let category = &categories[0];
        assert_eq!(category.category_position, 862_023_025_395_264);
        assert_eq!(category.channels[0].id, "862023025395265");
        assert_eq!(category.channels[0].allow_permissions, Some(862_023_025_395_264));
        assert_eq!(category.channels[0].effective_permissions, Some(u64::MAX));
        assert_eq!(category.channels[0].deny_permissions, Some(0));
        assert_eq!(category.channels[0].slowmode_seconds, Some(5));
        assert_eq!(category.channels[0].user_limit, None);
    }
}

/// `{ data: T }` responses (the apps service).
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct Envelope<T> {
    pub data: T,
}

/// `AppInstallation` of `src/api/apps.ts`.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct AppInstallation {
    #[serde(deserialize_with = "de_id")]
    pub id: String,
    #[serde(deserialize_with = "de_id")]
    pub application_id: String,
    pub version: String,
    pub provider: Option<String>,
    pub builtin_slug: Option<String>,
    pub application_name: Option<String>,
}

/// Body of `POST /api/v1/guilds/{id}/channels` (`CreateChannelPayload` plus the voice `user_limit`).
#[derive(Debug, Clone, Default, serde::Serialize)]
pub struct CreateChannelBody {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub url: Option<String>,
    pub name: String,
    #[serde(rename = "type")]
    pub channel_type: String,
    pub is_private: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub category_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub app_installation_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub app_version: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub user_limit: Option<i64>,
}

/// `GuildNotificationSettings` of `src/types/unread.ts`.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct GuildNotificationSettings {
    pub notification_level: i64,
    pub suppress_everyone: bool,
    pub suppress_roles: bool,
    pub muted: bool,
    pub mute_until: Option<String>,
    pub mobile_push: bool,
}

#[cfg(test)]
mod null_tolerance_tests {
    use super::*;
    use serde_json::json;

    /// REST pages and gateway events carry explicit `null`s; none of them may fail the value they sit in.
    #[test]
    fn a_message_with_null_flags_text_and_reactions_reads() {
        let raw = json!({
            "id": "1", "channel_id": "2", "content": null, "content_type": null, "type": null, "deferred": null, "ephemeral": null,
            "is_edited": null, "is_pinned": null, "reactions": null,
            "author": {"id": 5, "username": null, "is_booster": null, "color": 3.0}
        });
        let message: Message = serde_json::from_value(raw).expect("the message reads");
        assert_eq!((message.content.as_str(), message.message_type.as_str()), ("", ""));
        assert!(!message.is_pinned && !message.is_edited && !message.deferred && !message.ephemeral);
        assert!(message.reactions.is_empty());
        let author = message.author.unwrap();
        assert!(!author.is_booster);
        assert_eq!(author.color, Some(3));
    }

    #[test]
    fn a_dm_with_null_text_flags_and_presence_reads() {
        let raw = json!({
            "id": "20", "channel_id": "20", "is_group": null, "created_at": null,
            "participants": [{"user_id": 2, "username": null, "display_name": null, "presence": {"status": null, "updated_at": null, "epoch": null}}],
            "last_message": {"id": "30", "content": null, "type": null}
        });
        let dm: DMChannel = serde_json::from_value(raw).expect("the DM reads");
        assert!(!dm.is_group);
        assert_eq!(dm.created_at, "");
        let person = &dm.participants[0];
        assert_eq!((person.username.as_str(), person.display_name.as_str()), ("", ""));
        assert_eq!(person.presence.as_ref().unwrap().epoch, 0);
        assert_eq!(dm.last_message.unwrap().content, "");
    }

    #[test]
    fn servers_and_friends_with_nulls_read() {
        let guild: GuildSummary = serde_json::from_value(json!({"id": "1", "name": null, "hide_offline": null})).expect("the server reads");
        assert!(guild.name.is_empty() && !guild.hide_offline);
        let friend: Friend = serde_json::from_value(json!({
            "friend_id": 2, "is_favorite": null, "is_blocked": null, "is_blocked_by": null, "created_at": null,
            "friend_metadata": null, "presence": {"status": null}
        }))
        .expect("the friend reads");
        assert!(!friend.is_favorite && friend.created_at.is_empty());
        let named: Friend = serde_json::from_value(json!({"friend_id": 2, "friend_metadata": {"id": 2, "username": null, "display_name": null}})).expect("the metadata reads");
        assert!(named.friend_metadata.username.is_empty());
    }

    /// The event types of `rest`: a pin or a moderation status with a `null` is read (a pin without an id is refused by `valid()`).
    #[test]
    fn pin_and_moderation_events_with_nulls_read() {
        use crate::rest::moderation::ModerationStatus;
        use crate::rest::services::dm::pins::DMPinState;
        let pin: DMPinState = serde_json::from_value(json!({"channel_id": null, "pinned_at": null, "pin_updated_at": null})).expect("the pin reads");
        assert!(!pin.valid());
        let status: ModerationStatus = serde_json::from_value(json!({"is_bot": null, "owned_bot_user_ids": null})).expect("the status reads");
        assert!(!status.is_bot && status.owned_bot_user_ids.is_empty());
    }
}
