//! The message list shared by server channels and direct messages: avatar, name and time of a group of
//! messages, their text (`text.rs`), replies and attachments.
//!
//! Ported from React Chat.tsx / MessageItemLite.tsx structure with:
//! - Date separators between messages from different days
//! - New message marker/divider
//! - Typing indicators
//! - Hover actions toolbar (reply, edit, delete, more, reactions)
//! - Welcome block for channel/DM start
//! - Skeleton loading state
//! - System message rendering
use crate::app_api::Message;
use super::{composer::PendingMessage, message_policy::message_order_key};
use crate::chat::emoji::{self, Segment};
use crate::chat::text::{self, Mentions};
use crate::home::HomeView;
use crate::theme::{alpha, mix, tw, Theme};
use crate::ui::presence::presence_badge;
use crate::ui::tooltip::{Side, SimpleTooltip};
use crate::ui::icon;
use gpui::{
    div, ease_in_out, img, list, prelude::*, px, Animation, AnimationExt, AnyElement, Context, ElementId, FontWeight,
    ListState, ObjectFit, SharedString, Window,
};
use std::{cell::RefCell, ops::Deref, rc::Rc};

/// The rich DM header model (React `DMHeader` props), built by `HomeView::dm_header_info`. A plain
/// `Default` yields an empty header; `chat_pane` is only handed a populated one for an open DM.
#[derive(Default, Clone)]
pub struct DmHeaderInfo {
    pub title: String,
    /// The other person of a one-to-one conversation (their name style applies to the title).
    pub person_id: Option<i64>,
    pub avatar: Option<String>,
    pub group: bool,
    pub bot: bool,
    pub blocked: bool,
    /// Voice-call button is shown when callable (non-bot, not blocked). Call itself is not wired yet.
    pub can_call: bool,
    /// 1 online, 2 idle, 3 dnd, 0 offline — the presence dot and the status-line wording.
    pub presence: i32,
    /// React only draws the status line when `userStatus != null`; GPUI presence is optional.
    pub has_presence: bool,
    pub mobile_online: bool,
    /// Someone (other than me) is typing in this channel right now.
    pub typing: bool,
    pub typing_count: usize,
    /// First typing user's name (group DM label).
    pub typing_name: String,
    /// A game the 1:1 participant is playing (empty when none); shown instead of the status word.
    pub activity_name: String,
    pub channel_id: String,
    /// Mirror of `HomeView::dm_profile_open` so the users-group toggle shows its active state.
    pub profile_panel_open: bool,
    /// The header of the chat that sits beside a fullscreen call: only the pins and a close key at the far right,
    /// like the voice chat of a server (no call, group edit, profile toggle or search).
    pub compact: bool,
}

/// Format short time for grouped messages (e.g., "14:30")
fn short_time(created_at: &str) -> String {
    chrono::DateTime::parse_from_rfc3339(created_at)
        .map(|time| time.with_timezone(&chrono::Local).format("%H:%M").to_string())
        .unwrap_or_default()
}

/// React author username color (`authorStyle`): the member's role color as `#rrggbb`. `None`
/// (default text color) when the color is absent or zero, matching the web guard `color > 0`.
fn author_color(color: Option<i64>) -> Option<gpui::Rgba> {
    match color {
        Some(c) if c > 0 => Some(gpui::rgb((c as u32) & 0x00ff_ffff)),
        _ => None,
    }
}

/// Attachment and interaction messages can carry the bot flag on the author.
fn is_bot_message(message: &Message) -> bool {
    if message.webhook_id.is_some() || message.message_type == "webhook" {
        return false;
    }
    message.message_type == "bot"
        || message.author.as_ref().is_some_and(|author| author.bot || author.is_bot)
        || message.application_id.as_deref().is_some_and(|id| {
            !id.starts_with('0') && !id.is_empty() && id.bytes().all(|c| c.is_ascii_digit())
        })
}

/// Format date for separators (e.g., "9 Aralık 2024")
fn format_date_separator(created_at: &str) -> String {
    chrono::DateTime::parse_from_rfc3339(created_at)
        .map(|time| date_separator_label(time.with_timezone(&chrono::Local).date_naive(), chrono::Local::now().date_naive()))
        .unwrap_or_default()
}

fn date_separator_label(day: chrono::NaiveDate, today: chrono::NaiveDate) -> String {
    use chrono::Datelike;
    if day == today {
        crate::i18n::tr("chat.today").to_owned()
    } else if Some(day) == today.pred_opt() {
        crate::i18n::tr("chat.yesterday").to_owned()
    } else {
        crate::dates::label(crate::dates::Ymd { y: day.year(), m: day.month(), d: day.day() }, crate::dates::DateStyle::Long)
    }
}


/// Chat row type enum for the unified list
/// One flattened row of the virtual list. Message rows index into the matching history snapshot.
#[derive(Clone)]
enum ChatItem {
    /// Welcome / "beginning of conversation" block at the very top, shown only once the OLDEST
    /// page is loaded (React `WelcomeBlock`, gated by `topWelcome = !loading && !has_next`).
    Welcome,
    /// Date separator between messages from different days
    DateSeparator { date: String },
    NewMessages { date: Option<String> },
    /// A system message (member_join, boost, ...) rendered inline
    System(usize),
    /// A real message. `grouped` collapses the avatar/header for a same-author follow-up.
    Message { index: usize, grouped: bool, group_gap: bool },
    Pending { draft: Rc<PendingMessage>, grouped: bool, group_gap: bool },
}

impl ChatItem {
    fn message_index(&self) -> Option<usize> {
        match self {
            Self::System(index) | Self::Message { index, .. } => Some(*index),
            _ => None,
        }
    }

    fn is_grouped(&self) -> bool {
        matches!(self, Self::Message { grouped: true, .. } | Self::Pending { grouped: true, .. })
    }

    fn is_text_row(&self, messages: &[Message]) -> bool {
        let message = match self {
            Self::Message { index, .. } => &messages[*index],
            Self::Pending { draft, .. } if draft.files.is_empty() => &draft.message,
            _ => return false,
        };
        !message.content.is_empty()
            && !has_message_blocks(message)
            && message.reactions.is_empty()
            && !message.deferred
            && !HomeView::message_ephemeral(message)
            && message.message_type != "invite"
            && !is_tenor_gif_url(&message.content)
    }
}

const MESSAGE_PADDING: f32 = 4.0;
const MESSAGE_LINE_HEIGHT: f32 = 24.0;

enum RowMode {
    Chat,
    Passive,
    Guest { has_attachments: bool },
}

pub(crate) struct GuestRowLayout {
    pub grouped: bool,
    pub joins_next: bool,
    pub show_date: bool,
    pub has_attachments: bool,
}

pub(crate) fn within_message_group(previous: i64, current: i64) -> bool {
    previous > 0 && current >= previous && current - previous <= 10 * 60
}

// Discovery only supplies public text and an attachment indicator. Never run
// the member renderer's invite resolution, link previews or media fetches here.
fn guest_body(message: &Message, has_attachments: bool) -> gpui::Div {
    let style = text::Style::body();
    let mut body = message_body_column(message);
    if !message.content.trim().is_empty() {
        body = body.child(
            div().w_full().text_size(px(style.size)).line_height(px(MESSAGE_LINE_HEIGHT))
                .text_color(style.color).whitespace_normal()
                .child(SharedString::from(emoji::parse_shortcodes(&message.content)))
        );
    } else if !has_attachments {
        body = body.child(div().text_size(px(13.)).text_color(Theme::text_muted())
            .child(crate::i18n::tr("discoverGuest.unsupported")));
    }
    if message.edited_at.is_some() {
        body = body.child(div().text_size(px(11.)).text_color(Theme::text_tertiary())
            .child(crate::i18n::tr("chat.message.edited")));
    }
    if has_attachments {
        body = body.child(div().flex().items_center().gap(px(5.)).text_size(px(13.)).text_color(Theme::text_muted())
            .child(icon("icons/solar-paperclip-bold-duotone.svg", 15., Theme::text_muted()))
            .child(crate::i18n::tr("discoverGuest.attachment")));
    }
    body
}

fn message_body_column(message: &Message) -> gpui::Div {
    div().flex().flex_col().min_w(px(0.0)).flex_none()
        .debug_selector({ let id = message.id.clone(); move || format!("message-body-{id}") })
}

// Use only the text's line height between grouped messages. Check the actual
// neighbours so dividers inserted after grouping keep their usual spacing.
fn message_padding(items: &[ChatItem], ix: usize, messages: &[Message]) -> [f32; 2] {
    let row = &items[ix];
    if !row.is_text_row(messages) {
        return [MESSAGE_PADDING; 2];
    }
    let joins_previous = row.is_grouped() && ix > 0 && items[ix - 1].is_text_row(messages);
    let joins_next = items.get(ix + 1).is_some_and(|next| next.is_grouped() && next.is_text_row(messages));
    [
        if joins_previous { 0.0 } else { MESSAGE_PADDING },
        if joins_next { 0.0 } else { MESSAGE_PADDING },
    ]
}

pub(crate) fn has_message_blocks(message: &Message) -> bool {
    super::conversation_tools::is_private(message)
        || !message.sticker_items.is_empty() || !message.attachments.is_empty() || message.forwarded_from.is_some()
        || message.embeds.as_array().is_some_and(|embeds| !embeds.is_empty())
        || message.components.as_ref().is_some_and(|nodes| !nodes.is_empty())
        || message.poll.as_ref().is_some_and(|poll| !poll.is_null())
}

#[derive(Clone)]
pub(crate) struct ChatRows {
    items: Rc<[ChatItem]>,
    messages: Rc<Vec<Message>>,
    loading_older: bool,
}

impl ChatRows {
    #[cfg(any(debug_assertions, test))]
    pub(crate) fn len(&self) -> usize {
        self.items.len()
    }

    /// Identity of a row for diffing consecutive layouts (not its look: a changed `grouped` flag
    /// keeps the key, the visible rows are re-measured on every paint anyway).
    fn item_key(&self, item: &ChatItem) -> u64 {
        use std::hash::{Hash, Hasher};
        let mut hasher = std::collections::hash_map::DefaultHasher::new();
        match item {
            ChatItem::Welcome => 0u8.hash(&mut hasher),
            ChatItem::DateSeparator { date } => { 1u8.hash(&mut hasher); date.hash(&mut hasher) }
            ChatItem::NewMessages { .. } => 2u8.hash(&mut hasher),
            ChatItem::System(_) => { 3u8.hash(&mut hasher); self.message_id(item).hash(&mut hasher) }
            ChatItem::Message { .. } => { 4u8.hash(&mut hasher); self.message_id(item).hash(&mut hasher) }
            ChatItem::Pending { .. } => { 5u8.hash(&mut hasher); self.message_id(item).hash(&mut hasher) }
        }
        hasher.finish()
    }

    fn message_id<'a>(&'a self, item: &'a ChatItem) -> Option<&'a str> {
        match item {
            ChatItem::Pending { draft, .. } => Some(&draft.message.id),
            _ => item.message_index().map(|index| self.messages[index].id.as_str()),
        }
    }

    /// Whether the row was written by `me`. The gateway may send `author_id` as a float number
    /// (or omit it), so the nested `author.id` integer is the reliable fallback.
    fn is_by(&self, item: &ChatItem, me: &str) -> bool {
        if let ChatItem::Pending { draft, .. } = item {
            return draft.message.author_id == me;
        }
        item.message_index().is_some_and(|index| {
            let message = &self.messages[index];
            message.author_id == me || message.author.as_ref().is_some_and(|author| author.id.to_string() == me)
        })
    }
}

#[derive(Default)]
pub(crate) struct ChatHistory {
    messages: Rc<Vec<Message>>,
    layout: RefCell<Option<CachedChatLayout>>,
}

struct CachedChatLayout {
    items: Rc<[ChatItem]>,
    pending: Vec<Rc<PendingMessage>>,
    has_more: bool,
    first_unread: Option<String>,
    language: &'static str,
    created_at: chrono::DateTime<chrono::Local>,
    expires_at: Option<chrono::DateTime<chrono::FixedOffset>>,
}

impl From<Vec<Message>> for ChatHistory {
    fn from(messages: Vec<Message>) -> Self {
        Self { messages: Rc::new(messages), layout: RefCell::default() }
    }
}

impl Deref for ChatHistory {
    type Target = [Message];

    fn deref(&self) -> &Self::Target {
        &self.messages
    }
}

impl ChatHistory {
    pub(crate) fn messages(&self) -> &[Message] {
        &self.messages
    }

    pub(crate) fn edit(&mut self) -> &mut Vec<Message> {
        self.layout.get_mut().take();
        Rc::make_mut(&mut self.messages)
    }

    pub(crate) fn chat_rows(&self, meta: &ChatMeta, pending: &[Rc<PendingMessage>]) -> ChatRows {
        self.chat_rows_at(meta, pending, chrono::Local::now(), crate::i18n::language())
    }

    #[cfg(debug_assertions)]
    pub(crate) fn preview_rows(self) -> ChatRows {
        let (items, _) = HomeView::build_chat_items(&self.messages, &[], chrono::Local::now());
        ChatRows { items: items.into(), messages: self.messages, loading_older: false }
    }

    fn chat_rows_at(&self, meta: &ChatMeta, pending: &[Rc<PendingMessage>], now: chrono::DateTime<chrono::Local>, language: &'static str) -> ChatRows {
        let mut layout = self.layout.borrow_mut();
        let items = if let Some(cached) = layout.as_ref().filter(|cached| {
            cached.has_more == meta.has_more
                && cached.pending.len() == pending.len()
                && cached.pending.iter().zip(pending).all(|(before, after)| Rc::ptr_eq(before, after))
                && cached.first_unread == meta.first_unread
                && cached.language == language
                && cached.created_at.date_naive() == now.date_naive()
                && cached.created_at.offset() == now.offset()
                && now >= cached.created_at
                && cached.expires_at.is_none_or(|expires| now < expires)
        }) {
            cached.items.clone()
        } else {
            let (items, expires_at) = HomeView::build_chat_items(&self.messages, pending, now);
            let items = Rc::from(HomeView::with_chat_list_markers(items, &self.messages, meta));
            *layout = Some(CachedChatLayout {
                items: Rc::clone(&items),
                pending: pending.to_vec(),
                has_more: meta.has_more,
                first_unread: meta.first_unread.clone(),
                language,
                created_at: now,
                expires_at,
            });
            items
        };
        ChatRows { items, messages: self.messages.clone(), loading_older: meta.loading_older }
    }
}

/// What `chat_body`/`build_chat_items_full` need beyond the message list to render the top-of-list
/// states: the welcome block's text/avatar and the pagination flags. Built by the server/DM render
/// paths. `has_more` mirrors React `pageInfo.has_next` (older messages still exist); welcome and the
/// top date separator are shown only when it is false. Loading older history uses a viewport
/// overlay so transient loading UI never replaces the reader's scroll anchor.
#[derive(Clone, Default)]
pub struct ChatMeta {
    pub welcome_name: String,
    pub welcome_topic: Option<String>,
    pub welcome_avatar: Option<String>,
    pub is_dm: bool,
    pub is_group: bool,
    pub is_forum: bool,
    pub has_more: bool,
    pub loading_older: bool,
    pub first_unread: Option<String>,
}

/// Typing user info
#[derive(Clone)]
pub struct TypingUser {
    pub user_id: String,
    pub username: String,
    pub display_name: String,
    pub avatar_url: Option<String>,
}

/// The picture of a reaction emoji: a guild emoji, or Twemoji of the native one (None for plain text).
/// How a reaction is named in text: `:name:` for a guild emoji, the emoji itself otherwise.
pub(crate) fn reaction_label(reaction: &str) -> String {
    if let Some(end) = emoji::guild_emoji_end(reaction) {
        let inner = reaction[..end].trim_end_matches('>');
        let mut parts = inner.trim_start_matches("<a").trim_start_matches('<').split(':').filter(|p| !p.is_empty());
        if let Some(name) = parts.next() {
            return format!(":{name}:");
        }
    }
    reaction.to_owned()
}

pub(crate) fn reaction_url(reaction: &str) -> Option<String> {
    if let Some(end) = emoji::guild_emoji_end(reaction) {
        let inner = &reaction[..end];
        let animated = inner.starts_with("<a:");
        let id = inner.trim_end_matches('>').rsplit(':').next()?;
        return Some(emoji::guild_emoji_url(id, animated));
    }
    let native = emoji::parse_shortcodes(reaction);
    match emoji::segments(&native).first() {
        Some(Segment::Emoji(found)) => Some(emoji::twemoji_url(found)),
        _ => None,
    }
}

fn size_text(bytes: u64) -> String {
    match bytes {
        0..=1023 => format!("{bytes} B"),
        1024..=1_048_575 => format!("{:.1} KB", bytes as f64 / 1024.0),
        _ => format!("{:.1} MB", bytes as f64 / 1_048_576.0),
    }
}

/// React `isTenorGifUrl`: a Tenor media URL used as the whole message content renders as a GIF
/// rather than a text link. Parse the URL so matching a provider never depends on the path.
fn is_tenor_gif_url(url: &str) -> bool {
    let Ok(url) = reqwest::Url::parse(url.trim()) else { return false };
    if !matches!(url.scheme(), "http" | "https") || url.path() == "/" { return false; }
    let Some(host) = url.host_str() else { return false };
    let path = url.path().to_ascii_lowercase();
    if host.ends_with(".tenor.com") {
        return path.ends_with(".gif") || path.ends_with(".mp4");
    }
    [".klipy.com", ".klipy.co"].into_iter().any(|suffix| {
        host.strip_suffix(suffix).and_then(|host| host.strip_prefix("static"))
            .is_some_and(|suffix| suffix.is_empty() || suffix.len() == 1 && suffix.as_bytes()[0].is_ascii_digit())
    })
}

/// Which renderer an attachment needs (React `getMediaKind`).
#[derive(Clone, Copy, PartialEq)]
enum MediaKind {
    Image,
    Gif,
    Video,
    Audio,
    File,
}

fn media_kind(content_type: &str) -> MediaKind {
    if content_type == "image/gif" {
        MediaKind::Gif
    } else if content_type.starts_with("image/") {
        MediaKind::Image
    } else if content_type.starts_with("video/") {
        MediaKind::Video
    } else if content_type.starts_with("audio/") {
        MediaKind::Audio
    } else {
        MediaKind::File
    }
}

fn is_visual_media(content_type: &str) -> bool {
    content_type.starts_with("image/") || content_type.starts_with("video/")
}

/// "Görsel, Dosya": what a notification says in place of what the message carries.
pub(crate) fn notification_labels(message: &Message) -> String {
    use crate::i18n::tr;
    let attachments: Vec<crate::app_api::Attachment> = if message.attachments.is_empty() {
        message.forwarded_from.as_ref()
            .and_then(|forward| forward.get("attachments"))
            .and_then(|attachments| serde_json::from_value(attachments.clone()).ok())
            .unwrap_or_default()
    } else {
        message.attachments.clone()
    };
    let mut labels: Vec<&str> = attachments.iter().map(|attachment| {
        let kind = attachment.content_type.as_str();
        if kind == "image/gif" { "GIF" }
        else if kind.starts_with("image/") { tr("soundboard.image") }
        else if kind.starts_with("video/") { "Video" }
        else if kind.starts_with("audio/") { tr("socialRoom.audio") }
        else { tr("chat.file") }
    }).collect();
    if is_tenor_gif_url(message.content.trim()) {
        labels.push("GIF");
    }
    if message.poll.as_ref().is_some_and(|poll| !poll.is_null()) {
        labels.push(tr("search.poll"));
    }
    if !message.sticker_items.is_empty(){ labels.push(tr("stickers.title")); }
    labels.dedup();
    if labels.is_empty() && message.content.trim().is_empty() {
        // a bot's embed-only message: its title or description
        let embed = message.embeds.as_array().and_then(|embeds| embeds.first());
        return embed
            .and_then(|embed| embed["title"].as_str().or_else(|| embed["description"].as_str()))
            .unwrap_or_default()
            .to_owned();
    }
    labels.join(", ")
}

/// React `MessageEmbed` accent color: `#rrggbb` from the embed `color` int, else indigo `#6366f1`.
fn embed_accent(color: Option<i64>) -> gpui::Rgba {
    match color {
        Some(c) if c >= 0 => gpui::rgb((c as u32) & 0x00ff_ffff),
        _ => crate::theme::tw::indigo_500(),
    }
}

const VIDEO_MAX_HEIGHT: f32 = 500.0;

fn visual_preview_size(kind: MediaKind, width: f32, height: f32, decoded: Option<(f32, f32)>) -> (f32, f32) {
    // The first message event may lack dimensions. Prefer the decoded image
    // when the metadata disagrees, but keep original sizes across rounding.
    let metadata = (width > 0.0 && height > 0.0).then_some((width, height));
    let (mut w, mut h) = match (metadata, decoded.filter(|&(w, h)| w > 0.0 && h > 0.0)) {
        (Some((w, h)), Some((pw, ph))) if (w * ph - h * pw).abs() <= w.max(h) => (w, h),
        (_, Some(size)) | (Some(size), None) => size,
        (None, None) => match kind {
            MediaKind::Video => (400.0, 225.0),
            MediaKind::Gif => (300.0, 200.0),
            _ => (400.0, 260.0),
        },
    };
    if kind == MediaKind::Gif && w < 200.0 && h < 150.0 {
        let scale = (200.0 / w).min(150.0 / h);
        w *= scale;
        h *= scale;
    }
    let max_height = if kind == MediaKind::Video { VIDEO_MAX_HEIGHT } else { 350.0 };
    let scale = (400.0 / w).min(max_height / h).min(1.0);
    (w * scale, h * scale)
}

#[test]
fn video_preview_preserves_aspect_ratio() {
    let video_preview_size = |w, h, poster| visual_preview_size(MediaKind::Video, w, h, poster);
    let (w, h) = video_preview_size(1080.0, 1920.0, None);
    assert!((w - 281.25).abs() < 0.001 && (h - 500.0).abs() < 0.001);
    assert_eq!(video_preview_size(1600.0, 400.0, None), (400.0, 100.0));
    assert_eq!(video_preview_size(120.0, 120.0, None), (120.0, 120.0));
    assert_eq!(video_preview_size(0.0, 0.0, Some((360.0, 640.0))), (281.25, 500.0));
    assert_eq!(video_preview_size(400.0, 225.0, Some((360.0, 640.0))), (281.25, 500.0));
    assert_eq!(video_preview_size(0.0, 0.0, None), (400.0, 225.0));
}

fn embed_image_ratio(raw: &serde_json::Value, loaded: Option<(f32, f32)>) -> f32 {
    let valid = |(w, h): &(f32, f32)| w.is_finite() && h.is_finite() && *w > 0.0 && *h > 0.0;
    let dimensions = raw["width"].as_f64().zip(raw["height"].as_f64())
        .map(|(w, h)| (w as f32, h as f32)).filter(valid).or(loaded.filter(valid));
    dimensions
        .map(|(w, h)| (w / h).clamp(0.05, 20.0)).unwrap_or(16.0 / 9.0)
}

/// Whether `row` replies to `message_id`.
pub(crate) fn quotes_message(row: &Message, message_id: &str) -> bool {
    row.reply_to.as_ref().is_some_and(|reply| {
        reply["id"].as_str().map(str::to_owned).or_else(|| reply["id"].as_i64().map(|id| id.to_string())).as_deref()
            == Some(message_id)
    })
}

/// Marks the quote of every reply to a deleted message (web `useChatMessages`: "Bu mesaj silindi").
pub(crate) fn mark_quotes_deleted(rows: &mut [Message], message_id: &str) -> bool {
    let mut changed = false;
    for row in rows.iter_mut().filter(|row| quotes_message(row, message_id)) {
        if let Some(reply) = row.reply_to.as_mut() {
            reply["content"] = serde_json::Value::String(crate::i18n::tr("chat.messageDeleted").to_owned());
            reply["mentions"] = serde_json::Value::Null;
            changed = true;
        }
    }
    changed
}

/// First non-empty line of a reply/forward preview, trimmed to a sane length.
/// React `truncateReplyText`: the first `max` characters, never cutting a mention or emoji token in two.
fn truncate_reply_text(text: &str, max: usize) -> String {
    if text.chars().count() <= max {
        return text.to_owned();
    }
    let mut end = text.char_indices().nth(max).map_or(text.len(), |(index, _)| index);
    let mut from = 0;
    while let Some(open) = text[from..].find('<').map(|at| at + from) {
        let Some(close) = text[open..].find('>').map(|at| at + open + 1) else { break };
        let token = &text[open + 1..close - 1];
        let mention = token
            .strip_prefix("@&")
            .or_else(|| token.strip_prefix("@!"))
            .or_else(|| token.strip_prefix('@'))
            .or_else(|| token.strip_prefix('#'))
            .is_some_and(|id| !id.is_empty() && id.chars().all(|c| c.is_ascii_digit()));
        let emoji = crate::chat::emoji::guild_emoji(&text[open..close]).is_some_and(|(_, _, len)| len == close - open);
        if (mention || emoji) && open < end && close > end {
            end = close;
            break;
        }
        from = close;
    }
    format!("{}{}", &text[..end], if end < text.len() { "…" } else { "" })
}

/// Relative "expires in …" label for a self-destructing message (React `MessageExpiryNotice`).
/// `None` once it has elapsed. Snapshot like the poll timer — refreshes on repaint.
fn expiry_label(expires_at: &str) -> Option<String> {
    let expires = chrono::DateTime::parse_from_rfc3339(expires_at).ok()?;
    let millis = (expires.with_timezone(&chrono::Utc) - chrono::Utc::now()).num_milliseconds();
    if millis <= 0 {
        return None;
    }
    const MINUTE: i64 = 60_000;
    const HOUR: i64 = 60 * MINUTE;
    const DAY: i64 = 24 * HOUR;
    if millis > 30 * DAY {
        return super::expiry::expiry_tooltip(expires_at);
    }
    let (key, count) = if millis >= DAY - HOUR / 2 {
        ("common.time.daysLong", (millis + DAY / 2) / DAY)
    } else if millis >= HOUR - MINUTE / 2 {
        ("common.time.hoursLong", (millis + HOUR / 2) / HOUR)
    } else if millis >= MINUTE {
        ("common.time.minutesLong", (millis + MINUTE - 1) / MINUTE)
    } else {
        ("common.time.secondsLong", (millis + 999) / 1000)
    };
    let amount = crate::i18n::format(key, &[("count", &count.to_string())]);
    let relative = crate::i18n::format("characters.daily.in", &[("time", &amount)]);
    Some(crate::i18n::format("messageExpiry.expiresIn", &[("time", &relative)]))
}

impl HomeView {
    // ==================== DATE SEPARATOR ====================
    /// Renders a date separator line (React: DateSeparator.tsx)
    fn date_separator(&self, date: &str) -> AnyElement {
        div()
            .h(px(24.0))
            .w_full()
            .px(px(16.0))
            .flex()
            .items_center()
            .justify_center()
            .child(
                div()
                    .w_full()
                    .flex()
                    .items_center()
                    .child(div().flex_1().h(px(1.0)).bg(alpha(Theme::surface_inset(), 0.8)))
                    .child(
                        div()
                            .flex_none()
                            .px(px(8.0))
                            .py(px(4.0))
                            .child(
                                div()
                                    .text_size(px(12.0))
                                    .line_height(px(16.0))
                                    .font(crate::theme::inter(FontWeight::MEDIUM))
                                    .text_color(Theme::text_tertiary())
                                    .child(SharedString::from(date.to_string())),
                            ),
                    )
                    .child(div().flex_1().h(px(1.0)).bg(alpha(Theme::surface_inset(), 0.8))),
            )
            .into_any_element()
    }

    // ==================== NEW MESSAGE MARKER ====================
    /// Renders the "New Messages" divider (React: NewMessagesDivider.tsx)
    fn new_message_marker(&self, date: Option<&str>) -> AnyElement {
        let label = match date {
            Some(d) => format!("{} — {}", crate::i18n::tr("chat.newMessagesLabel"), d),
            None => crate::i18n::tr("chat.newMessagesLabel").to_string(),
        };
        div()
            .h(px(24.0))
            .w_full()
            .px(px(16.0))
            .flex()
            .items_center()
            .justify_center()
            .child(
                div()
                    .w_full()
                    .flex()
                    .items_center()
                    .child(div().flex_1().h(px(1.0)).bg(crate::theme::alpha(crate::theme::tw::red_500(), 0.6)))
                    .child(
                        div()
                            .px(px(8.0))
                            .py(px(4.0))
                            .child(
                                div()
                                    .text_size(px(12.0))
                                    .font(crate::theme::inter(FontWeight::SEMIBOLD))
                                    .text_color(crate::theme::tw::red_400())
                                    .child(SharedString::from(label)),
                            ),
                    )
                    .child(div().flex_1().h(px(1.0)).bg(crate::theme::alpha(crate::theme::tw::red_500(), 0.6))),
            )
            .into_any_element()
    }

    // ==================== TYPING INDICATOR ====================
    fn active_typing_users(&self) -> Vec<TypingUser> {
        let Some((_, channel)) = self.open_scope() else { return Vec::new() };
        let (Some(data), Some(users)) = (self.data(), self.typing.get(&channel)) else { return Vec::new() };
        let me = data.me.id.to_string();
        let dm = self.dm.as_ref().and_then(|state| data.dms.get(state.index));
        let mut users = users.iter().filter(|(id, at)| **id != me && at.elapsed().as_secs() < 10).collect::<Vec<_>>();
        users.sort_by(|(left_id, left_time), (right_id, right_time)| left_time.cmp(right_time).then_with(|| left_id.cmp(right_id)));
        users.into_iter().filter_map(|(id, _)| {
            if let Some(participant) = dm.into_iter()
                .flat_map(|dm| dm.participant.iter().chain(dm.participants.iter()))
                .find(|participant| participant.user_id.to_string() == *id)
            {
                return Some(TypingUser {
                    user_id: id.clone(),
                    username: participant.username.clone(),
                    display_name: participant.display_name.clone(),
                    avatar_url: participant.avatar_url.clone(),
                });
            }
            if let Some(crate::home::Fetch::Ready(members)) = self.server.as_ref().map(|state| &state.members) {
                let user = id.parse::<i64>().ok()?;
                if let Some(member) = members.iter().find_map(|line| match line {
                    crate::server::Line::Member(member) if member.user_id == user => Some(member),
                    _ => None,
                }) {
                    return Some(TypingUser {
                        user_id: id.clone(), username: member.username.clone(),
                        display_name: member.name.clone(), avatar_url: member.avatar.clone(),
                    });
                }
            }
            let row = self.stores.users.get(id)?;
            Some(TypingUser {
                user_id: id.clone(),
                username: row["username"].as_str()?.to_owned(),
                display_name: row["display_name"].as_str().unwrap_or_default().to_owned(),
                avatar_url: row["avatar_url"].as_str().map(str::to_owned),
            })
        }).collect()
    }

    /// Renders the typing indicator row (React: TypingIndicator.tsx)
    fn typing_indicator_row(&mut self, users: &[TypingUser], cx: &mut Context<Self>) -> AnyElement {
        if users.is_empty() {
            return div().into_any_element();
        }

        // Build user names text
        let names: Vec<&str> = users.iter().take(3).map(|u| {
            if u.display_name.is_empty() { u.username.as_str() } else { u.display_name.as_str() }
        }).collect();
        let suffix = if users.len() > names.len() {
            let count = (users.len() - names.len()).to_string();
            crate::i18n::format("chat.typingAndMore", &[("count", &count)])
        } else {
            crate::i18n::tr("chat.typingOne").to_owned()
        };
        // Typing names retain their Nexus styles but never include server tags.
        let mut typing_label = div().flex().items_center().min_w_0().overflow_hidden().whitespace_nowrap();
        for (position, user) in users.iter().take(3).enumerate() {
            if position > 0 {
                typing_label = typing_label.child(", ");
            }
            let shown = if user.display_name.is_empty() { user.username.clone() } else { user.display_name.clone() };
            typing_label = typing_label.child(crate::name_style::name_without_tag(user.user_id.parse::<i64>().ok(), shown));
        }
        let _ = &names;
        typing_label = typing_label.child(SharedString::from(format!(" {suffix}")));

        // Build avatar stack (max 3)
        let mut avatars = div().flex().items_center();
        for (i, user) in users.iter().take(3).enumerate() {
            let margin = if i == 0 { px(0.0) } else { px(-6.0) };
            let name = if user.display_name.is_empty() { &user.username } else { &user.display_name };
            let face = self.avatar_in_row(
                &format!("typing-{}", user.user_id),
                user.avatar_url.as_deref(),
                name,
                // `w-6 h-6 border-2`: the picture fills the 20px inside the border (24px stuck out at the corner)
                20.0,
                10.0,
                None,
                cx,
            );
            avatars = avatars.child(
                div()
                    .ml(margin)
                    .size(px(24.0))
                    .rounded_full()
                    .border_2()
                    .border_color(Theme::surface_base())
                    .overflow_hidden()
                    .child(face),
            );
        }

        // Bouncing dots
        let dots = div()
            .flex()
            .items_center()
            .gap(px(4.0))
            .px(px(10.0))
            .py(px(8.0))
            .bg(Theme::surface_inset())
            .rounded(px(16.0))
            .children((0usize..3).map(|index| {
                gpui::paint_animation(("chat-typing-dot", index),
                    div().relative().size(px(6.0)).rounded_full().bg(Theme::text_muted()),
                    gpui::PaintAnimation::Bounce { duration: std::time::Duration::from_secs(1), height: 3.0, phase: (2 - index) as f32 * 0.15 })
            }));

        div()
            .h(px(32.0))
            .w_full()
            .px(px(16.0))
            .pt(px(8.0))
            .flex()
            .items_center()
            .gap(px(8.0))
            .child(avatars)
            .child(dots)
            .child(
                div()
                    .text_size(px(12.0))
                    .line_height(px(16.0))
                    .text_color(Theme::text_muted())
                    .min_w_0()
                    .overflow_hidden()
                    .child(typing_label),
            )
            .into_any_element()
    }

    // ==================== WELCOME BLOCK ====================
    /// The welcome block at the top of a channel, DM or forum thread (React: WelcomeBlock.tsx).
    fn welcome_block(&mut self, meta: &ChatMeta, cx: &mut Context<Self>) -> AnyElement {
        let name = if meta.welcome_name.is_empty() { crate::i18n::tr("chat.thisChannel").to_string() } else { meta.welcome_name.clone() };
        let initial = name.chars().next().unwrap_or('?').to_uppercase().to_string();
        let individual = meta.is_dm && !meta.is_group;
        let initial_disc = |initial: String| {
            div()
                .size(px(68.0))
                .rounded_full()
                .bg(Theme::surface_inset())
                .flex()
                .items_center()
                .justify_center()
                .child(
                    div()
                        .text_size(px(24.0))
                        .font(crate::theme::inter(FontWeight::BOLD))
                        .text_color(Theme::text_secondary())
                        .child(SharedString::from(initial)),
                )
                .into_any_element()
        };

        let kind = (!meta.is_dm && !meta.is_forum).then(|| self.active_guild_channel().map(|c| c.channel_type.as_str())).flatten();
        let announcement = kind == Some("announcement") && self.current_announcement().is_some();
        let welcome_color = match kind {
            Some("stage") => tw::pink_400(),
            Some("announcement") => tw::orange_400(),
            _ => tw::green_400(),
        };
        let icon_view = if individual {
            match meta.welcome_avatar.as_deref().and_then(|url| self.images.get(url, 68, cx)) {
                // the picture carries its own radius: GPUI's overflow clip does not round children
                Some(picture) => div()
                    .size(px(68.0))
                    .flex_none()
                    .rounded_full()
                    .bg(Theme::surface_inset())
                    .child(img(picture).size(px(68.0)).object_fit(ObjectFit::Cover).rounded_full())
                    .into_any_element(),
                None => initial_disc(initial),
            }
        } else if meta.is_dm {
            div()
                .size(px(68.0))
                .rounded_full()
                .bg(Theme::surface_inset())
                .flex()
                .items_center()
                .justify_center()
                .text_size(px(30.0))
                .child("💬")
                .into_any_element()
        } else {
            // Cropped to a square first and drawn with `Fill`: with `Cover` a non-square picture overflows
            // the box and the vendored GPUI rounds the overflowing bounds, not the visible disc.
            match meta.welcome_avatar.as_deref().and_then(|url| self.images.get_cover(url, 68, 68, cx)) {
                // The channel avatar in the same 68px disc as the type icon; the picture carries the
                // radius itself because GPUI's overflow clip does not round children.
                Some(picture) => div()
                    .size(px(68.0))
                    .flex_none()
                    .rounded_full()
                    .bg(crate::theme::alpha(Theme::surface_inset(), 0.6))
                    .child(img(picture).size(px(68.0)).object_fit(ObjectFit::Fill).rounded_full())
                    .into_any_element(),
                None => div()
                    .size(px(68.0))
                    .rounded_full()
                    .bg(crate::theme::alpha(Theme::surface_inset(), 0.6))
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(crate::ui::icon(
                        if meta.is_forum { crate::ui::action_icons::DISCUSSION } else {
                            self.active_guild_channel().map(crate::server::channel_icon).unwrap_or("icons/lucide-hash.svg")
                        },
                        36.0, if meta.is_forum { gpui::rgb(0x22d3ee) } else { welcome_color }))
                    .into_any_element(),
            }
        };

        let title = if meta.is_dm || meta.is_forum {
            name.clone()
        } else {
            crate::i18n::format("chat.welcomeChannel", &[("name", &name)])
        };
        let description = if meta.is_dm && meta.is_group {
            crate::i18n::tr("chat.welcomeGroupDM").to_string()
        } else if meta.is_dm {
            crate::i18n::format("chat.welcomeDM", &[("name", &name)])
        } else if meta.is_forum {
            crate::i18n::tr("forum.threadStart").to_string()
        } else if announcement {
            crate::i18n::tr("announcement.barText").to_string()
        } else {
            crate::i18n::format("chat.welcomeChannelDesc", &[("name", &name)])
        };
        // The channel / person name inside the sentence is semibold secondary text, as in React.
        let marked = if meta.is_dm { name.clone() } else { format!("#{name}") };
        let mut highlights = Vec::new();
        if let Some(start) = description.find(&marked).filter(|_| !meta.is_forum && !(meta.is_dm && meta.is_group)) {
            highlights.push((
                start..start + marked.len(),
                gpui::HighlightStyle {
                    font_weight: Some(FontWeight::SEMIBOLD),
                    color: Some(Theme::text_secondary().into()),
                    ..Default::default()
                },
            ));
        }

        let mut block = div()
            .pt(px(24.0))
            .pb(px(8.0))
            // Horizontal padding so the welcome header (avatar + title + description) is not flush
            // against the left edge, matching React's WelcomeBlock inset.
            .px(px(16.0))
            .flex()
            .flex_col()
            .items_start()
            .gap(px(8.0))
            .child(div().flex_none().child(icon_view))
            .child(
                div()
                    .text_size(px(28.0))
                    .line_height(px(34.0))
                    .font(crate::theme::inter(FontWeight::BOLD))
                    .text_color(Theme::text_primary())
                    .child(SharedString::from(title)),
            )
            .child(
                div()
                    .text_size(px(15.0))
                    .line_height(px(24.0))
                    .text_color(Theme::text_tertiary())
                    .child(gpui::StyledText::new(SharedString::from(description)).with_highlights(highlights)),
            );

        if let Some(topic) = meta.welcome_topic.as_deref().filter(|t| !t.is_empty() && !meta.is_dm) {
            block = block.child(
                div()
                    .text_size(px(14.0))
                    .line_height(px(22.0))
                    .text_color(crate::theme::alpha(Theme::text_tertiary(), 0.8))
                    .mt(px(2.0))
                    .child(SharedString::from(topic.to_string())),
            );
        }

        if announcement {
            block = block.children(self.announcement_follow(true, cx));
        }
        block.into_any_element()
    }

    // ==================== SKELETON LOADING ====================
    /// One message-shaped skeleton row (avatar + name/time + a content line). `width_factor` scales
    /// the content line so a stack of rows looks like varied message lengths.
    fn skeleton_row(width_factor: f32) -> gpui::Div {
        div()
            .px(px(16.0))
            .py(px(6.0))
            .flex()
            .gap(px(16.0))
            // Avatar skeleton
            .child(
                div()
                    .size(px(40.0))
                    .rounded_full()
                    .bg(crate::theme::alpha(Theme::surface_inset(), 0.35)),
            )
            // Content skeleton
            .child(
                div()
                    .flex_1()
                    .flex()
                    .flex_col()
                    .gap(px(8.0))
                    // Name + time
                    .child(
                        div()
                            .flex()
                            .gap(px(8.0))
                            .child(div().w(px(80.0)).h(px(14.0)).rounded(px(7.0)).bg(crate::theme::alpha(Theme::surface_inset(), 0.35)))
                            .child(div().w(px(40.0)).h(px(14.0)).rounded(px(7.0)).bg(crate::theme::alpha(Theme::surface_inset(), 0.2))),
                    )
                    // Content line
                    .child(
                        div()
                            .h(px(14.0))
                            .rounded(px(7.0))
                            .bg(crate::theme::alpha(Theme::surface_inset(), 0.35))
                            .w(px(300.0 * width_factor)),
                    ),
            )
    }

    /// Renders skeleton loading placeholders (React: Chat.tsx skeleton state)
    fn skeleton_loading(&self) -> AnyElement {
        let mut skeletons = div().debug_selector(|| "chat-message-skeleton".into())
            .w_full().flex().flex_col().pb(px(12.0));

        for i in 0..8 {
            let width_factor = match i % 4 {
                0 => 0.45,
                1 => 0.7,
                2 => 0.6,
                _ => 0.55,
            };
            skeletons = skeletons.child(Self::skeleton_row(width_factor));
        }

        skeletons.into_any_element()
    }

    // ==================== PERMISSIONS ====================

    /// React `canManageMessages`: in the open GUILD channel the current user has MANAGE_MESSAGES
    /// (bit 8192) or is the guild owner. Always false in a DM (no guild → no manage permission).
    pub(crate) fn can_manage_messages(&self) -> bool {
        self.open_scope().is_some_and(|(guild, _)| guild.is_some())
            && self.message_channel_permission(super::message_actions::MANAGE_MESSAGES)
    }

    // ==================== HOVER ACTIONS TOOLBAR ====================
    fn message_hover_changed(
        &mut self,
        message: &str,
        entered: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if entered {
            if self.message_ui.hovered_message.as_deref() != Some(message) {
                self.message_ui.hovered_message = Some(message.to_owned());
                crate::ui::gif::set(&SharedString::from(format!("msg-{message}")));
                cx.notify();
            }
            return;
        }
        if self.message_ui.hovered_message.as_deref() != Some(message) {
            return;
        }
        let pointer = window.mouse_position();
        let inside = window.is_window_hovered() && [
            format!("message-row-bounds-{message}"),
            format!("message-toolbar-bounds-{message}"),
        ].iter().any(|key| crate::ui::anchor::bounds(key).is_some_and(|bounds| bounds.contains(&pointer)));
        if !inside {
            self.message_ui.hovered_message = None;
            crate::ui::gif::clear(&SharedString::from(format!("msg-{message}")));
            cx.notify();
        }
    }

    /// Renders the hover actions toolbar for a message (React: MessageHoverActions.tsx)
    fn hover_actions(&mut self, message: &Message, protect_receipt: bool, cx: &mut Context<Self>) -> AnyElement {
        use super::message_actions::{ADD_REACTIONS, SEND_MESSAGES};
        // The toolbar overlaps the preceding row. An invisible mouse blocker
        // would still intercept that row's hover during hit testing.
        if self.message_ui.hovered_message.as_deref() != Some(message.id.as_str()) {
            return div().absolute().into_any_element();
        }
        let ephemeral = Self::message_ephemeral(message);
        let hover_id = message.id.clone();
        // Leave the checks accessible. Keep two pixels of overlap for the pointer.
        let bar_top = if protect_receipt {
            let row = crate::ui::anchor::bounds(&format!("message-row-bounds-{}", message.id));
            let viewport = crate::ui::anchor::bounds("message-scroll-viewport");
            match (row, viewport) {
                (Some(row), Some(view)) if row.top() - px(32.0) < view.top() => {
                    (row.bottom() - px(2.0)).min(view.bottom() - px(34.0)) - row.top()
                }
                _ => px(-32.0),
            }
        } else {
            px(-17.0)
        };
        let mut bar = div().id(ElementId::Name(format!("hover-bar-{}", message.id).into())).absolute().top(bar_top).right(px(12.0))
            .h(px(34.0)).p(px(2.0)).flex().items_center().rounded(px(6.0))
            .border_1().border_color(Theme::border_strong())
            .bg(gpui::Rgba { a: 1.0, ..Theme::surface_overlay() }).shadow_lg()
            .block_mouse_except_scroll()
            .child(crate::ui::anchor::surface_probe(format!("message-toolbar-bounds-{}", message.id)))
            .on_hover_with_layout(cx.listener(move |this, over, window, cx| {
                this.message_hover_changed(&hover_id, *over, window, cx);
            }))
            .on_mouse_down(gpui::MouseButton::Left, |_,_,cx|cx.stop_propagation())
            .on_mouse_down(gpui::MouseButton::Right, |_,_,cx|cx.stop_propagation())
            .on_click(|_,_,cx|cx.stop_propagation());
        if !ephemeral && self.message_channel_permission(ADD_REACTIONS) {
            for (index, reaction) in self.recent_message_reactions().into_iter().enumerate() {
                let message_id = message.id.clone();
                let image = reaction_url(&reaction).and_then(|url| self.images.get(&url, 20, cx));
                bar = bar.child(div().id(("hover-quick-reaction", index)).size(px(28.0)).flex().items_center().justify_center()
                    .rounded(px(2.0)).cursor_pointer().hover(|s| s.bg(Theme::interactive_active()))
                    .children(image.map(|image| img(image).size(px(20.0))))
                    .on_click(cx.listener(move |this, _, _, cx| { cx.stop_propagation(); this.add_message_reaction(&message_id, &reaction, cx); })));
            }
            bar = bar.child(div().w(px(1.0)).h(px(16.0)).mx(px(2.0)).bg(Theme::border_default()));
        }
        let mut actions = Vec::new();
        let private = super::conversation_tools::is_private(message);
        if ephemeral {
            actions.push(("dismiss", "chat.dismissMessage", "icons/lucide-x.svg"));
        } else {
            if self.message_channel_permission(ADD_REACTIONS) { actions.push(("react", "chat.addReaction", "icons/solar-emoji-funny-circle-bold.svg")); }
            if !private && self.message_channel_permission(SEND_MESSAGES) { actions.push(("reply", "chat.reply", "icons/solar-reply-bold-duotone.svg")); }
            if !private && self.message_own(message) { actions.push(("edit", "chat.edit", "icons/solar-pen-bold-duotone.svg")); }
            if self.message_can_delete(message) { actions.push(("delete", "chat.delete", "icons/solar-trash-bin-trash-bold-duotone.svg")); }
            actions.push(("more", "chat.moreActions", "icons/lucide-more-horizontal.svg"));
        }
        for (action, label, path) in actions {
            let message = message.clone();
            bar = bar.child(div().id(SharedString::from(format!("action-{action}"))).size(px(28.0))
                .debug_selector(|| format!("message-action-{action}-{}", message.id))
                .flex().items_center().justify_center().rounded(px(2.0)).cursor_pointer()
                .hover(move |s| s.bg(if action == "delete" { alpha(tw::red_400(), 0.3) } else { Theme::interactive_active() }))
                .when(action == "react", |d| d.relative().child(crate::ui::anchor::surface_probe("message-react")))
                .child(icon(path, 20.0, Theme::text_secondary()))
                .simple_tooltip_at(format!("message-{}-{action}", message.id), [crate::i18n::tr(label)], Side::Top)
                .on_click(cx.listener(move |this, event: &gpui::ClickEvent, window, cx| {
                    cx.stop_propagation();
                    match action {
                        "react" => {
                            let anchor = crate::ui::anchor::bounds("message-react").unwrap_or(gpui::Bounds { origin: event.position(), size: gpui::size(px(0.0), px(0.0)) });
                            this.open_reaction_emoji_picker(&message, anchor, cx);
                        }
                        "reply" => { this.start_reply(&message, cx); this.composer.read(cx).focus(window); }
                        "edit" => { this.start_edit(&message, cx); this.composer.read(cx).focus(window); }
                        "delete" => {
                            if event.modifiers().shift { this.delete_message(message.id.clone(), cx); }
                            else { this.show_message_delete_confirmation(message.clone(), event.position(), window, cx); }
                        }
                        "more" => this.show_message_menu(message.clone(), event.position(), window, cx),
                        "dismiss" => this.dismiss_ephemeral_message(&message, cx),
                        _ => {}
                    }
                })));
        }
        bar.into_any_element()
    }

    // ==================== SYSTEM MESSAGE ====================
    /// Renders a system message (member_join, member_leave, etc.)
    pub(crate) fn system_message_row(&self, message: &Message, interactive: bool, cx: &mut Context<Self>) -> AnyElement {
        let pinned = message.message_type == "message_pinned";
        // React `SystemMessage.tsx` `iconMap` (and `tierUpIconMap` for the tier-up templates)
        let (icon_path, ink, tile) = match message.message_type.as_str() {
            "channel_follow_add" => ("icons/solar-volume-loud-bold-duotone.svg", tw::orange_500(), alpha(tw::orange_500(), 0.1)),
            "member_leave" => ("icons/solar-logout-2-bold-duotone.svg", Theme::status_warning(), Theme::status_warning_subtle()),
            "message_pinned" => (crate::ui::action_icons::PIN, Theme::text_secondary(), Theme::surface_inset()),
            "boost" => ("icons/solar-gas-station-bold-duotone.svg", gpui::rgb(0xfb7185), alpha(gpui::rgb(0xf43f5e), 0.1)),
            "call_started" => ("icons/solar-phone-bold.svg", Theme::status_success(), Theme::status_success_subtle()),
            "call_missed" => ("icons/solar-call-dropped-bold.svg", Theme::status_error(), Theme::status_error_subtle()),
            "call_ended" => ("icons/solar-call-cancel-bold.svg", Theme::text_tertiary(), Theme::surface_inset()),
            _ => ("icons/solar-login-2-bold.svg", Theme::status_success(), Theme::status_success_subtle()),
        };
        let content = message.content.as_str();
        let template = if message.message_type == "channel_follow_add" { "" } else { content };
        let (icon_path, ink, tile) = match template {
            "TIER_UP_1" => ("icons/solar-bottle-bold-duotone.svg", tw::emerald_400(), alpha(tw::emerald_500(), 0.1)),
            "TIER_UP_2" => ("icons/solar-gas-station-bold-duotone.svg", tw::violet_400(), alpha(tw::violet_500(), 0.1)),
            "TIER_UP_3" => ("icons/solar-rocket-2-bold-duotone.svg", tw::amber_400(), alpha(tw::amber_500(), 0.1)),
            _ => (icon_path, ink, tile),
        };
        let tier_up = template.starts_with("TIER_UP_");
        let rotated = message.message_type == "member_leave" && !tier_up;
        let marker = "￼";
        let localized = super::message_policy::system_text(&message.message_type, content, marker)
            .or_else(|| super::message_policy::system_text("system", content, marker))
            .unwrap_or_default();
        // `min-w-0 self-center text-sm leading-relaxed text-text-secondary`
        let mut label = div().min_w_0().my_auto().mr(px(8.0)).flex().flex_wrap().items_center()
            .text_size(px(14.0)).line_height(px(22.75)).font(crate::theme::inter(FontWeight::NORMAL))
            .text_color(Theme::text_secondary());
        let own = self.message_own(message);
        if let Some((before, after)) = localized.split_once(marker).filter(|_| !tier_up) {
            let username = message.author.as_ref().map_or("???", |author| {
                author.display_name.as_deref().filter(|name| !name.is_empty()).unwrap_or(&author.username)
            });
            let name = if pinned { format!("@{username}") } else { username.to_owned() };
            let author_id = super::message_policy::message_author_id(message).parse::<i64>().ok();
            if !before.trim().is_empty() { label = label.child(div().mr(px(4.0)).child(before.trim_end().to_owned())); }
            let chip = div().id("system-author").child(name).mr(px(4.0)).cursor_pointer()
                .when(pinned, |name| name.px(px(4.0)).rounded(px(4.0)).bg(alpha(Theme::accent_primary(), 0.15))
                    .text_color(Theme::accent_primary_text()).font(crate::theme::inter(FontWeight::MEDIUM))
                    .hover(|style| style.bg(alpha(Theme::accent_primary(), 0.25))))
                .when(!pinned, |name| name.font(crate::theme::inter(FontWeight::SEMIBOLD)).text_color(Theme::text_secondary())
                    .hover(|style| style.underline()))
                .when(author_id.is_some(), |name| {
                    name.on_click(cx.listener(move |this, event: &gpui::ClickEvent, _, cx| {
                        if let Some(author_id) = author_id {
                            this.open_user_popover(author_id, own, gpui::Bounds {
                                origin: event.position(),
                                size: gpui::size(px(0.0), px(0.0)),
                            }, cx);
                        }
                    }))
                });
            label = label.child(chip);
            if pinned && !content.starts_with('0') && content.parse::<u64>().is_ok()
                && content.bytes().all(|byte| byte.is_ascii_digit())
            {
                let id = content.to_owned();
                label = label.child(div().id("system-pinned-jump").cursor_pointer()
                    .hover(|style| style.underline()).child(after.trim_start().to_owned())
                    .on_click(cx.listener(move |this, _, _, cx| this.jump_to_message(id.clone(), cx))));
            } else if !after.trim().is_empty() {
                label = label.child(after.trim_start().to_owned());
            }
        } else {
            label = label.child(localized.replace(marker, "").trim().to_owned());
        }
        let highlighted = self.server.as_ref().map(|state| &state.pagination)
            .or_else(|| self.dm.as_ref().map(|state| &state.pagination))
            .and_then(|pagination| pagination.highlight.as_ref())
            .is_some_and(|(id, at)| id == &message.id && at.elapsed().as_millis() < crate::home::HIGHLIGHT_MS);
        // React `isMentioned`: the system message is about the viewer (tier-up templates name nobody)
        let mentioned = own && !tier_up;
        let (border, background) = if interactive && self.message_is_selected(message) {
            (gpui::transparent_black().into(), gpui::transparent_black().into())
        } else if highlighted {
            (alpha(gpui::rgb(0x3b82f6), 0.4), alpha(gpui::rgb(0x3b82f6), 0.1))
        } else if mentioned {
            (alpha(Theme::accent_primary(), 0.15), alpha(Theme::accent_primary(), 0.05))
        } else {
            (Theme::border_subtle(), alpha(Theme::surface_overlay(), 0.6))
        };
        // React `actions`: a `size-8` delete button at the end of the card, shown on hover
        let can_delete = interactive && !self.message_ui.read_only && self.message_can_delete(message);
        let target = message.clone();
        let delete = can_delete.then(|| div().ml_auto().size(px(32.0)).flex_none().my_auto().flex().items_center().justify_center()
            .when(self.selecting_messages(), |slot| slot.invisible())
            .child(div().id("system-message-delete").group("system-delete").relative().size(px(32.0)).flex().items_center().justify_center()
                .rounded(px(6.0)).border_1().border_color(Theme::border_strong())
                .bg(alpha(Theme::surface_overlay(), 0.9)).cursor_pointer()
                .invisible().group_hover("system-message", |style| style.visible())
                .hover(|style| style.bg(alpha(tw::red_400(), 0.2)))
                // the icon turns red with the button: an svg has no hover state of its own, so two icons swap
                .child(div().group_hover("system-delete", |style| style.invisible())
                    .child(icon("icons/solar-trash-bin-trash-bold-duotone.svg", 16.0, Theme::text_secondary())))
                .child(div().absolute().inset_0().flex().items_center().justify_center().invisible()
                    .group_hover("system-delete", |style| style.visible())
                    .child(icon("icons/solar-trash-bin-trash-bold-duotone.svg", 16.0, tw::red_400())))
                .simple_tooltip(format!("system-delete-{}", message.id), crate::i18n::tr("chat.delete"))
                .on_click(cx.listener(move |this, event: &gpui::ClickEvent, window, cx| {
                    cx.stop_propagation();
                    if event.modifiers().shift { this.delete_message(target.id.clone(), cx); }
                    else { this.show_message_delete_confirmation(target.clone(), event.position(), window, cx); }
                }))));
        let time = short_time(&message.created_at);
        let card = div()
            .w_full().p(px(8.0)).rounded(px(6.0)).border_1().border_color(border).bg(background).shadow_sm()
            // no `gap`: with auto margins in the row GPUI counts the gaps but does not paint them, which pushed the delete
            // button 30px short of the card's edge and glued the pieces together; margins are placed correctly
            .flex().items_start()
            .child(
                div().size(px(32.0)).flex_none().mr(px(8.0)).rounded(px(8.0)).bg(tile)
                    .flex().items_center().justify_center()
                    .child(icon(icon_path, 18.0, ink).when(rotated, |icon| {
                        icon.with_transformation(gpui::Transformation::rotate(gpui::radians(std::f32::consts::PI)))
                    })),
            )
            .child(label)
            .when(!time.is_empty(), |card| card.child(
                div().flex_none().my_auto().text_size(px(11.0)).text_color(Theme::text_muted())
                    .font(crate::theme::inter(FontWeight::NORMAL)).child(SharedString::from(time)),
            ))
            .children(delete);
        div().w_full().px(px(16.0)).py(px(6.0)).child(card).into_any_element()
    }
    // ==================== REPLY PREVIEW ====================
    /// Rich "replying to" preview (React `ReplyPreview.tsx`): the replied-to author's 16px avatar,
    /// their name, and either a `GIF` marker (Tenor content) or the first line of the quoted text.
    /// Rendered above the message header. `reply_to` is raw JSON shaped
    /// `{ id, content, author: { id, username, display_name, avatar_url } }`.
    fn reply_preview(&mut self, reply: &serde_json::Value, cx: &mut Context<Self>) -> Option<AnyElement> {
        // React bails out when there is no replied-to id.
        if reply.get("id").map_or(true, |id| id.is_null()) {
            return None;
        }
        let author = &reply["author"];
        let name = author["display_name"]
            .as_str()
            .filter(|s| !s.is_empty())
            .or_else(|| author["username"].as_str())
            .unwrap_or("?")
            .to_string();
        let avatar_url = author["avatar_url"].as_str().filter(|s| !s.is_empty());
        let content = reply["content"].as_str().filter(|s| !s.is_empty()).or_else(|| reply["sticker_items"][0]["name"].as_str()).unwrap_or("");

        // 16px avatar (static frame for a GIF when the row is not hovered — GPUI plays GIFs only
        // while hovered, so this already matches React's behaviour without the canvas dance).
        let face: AnyElement = match avatar_url.and_then(|url| self.images.get(url, 16, cx)) {
            Some(picture) => crate::media::picture(picture, format!("reply-avatar-{name}"))
                .size(px(16.0))
                .flex_none()
                .rounded_full()
                .object_fit(ObjectFit::Cover)
                .into_any_element(),
            None => div().size(px(16.0)).flex_none().rounded_full().bg(Theme::surface_inset()).into_any_element(),
        };

        let face = crate::profile_effects::avatar(crate::wire::id(&author["id"]).and_then(|id| id.parse().ok()).unwrap_or_default(), 16., face, false);
        let quoted: AnyElement = if is_tenor_gif_url(content) {
            div()
                .flex()
                .items_center()
                .gap(px(4.0))
                .text_size(px(12.0))
                .text_color(Theme::text_muted())
                .child(icon("icons/solar-stars-bold-duotone.svg", 12.0, Theme::text_muted()))
                .child("GIF")
                .into_any_element()
        } else {
            // React `parseReplyMarkdown`: shortcodes, markdown, mentions and server emoji (16px pictures) of the
            // quoted text on one clipped line.
            let quoted_text = if content.is_empty() {
                crate::i18n::tr("chat.message.fallbackReply").to_owned()
            } else {
                truncate_reply_text(content, 80)
                    .split('\n')
                    .map(str::trim)
                    .filter(|line| !line.is_empty())
                    .collect::<Vec<_>>()
                    .join(" ")
            };
            let mentions = text::mentions_of(&reply["mentions"]);
            let reply_id = reply["id"]
                .as_str()
                .map(str::to_owned)
                .or_else(|| reply["id"].as_i64().map(|id| id.to_string()))
                .unwrap_or_default();
            let style = text::Style { size: 12.0, color: Theme::text_muted(), flat_headers: true, ..text::Style::body() };
            let words = text::render_sized(self, cx, &format!("reply-{reply_id}"), &quoted_text, &mentions, style, Some(16.0));
            div()
                .flex_1()
                .min_w(px(0.0))
                .h(px(16.0))
                .overflow_hidden()
                .flex()
                .flex_wrap()
                .items_center()
                .text_size(px(12.0))
                .line_height(px(16.0))
                .text_color(Theme::text_muted())
                .children(words)
                .into_any_element()
        };

        // The name opens the replied-to author's profile like the web (`data-user-popover-trigger`),
        // without triggering the row's jump-to-message click.
        let name_el = div()
            .flex_none()
            .text_size(px(12.0))
            .line_height(px(16.0))
            .font(crate::theme::inter(FontWeight::SEMIBOLD))
            .text_color(Theme::text_secondary())
            .child(crate::name_style::name_without_tag(author["id"].as_i64(), name));
        let name_el = if let Some(author_id) = author["id"].as_i64() {
            name_el
                .id(ElementId::Name(format!("reply-name-{author_id}").into()))
                .cursor_pointer()
                .on_click(cx.listener(move |this, event: &gpui::ClickEvent, _, cx| {
                    cx.stop_propagation();
                    let at = event.position();
                    let anchor = gpui::Bounds { origin: at, size: gpui::size(px(0.0), px(0.0)) };
                    let is_self = this.data().is_some_and(|data| data.me.id == author_id);
                    this.open_user_popover(author_id, is_self, anchor, cx);
                }))
                .into_any_element()
        } else {
            name_el.into_any_element()
        };

        Some(
            div()
                .flex()
                .items_center()
                .gap(px(4.0))
                .min_w(px(0.0))
                .child(face)
                .child(name_el)
                .child(quoted)
                .into_any_element(),
        )
    }

    // ==================== ATTACHMENTS ====================
    /// One visual attachment (React `MediaSingle` / `MediaGridItem`). Grid frames fill their cell,
    /// while single frames use the requested dimensions. The frame opens the gallery on click, shows the
    /// GIF badge, the play badge of a video, and the download button on hover.
    fn media_frame(
        &mut self,
        att: &crate::app_api::Attachment,
        cell: Option<(f32, f32)>,
        items: &std::rc::Rc<Vec<crate::app_api::Attachment>>,
        index: usize,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let kind = media_kind(&att.content_type);
        let is_video = kind == MediaKind::Video;
        // Videos carry a thumbnail_url; fall back to the url (poster frame) for the still.
        let still_url = if is_video {
            att.thumbnail_url.as_deref().filter(|s| !s.is_empty()).unwrap_or(&att.url)
        } else {
            &att.url
        };
        let grid_cell = cell.is_some();
        let (w, h) = cell.unwrap_or((att.width.unwrap_or(0) as f32, att.height.unwrap_or(0) as f32));
        let side = if grid_cell { w.max(h) } else if is_video { VIDEO_MAX_HEIGHT } else { 400.0 } as u32;
        let picture = if grid_cell && !is_video {
            // Crop before painting: GPUI rounds the image's painted bounds, not
            // the rectangular overflow clip around an oversized Cover image.
            self.images.get_cover_playing(still_url, w.max(1.0) as u32, h.max(1.0) as u32, !is_video, cx)
        } else if kind == MediaKind::Gif && !crate::media::is_gif(still_url) {
            self.images.get_fit_animated(still_url, side, cx)
        } else {
            self.images.get_fit_playing(still_url, side, !is_video, cx)
        };
        let (w, h) = if !grid_cell {
            let decoded = picture.as_ref().map(|image| {
                let size = image.size(0);
                (size.width.0 as f32, size.height.0 as f32)
            });
            visual_preview_size(kind, w, h, decoded)
        } else {
            (w, h)
        };
        let group = SharedString::from(format!("att-{}-{index}", att.id));
        let open_items = items.clone();
        let (download_url, download_id) = (att.url.clone(), format!("att-dl-{}-{index}", att.id));
        let download_name = att.filename.clone();

        let mut frame = div()
            .id(gpui::ElementId::Name(group.clone()))
            .group(group.clone())
            .when(grid_cell, |frame| frame.absolute().inset_0())
            .when(!grid_cell, |frame| {
                let mut frame = frame.relative();
                frame.style().aspect_ratio = Some(w / h);
                frame.w_full().flex_none()
                    .debug_selector(move || if is_video { "chat-video-preview".into() } else { "chat-image-preview".into() })
            })
            .rounded(px(8.0))
            .overflow_hidden()
            .border_1()
            .border_color(Theme::border_default())
            .cursor_pointer()
            .bg(if is_video { tw::black() } else { Theme::surface_overlay() });

        frame = match picture {
            Some(picture) => frame.child(
                crate::media::picture(picture, format!("attachment-{}-{index}", att.url))
                    .when(!grid_cell || is_video, |image| image.absolute().inset_0())
                    .size_full()
                    .rounded(px(7.0))
                    .object_fit(ObjectFit::Contain),
            ),
            None => frame.child(div().absolute().inset_0().rounded(px(7.0)).bg(alpha(Theme::surface_inset(), 0.3))),
        };

        // GIF corner badge (React `GifBadge`, shown on hover).
        if kind == MediaKind::Gif {
            if let Some(gif_id) = crate::chat::gif_favorites::id_from_filename(&att.filename) {
                self.ensure_gif_favorites(cx);
                let favorite = self.message_ui.gif_favorites.rows.iter().any(|row| row.gif_id == gif_id);
                let payload = crate::rest::favorite_gifs::AddFavoriteGifPayload {
                    gif_id, gif_url: att.url.clone(), preview_url: att.thumbnail_url.clone(), title: None,
                    width: att.width, height: att.height,
                };
                frame = frame.child(
                    div().id(gpui::ElementId::Name(format!("att-favorite-{}-{index}", att.id).into()))
                        .absolute().top(px(8.0)).right(px(42.0)).p(px(4.0)).rounded(px(4.0))
                        .bg(alpha(tw::black(), 0.7)).invisible().group_hover(group.clone(), |s| s.visible())
                        .hover(|s| s.bg(alpha(tw::black(), 0.9)))
                        .child(icon(if favorite { "icons/solar-star-bold.svg" } else { "icons/solar-star-line-duotone.svg" }, 20.0, if favorite { tw::yellow_400() } else { tw::white() }))
                        .simple_tooltip_at(format!("att-favorite-tip-{}-{index}", att.id), [crate::i18n::tr(if favorite { "profileModal.removeFromFavorites" } else { "chat.addToFavorites" })], crate::ui::tooltip::Side::Top)
                        .on_click(cx.listener(move |this, _, _, cx| { cx.stop_propagation(); this.toggle_favorite_gif(payload.clone(), cx); })),
                );
            }
            frame = frame.child(
                div()
                    .absolute()
                    .top(px(8.0))
                    .left(px(8.0))
                    .px(px(8.0))
                    .py(px(4.0))
                    .rounded(px(4.0))
                    .bg(alpha(tw::black(), 0.7))
                    .invisible()
                    .group_hover(group.clone(), |style| style.visible())
                    .text_size(px(14.0))
                    .font(crate::theme::inter(FontWeight::SEMIBOLD))
                    .text_color(tw::white())
                    .child("GIF"),
            );
        }
        if is_video {
            frame = frame.child(
                div().absolute().inset_0().flex().items_center().justify_center().child(
                    div()
                        .size(px(56.0))
                        .rounded_full()
                        .bg(alpha(tw::black(), 0.55))
                        .flex()
                        .items_center()
                        .justify_center()
                        .child(icon("icons/solar-play-bold.svg", 26.0, tw::white())),
                ),
            );
        }
        // Download (React `DownloadButton`, top right, on hover).
        frame = frame.child(
            div()
                .id(gpui::ElementId::Name(download_id.into()))
                .absolute()
                .top(px(8.0))
                .right(px(8.0))
                .p(px(4.0))
                .rounded(px(4.0))
                .bg(alpha(tw::black(), 0.7))
                .when(self.chat_download_label(&download_url).is_none(), |button| button.invisible().group_hover(group, |style| style.visible()))
                .hover(|s| s.bg(alpha(tw::black(), 0.9)))
                .child(icon("icons/lucide-download.svg", 20.0, tw::white()))
                .children(self.chat_download_label(&download_url).map(|label| div().text_size(px(11.0)).text_color(tw::white()).child(label)))
                .on_click(cx.listener(move |this, _, _, cx| {
                    cx.stop_propagation();
                    this.download_chat_attachment(download_url.clone(), download_name.clone(), cx);
                })),
        );
        // a video or a GIF plays in the gallery, never in the list
        let frame = frame
            .on_click(cx.listener(move |this, _, window, cx| this.open_gallery(open_items.clone(), index, window, cx)));
        if !grid_cell {
            // Constrain width before GPUI measures the aspect ratio. Otherwise
            // a narrow room chat can reserve the height of a full-width image.
            div().flex_none().flex().items_start().w_full()
                .child(div().w(px(w)).min_w_0().flex_shrink().child(frame))
                .into_any_element()
        } else {
            frame.into_any_element()
        }
    }

    /// React `AudioPlayer.tsx`. Before playback the pill also opens the gallery.
    fn audio_attachment(
        &self,
        message: &Message,
        att: &crate::app_api::Attachment,
        items: &std::rc::Rc<Vec<crate::app_api::Attachment>>,
        index: usize,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let (open_items, play_items) = (items.clone(), items.clone());
        let audio_message = message.id.clone();
        let inline = !self.message_ui.read_only;
        let sound = self.audio_look(message, att);
        let (active, playing, failed) = (sound.active, sound.playing, sound.failed);
        let border = Theme::border_strong();
        let (bars, filled) = (sound.bars, sound.filled);
        let area = sound.area.clone();
        let seen = sound.inline.clone();
        let wave = div()
            .id(gpui::ElementId::Name(format!("audio-wave-{}", att.id).into()))
            .debug_selector(|| format!("audio-wave-{}", att.id))
            .flex_1()
            .min_w(px(0.0))
            .h(px(28.0))
            .when(active && !failed, |wave| {
                let area = area.clone();
                wave.cursor_pointer().on_click(cx.listener(move |this, event: &gpui::ClickEvent, _, cx| {
                    cx.stop_propagation();
                    let Some(bounds) = area.as_ref().and_then(|area| area.get()) else { return };
                    this.seek_message_audio((event.position().x - bounds.left()) / bounds.size.width, cx);
                }))
            })
            .child(if failed {
                div().size_full().flex().items_center().truncate().text_size(px(12.0)).text_color(Theme::text_tertiary())
                    .child(format!("{} · {}", crate::i18n::tr("chat.interaction.error"), crate::i18n::tr("conversation.retry")))
                    .into_any_element()
            } else {
                gpui::canvas(
                    |_, _, _| (),
                    move |bounds, _, window, _| {
                        use gpui::{point, size, Bounds};
                        if let Some(area) = &area {
                            area.set(Some(bounds));
                        }
                        let clip = window.content_mask().bounds;
                        if let Some(seen) = seen.as_ref().filter(|_| {
                            super::message_tools::waveform_visible(bounds, clip)
                        }) {
                            seen.set(true);
                        }
                        let (idle, accent) = (gpui::rgba(0x94a3b84d), Theme::accent_primary());
                        let (width, height) = (f32::from(bounds.size.width), f32::from(bounds.size.height));
                        let count = bars.len() as f32;
                        let bar_width = (width / count - 2.0).max(2.0);
                        let gap = (width - bar_width * count) / (count - 1.0);
                        let radius = (bar_width / 2.0).min(1.5);
                        for (at, level) in bars.iter().enumerate() {
                            let bar_height = (level * height * 0.85).max(3.0);
                            let left = at as f32 * (bar_width + gap);
                            let top = (height - bar_height) / 2.0;
                            window.paint_quad(
                                gpui::fill(
                                    Bounds::new(
                                        point(bounds.origin.x + px(left), bounds.origin.y + px(top)),
                                        size(px(bar_width), px(bar_height)),
                                    ),
                                    if at < filled { accent } else { idle },
                                )
                                .corner_radii(px(radius)),
                            );
                        }
                    },
                )
                .size_full()
                .into_any_element()
            });
        let glyph = if failed {
            icon("icons/lucide-refresh-cw.svg", 16.0, Theme::on_accent_button())
        } else if playing {
            icon("icons/solar-pause-bold-duotone.svg", 16.0, Theme::on_accent_button())
        } else {
            icon("icons/solar-play-bold.svg", 16.0, Theme::on_accent_button())
        };
        div()
            .id(gpui::ElementId::Name(format!("audio-{}", att.id).into()))
            .when(active, |pill| pill.debug_selector(|| "audio-inline".to_owned()))
            .relative()
            // only the play button scales down on press (React: `active:scale-95` on the button), not the pill
            .press_scale(false)
            .when(!active, |pill| {
                pill.cursor_pointer().on_click(
                    cx.listener(move |this, _, window, cx| this.open_gallery(open_items.clone(), index, window, cx)),
                )
            })
            .mt(px(4.0))
            .w(px(360.0))
            .max_w_full()
            .h(px(58.0))
            .px(px(12.0))
            .flex()
            .items_center()
            .gap(px(10.0))
            .rounded_full()
            .border_1()
            .border_color(gpui::Rgba { a: border.a * 0.45, ..border })
            .bg(Theme::surface_raised())
            .child(
                div()
                    .id(gpui::ElementId::Name(format!("audio-play-{}", att.id).into()))
                    .debug_selector(|| format!("audio-play-{}", att.id))
                    .size(px(36.0))
                    .flex_none()
                    .rounded_full()
                    .bg(Theme::accent_primary())
                    .hover(|style| style.bg(alpha(Theme::accent_primary(), 0.85)))
                    .flex()
                    .items_center()
                    .justify_center()
                    .cursor_pointer()
                    .press_scale(true)
                    .on_click(cx.listener(move |this, _, window, cx| {
                        cx.stop_propagation();
                        if inline {
                            if let Some(file) = play_items.get(index) {
                                this.play_message_audio(&audio_message, file, Some(window), cx);
                            }
                        } else {
                            this.open_gallery(play_items.clone(), index, window, cx);
                        }
                    }))
                    .child(div().when(!playing && !failed, |mark| mark.ml(px(2.0))).child(glyph)),
            )
            .child(wave)
            .child(
                div()
                    .flex_none()
                    .min_w(px(32.0))
                    .flex()
                    .justify_end()
                    .text_size(px(12.0))
                    .font(crate::theme::tabular(crate::theme::inter(FontWeight::NORMAL)))
                    .text_color(Theme::text_tertiary())
                    .when(!failed, |time| time.child(sound.remaining)),
            )
            .into_any_element()
    }

    /// A non-media file attachment card (React `FileAttachment`): coloured extension chip,
    /// filename and size.
    fn file_attachment(
        &self,
        att: &crate::app_api::Attachment,
        items: &std::rc::Rc<Vec<crate::app_api::Attachment>>,
        index: usize,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let open_items = items.clone();
        let download_url = att.url.clone();
        let download_name = crate::download::display_name(&att.filename);
        let ext: String = download_name
            .rsplit_once('.')
            .map(|(_, e)| e.to_uppercase())
            .unwrap_or_default();
        div()
            .id(gpui::ElementId::Name(format!("file-{}-{index}", att.id).into()))
            .cursor_pointer()
            .hover(|s| s.bg(alpha(Theme::surface_raised(), 0.8)))
            .on_click(cx.listener(move |this, _, window, cx| this.open_gallery(open_items.clone(), index, window, cx)))
            .mt(px(4.0))
            .min_w(px(200.0))
            .max_w(px(400.0))
            .px(px(14.0))
            .py(px(12.0))
            .flex()
            .items_center()
            .gap(px(12.0))
            .rounded(px(8.0))
            .border_1()
            .border_color(Theme::border_default())
            .bg(Theme::surface_raised())
            .child(
                div()
                    .size(px(40.0))
                    .flex_none()
                    .rounded(px(8.0))
                    .bg(alpha(tw::blue_500(), 0.15))
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(if ext.is_empty() {
                        icon("icons/solar-file-text-bold-duotone.svg", 20.0, tw::blue_400()).into_any_element()
                    } else {
                        div()
                            .text_size(px(11.0))
                            .font(crate::theme::inter(FontWeight::BOLD))
                            .text_color(tw::blue_400())
                            .child(SharedString::from(ext.chars().take(4).collect::<String>()))
                            .into_any_element()
                    }),
            )
            .child(
                div()
                    .flex_1()
                    .min_w(px(0.0))
                    .flex()
                    .flex_col()
                    .gap(px(2.0))
                    .child(
                        div()
                            .text_size(px(13.0))
                            .font(crate::theme::inter(FontWeight::MEDIUM))
                            .text_color(Theme::text_secondary())
                            .truncate()
                            .child(SharedString::from(download_name.clone())),
                    )
                    .child(
                        div()
                            .text_size(px(11.0))
                            .text_color(Theme::text_tertiary())
                            .child(SharedString::from(size_text(att.size.max(0) as u64))),
                    ),
            )
            .child(
                div()
                    .id(gpui::ElementId::Name(format!("file-dl-{}-{index}", att.id).into()))
                    .p(px(6.0))
                    .rounded(px(8.0))
                    .cursor_pointer()
                    .hover(|s| s.bg(Theme::border_default()))
                    .child(icon("icons/lucide-download.svg", 20.0, Theme::text_tertiary()))
                    .children(self.chat_download_label(&download_url).map(|label| div().text_size(px(11.0)).text_color(Theme::text_muted()).child(label)))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        cx.stop_propagation();
                        this.download_chat_attachment(download_url.clone(), download_name.clone(), cx);
                    })),
            )
            .into_any_element()
    }

    /// Render a message's attachments (React `AttachmentGrid`): a single one on its own, two
    /// visuals as two squares, three or more as the 3:2 grid with the "+N" overlay, files and audio
    /// below. The grid is `min(45vw, 100%)` wide. SuppressAttachments flag (bit 32768) hides all.
    fn attachments_block(&mut self, message: &Message, cx: &mut Context<Self>) -> Option<AnyElement> {
        if (message.flags & 32768) != 0 {
            return None;
        }
        // The gallery pages through every attachment of the message, in the message's order.
        let attachments = if message.attachments.is_empty() {
            message.forwarded_from.as_ref()
                .and_then(|forward| forward.get("attachments"))
                .and_then(|attachments| serde_json::from_value(attachments.clone()).ok())
                .unwrap_or_default()
        } else {
            message.attachments.clone()
        };
        if attachments.is_empty() {
            return None;
        }
        let items = std::rc::Rc::new(attachments);
        let visuals: Vec<(usize, &crate::app_api::Attachment)> = items
            .iter()
            .enumerate()
            .filter(|(_, a)| is_visual_media(&a.content_type) && !a.url.is_empty())
            .collect();
        let others: Vec<(usize, &crate::app_api::Attachment)> =
            items.iter().enumerate().filter(|(_, a)| !is_visual_media(&a.content_type)).collect();

        // GRID_WIDTH_CLASS `w-[min(45vw,100%)]`, GRID_3_HEIGHT_CLASS `h-[min(30vw,420px)]`
        let grid_w = self.viewport_w * 0.45;
        let grid_h = (self.viewport_w * 0.30).min(420.0);

        let mut block = div()
            .debug_selector({ let id = message.id.clone(); move || format!("message-attachments-{id}") })
            .mt(px(4.0))
            .flex_none()
            .min_w_0()
            .max_w_full()
            .when(items.len() > 1, |block| block.w(px(grid_w)))
            .flex()
            .flex_col()
            .gap(px(4.0));
        match visuals.len() {
            0 => {}
            1 => {
                let (index, att) = visuals[0];
                block = block.child(self.media_frame(att, None, &items, index, cx));
            }
            2 => {
                let cell = (grid_w - 4.0) / 2.0;
                let mut row = div()
                    .debug_selector({ let id = message.id.clone(); move || format!("message-attachments-grid-2-{id}") })
                    .flex()
                    .flex_none()
                    .items_start()
                    .gap(px(4.0))
                    .w(px(grid_w))
                    .h(px(cell))
                    .max_w_full();
                for (index, att) in &visuals {
                    let tile = div()
                        .debug_selector({ let id = message.id.clone(); move || format!("message-attachment-tile-{id}-{index}") })
                        .relative()
                        .flex_1()
                        .min_w_0()
                        .min_h_0()
                        .h(px(cell))
                        .rounded(px(8.0))
                        .overflow_hidden();
                    row = row.child(tile.child(self.media_frame(att, Some((cell, cell)), &items, *index, cx)));
                }
                block = block.child(row);
            }
            total => {
                // columns 3fr : 2fr, the first picture spans both rows, the last cell carries "+N"
                let inner = grid_w - 4.0;
                let (left_w, right_w) = (inner * 3.0 / 5.0, inner * 2.0 / 5.0);
                let cell_h = (grid_h - 4.0) / 2.0;
                let remaining = total.saturating_sub(3);
                let mut big = div().relative().flex_1().min_w_0();
                big.style().flex_grow = Some(3.0);
                let big = big.child(self.media_frame(visuals[0].1, Some((left_w, grid_h)), &items, visuals[0].0, cx));
                let mut col = div().flex().flex_col().gap(px(4.0)).flex_1().min_w_0();
                col.style().flex_grow = Some(2.0);
                for (position, (index, att)) in visuals.iter().enumerate().take(3).skip(1) {
                    let frame = self.media_frame(att, Some((right_w, cell_h)), &items, *index, cx);
                    let cell = div().relative().flex_1().min_h_0().child(frame)
                        .when(position == 2 && remaining > 0, |cell| cell.child(
                            div()
                                .absolute()
                                .inset_0()
                                .flex()
                                .items_center()
                                .justify_center()
                                .rounded(px(8.0))
                                .bg(alpha(tw::black(), 0.6))
                                .child(
                                    div()
                                        .text_size(px(24.0))
                                        .font(crate::theme::inter(FontWeight::BOLD))
                                        .text_color(tw::white())
                                        .child(SharedString::from(format!("+{remaining}"))),
                                ),
                        ));
                    col = col.child(cell);
                }
                block = block.child(div().flex().flex_none().gap(px(4.0)).w(px(grid_w)).max_w_full().h(px(grid_h)).overflow_hidden().rounded(px(8.0)).child(big).child(col));
            }
        }

        // Audio + file cards.
        for (index, att) in others {
            match media_kind(&att.content_type) {
                MediaKind::Audio => block = block.child(self.audio_attachment(message, att, &items, index, cx)),
                _ => block = block.child(self.file_attachment(att, &items, index, cx)),
            }
        }

        Some(block.into_any_element())
    }

    // ==================== EMBED ====================
    /// Render one rich embed (React `MessageEmbed.tsx`): a left accent stripe, then a card with an
    /// optional author row, title, description, inline-ish fields, and image; a square thumbnail on
    /// the right; and a footer strip. Colors/data come from the raw embed JSON.
    pub(super) fn embed_card(&mut self, embed: &serde_json::Value, key: &str, search_preview: bool, cx: &mut Context<Self>) -> AnyElement {
        let accent = embed_accent(embed["color"].as_i64());
        let title = embed["title"].as_str().filter(|s| !s.is_empty());
        let description = embed["description"].as_str().filter(|s| !s.is_empty());
        let author_name = embed["author"]["name"].as_str().filter(|s| !s.is_empty());
        let author_icon = embed["author"]["icon_url"].as_str().filter(|s| !s.is_empty());
        let image_url = embed["image"]["url"].as_str().filter(|s| !s.is_empty());
        let thumb_url = embed["thumbnail"]["url"].as_str().filter(|s| !s.is_empty());
        let image_attachment = image_url.and_then(|url| crate::gallery::embed_media_attachment(url, ""));
        let thumb_attachment = thumb_url.and_then(|url| crate::gallery::embed_media_attachment(url, ""));
        let thumb_index = usize::from(image_attachment.is_some());
        let gallery = std::rc::Rc::new(image_attachment.into_iter().chain(thumb_attachment).collect::<Vec<_>>());
        let footer_text = embed["footer"]["text"].as_str().filter(|s| !s.is_empty());
        let footer_icon = embed["footer"]["icon_url"].as_str().filter(|s| !s.is_empty());
        let target = embed["url"].as_str().filter(|url| {
            reqwest::Url::parse(url).is_ok_and(|url| matches!(url.scheme(), "http" | "https") && url.host_str().is_some())
        }).map(str::to_owned);

        // Main card inner column.
        let mut col = div().flex_1().min_w(px(0.0)).flex().flex_col().gap(px(8.0));

        if let Some(name) = author_name {
            let mut row = div().w_full().min_w_0().flex_none().flex().items_center().gap(px(8.0));
            if let Some(url) = author_icon {
                row = row.child(div().size(px(20.0)).flex_none().rounded_full()
                    .children(self.images.get(url, 20, cx).map(|picture| {
                        crate::media::picture(picture, format!("embed-author-{name}"))
                            .size_full().rounded_full().object_fit(ObjectFit::Cover)
                    })));
            }
            row = row.child(
                div()
                    .flex_1().min_w_0().whitespace_normal()
                    .text_size(px(12.0))
                    .font(crate::theme::inter(FontWeight::MEDIUM))
                    .text_color(Theme::text_secondary())
                    .child(SharedString::from(name.to_string())),
            );
            col = col.child(row);
        }

        if let Some(title) = title {
            let label = div()
                .w_full().min_w_0().whitespace_normal()
                .text_size(px(14.0))
                .font(crate::theme::inter(FontWeight::SEMIBOLD))
                .text_color(if target.is_some() {
                    Theme::text_link()
                } else {
                    Theme::text_primary()
                })
                .child(SharedString::from(title.to_string()));
            col = if let Some(url) = target.filter(|_| !search_preview) {
                col.child(
                    div()
                        .id(ElementId::Name(SharedString::from(format!("chat-embed-title-{url}"))))
                        .cursor_pointer()
                        .hover(|style| style.underline())
                        .on_click(move |_, _, cx| {
                            cx.stop_propagation();
                            cx.open_url(&url);
                        })
                        .child(label),
                )
            } else {
                col.child(label)
            };
        }

        if let Some(desc) = description {
            col = col.child(
                div()
                    .w_full().min_w_0().flex_none().whitespace_normal()
                    .text_size(px(13.0))
                    .text_color(Theme::text_tertiary())
                    .child(SharedString::from(desc.to_string())),
            );
        }

        // Fields (React renders a responsive grid; a vertical stack reads the same here).
        if let Some(fields) = embed["fields"].as_array() {
            let mut grid = div().w_full().min_w_0().flex_none().flex().flex_col().gap(px(6.0)).pt(px(2.0));
            for field in fields {
                let (Some(name), Some(value)) = (field["name"].as_str(), field["value"].as_str()) else {
                    continue;
                };
                grid = grid.child(
                    div()
                        .w_full().min_w_0().flex_none()
                        .flex()
                        .flex_col()
                        .gap(px(2.0))
                        .child(
                            div()
                                .text_size(px(11.0))
                                .font(crate::theme::inter(FontWeight::SEMIBOLD))
                                .text_color(Theme::text_muted())
                                .child(SharedString::from(name.to_string())),
                        )
                        .child(
                            div()
                                .text_size(px(13.0))
                                .text_color(Theme::text_secondary())
                                .child(SharedString::from(value.to_string())),
                        ),
                );
            }
            col = col.child(grid);
        }

        if let Some(url) = image_url.filter(|_| thumb_index == 1) {
            let picture = self.images.get_fit_playing(url, 400, true, cx);
            let dimensions = picture.as_ref().map(|image| { let s = image.size(0); (s.width.0 as f32, s.height.0 as f32) });
            let ratio = embed_image_ratio(&embed["image"], dimensions);
            let items = gallery.clone();
            let max_height = if search_preview { 100.0 } else { 256.0 };
            let mut frame = div().id(SharedString::from(format!("{key}-image"))).relative().flex_none().w(px(400.0_f32.min(max_height * ratio))).mt(px(2.0))
                .max_w_full().max_h(px(max_height))
                .rounded(px(6.0)).overflow_hidden().bg(Theme::surface_inset())
                .debug_selector({ let key = key.to_owned(); move || format!("{key}-image") })
                .when(!search_preview, |frame| frame.cursor_pointer().on_click(cx.listener(move |this, _, window, cx| {
                    cx.stop_propagation();
                    this.open_gallery(items.clone(), 0, window, cx);
                })));
            frame.style().aspect_ratio = Some(ratio);
            col = col.child(frame.children(picture.map(|picture| {
                crate::media::picture(picture, format!("embed-image-{url}"))
                    .absolute().inset_0().size_full().object_fit(ObjectFit::Contain)
            })));
        }

        // Card body: column + optional right thumbnail.
        let mut body = div().min_w_0().p(px(12.0)).flex().gap(px(12.0)).child(col);
        if let Some(url) = thumb_url.filter(|_| gallery.len() > thumb_index) {
            body = body.child(div().id(SharedString::from(format!("{key}-thumbnail"))).size(px(64.0)).flex_none().rounded(px(6.0))
                .debug_selector({ let key = key.to_owned(); move || format!("{key}-thumbnail") })
                .when(!search_preview, |frame| frame.cursor_pointer().on_click(cx.listener(move |this, _, window, cx| {
                    cx.stop_propagation();
                    this.open_gallery(gallery.clone(), thumb_index, window, cx);
                })))
                .children(self.images.get_playing(url, 64, true, cx).map(|picture| {
                    crate::media::picture(picture, format!("embed-thumb-{url}"))
                        .size_full().rounded(px(6.0)).object_fit(ObjectFit::Cover)
                })));
        }

        let card = div()
            .flex_none().min_w_0()
            .rounded(px(8.0))
            .overflow_hidden()
            .border_1()
            .border_color(Theme::border_default())
            .bg(Theme::surface_raised())
            .child(body);

        // Footer strip (React: footer text / timestamp below the card).
        let timestamp = ["timestamp", "created_at"].into_iter()
            .filter_map(|field| crate::app_api::de_opt_timestamp(&embed[field]).ok().flatten())
            .find_map(|value| chrono::DateTime::parse_from_rfc3339(&value).ok())
            .map(|value| crate::dates::date_time(&value.with_timezone(&chrono::Local), crate::dates::DateStyle::Short));
        let mut stack = div().min_w_0().flex().flex_col().gap(px(6.0)).child(card);
        if footer_text.is_some() || timestamp.is_some() {
            let mut footer = div()
                .flex_none().min_w_0()
                .debug_selector({ let key = key.to_owned(); move || format!("{key}-footer") })
                .px(px(10.0))
                .py(px(6.0))
                .flex()
                .items_center()
                .gap(px(6.0))
                .rounded(px(6.0))
                .border_1()
                .border_color(Theme::border_default())
                .bg(alpha(Theme::surface_raised(), 0.8));
            if let Some(url) = footer_icon {
                footer = footer.child(div().size(px(14.0)).flex_none().rounded_full()
                    .children(self.images.get(url, 14, cx).map(|picture| {
                        crate::media::picture(picture, "embed-footer-icon")
                            .size_full().rounded_full().object_fit(ObjectFit::Cover)
                    })));
            }
            let label = match (footer_text, timestamp) {
                (Some(text), Some(time)) => format!("{text} • {time}"),
                (Some(text), None) => text.to_owned(),
                (None, time) => time.unwrap_or_default(),
            };
            footer = footer.child(
                div()
                    .flex_1().min_w_0().whitespace_normal()
                    .text_size(px(11.0))
                    .text_color(Theme::text_muted())
                    .child(SharedString::from(label)),
            );
            stack = stack.child(footer);
        }

        // Left accent stripe + stack.
        div()
            .min_w_0().flex_none().flex().flex_col().whitespace_normal().pl(px(12.0))
            .relative()
            .mt(px(6.0))
            .child(
                div()
                    .absolute()
                    .left(px(0.0))
                    .top(px(0.0))
                    .bottom(px(0.0))
                    .w(px(4.0))
                    .rounded_full()
                    .bg(accent),
            )
            .child(stack)
            .into_any_element()
    }

    /// Render all embeds of a message (React: hidden when SuppressEmbeds flag bit 4 is set).
    fn embeds_block(&mut self, message: &Message, cx: &mut Context<Self>) -> Option<AnyElement> {
        if (message.flags & 4) != 0 {
            return None;
        }
        let list = message.embeds.as_array().filter(|embeds| !embeds.is_empty())
            .or_else(|| message.forwarded_from.as_ref()?.get("embeds")?.as_array().filter(|embeds| !embeds.is_empty()))?;
        let mut block = div().min_w_0().flex_none().flex().flex_col().gap(px(4.0));
        let can_suppress = !self.message_ui.read_only && self.open_scope().is_some_and(|(guild, _)| guild.is_some()) && (self.message_own(message) || self.message_can_pin());
        for (index, embed) in list.iter().enumerate() {
            let group = SharedString::from(format!("embed-{}-{index}", message.id));
            let card = self.embed_card(embed, &format!("message-embed-{}-{index}", message.id), false, cx);
            let target = message.clone();
            block = block.child(div().id(group.clone()).group(group.clone()).relative().max_w(px(432.0)).min_w_0().flex_none().flex().flex_col().child(card)
                .when(can_suppress, |row| row.child(div().id("suppress-embed").absolute().top(px(8.0)).right(px(4.0)).size(px(20.0))
                    .flex().items_center().justify_center().rounded_full().bg(Theme::surface_overlay()).cursor_pointer().invisible().group_hover(group, |style| style.visible())
                    .child(icon("icons/lucide-x.svg", 14.0, Theme::text_tertiary()))
                    .simple_tooltip(format!("suppress-{}-{index}", message.id), crate::i18n::tr("chat.message.hidePreview"))
                    .on_click(cx.listener(move |this, _, _, cx| { cx.stop_propagation(); this.suppress_message_preview(&target, cx); })))));
        }
        Some(block.into_any_element())
    }

    // ==================== FORWARD ====================
    /// A "forwarded" header strip (React forwarded-message label): an arrow + "Forwarded" caption
    /// shown above the message body when `forwarded_from` is present.
    fn forward_header() -> AnyElement {
        div()
            .mb(px(2.0))
            .flex()
            .items_center()
            .gap(px(4.0))
            .text_size(px(11.0))
            .font(crate::theme::inter(FontWeight::MEDIUM))
            .text_color(Theme::text_muted())
            .child(icon("icons/lucide-arrow-up-right.svg", 12.0, Theme::text_muted()))
            .child(SharedString::from(crate::i18n::tr("chat.forwardedFrom").to_string()))
            .into_any_element()
    }

    fn announcement_copy_icon(key: &str) -> AnyElement {
        div().id(SharedString::from(format!("{key}-copy"))).flex_none().debug_selector(|| format!("{key}-copy")).size(px(18.))
            .simple_tooltip(format!("{key}-copy-tip"), crate::i18n::tr("announcement.copyBadgeHint"))
            .child(icon(crate::server::channel_type_icon("announcement"), 18., tw::orange_400()))
            .into_any_element()
    }

    /// A small uppercase identity badge next to the author name (React BOT/HOOK pill): bold label
    /// in `fg` on a faint `bg` chip.
    fn message_badge(label: &'static str, fg: gpui::Rgba, bg: gpui::Rgba) -> AnyElement {
        div()
            .flex_none()
            .px(px(4.0))
            .rounded(px(3.0))
            .bg(bg)
            .text_size(px(10.0))
            .when(matches!(label, "BOT" | "HOOK"), |badge| {
                badge.line_height(px(19.0)).debug_selector(|| format!("message-badge-{label}"))
            })
            .font(crate::theme::inter(FontWeight::BOLD))
            .text_color(fg)
            .child(label)
            .into_any_element()
    }

    pub(crate) fn message_preview_body(&mut self, message: &Message, cx: &mut Context<Self>) -> AnyElement {
        if super::message_policy::system_message(message) {
            self.system_message_row(message, false, cx)
        } else {
            self.message_body_parts(message, None, false, 22.0, None, None, cx).0.into_any_element()
        }
    }

    /// The body of a notification card: the text with its markdown, and a word for each
    /// attachment, GIF or poll instead of the thing itself.
    pub(crate) fn notification_preview_body(&mut self, message: &Message, cx: &mut Context<Self>) -> AnyElement {
        if super::conversation_tools::is_private(message) { return div().child(crate::i18n::tr("conversation.photo")).into_any_element(); }
        if super::message_policy::system_message(message) {
            return self.system_message_row(message, false, cx);
        }
        let content = message.content.trim();
        let mentions: Mentions = text::mentions_of(&message.mentions);
        let labels = notification_labels(message);
        let shown = if is_tenor_gif_url(content) { "" } else { content };
        let base = text::Style { size: 13.0, flat_headers: true, ..text::Style::body() };
        let words = text::render_with(self, cx, &format!("notification:{}", message.id), shown, &mentions, base);
        div().flex().flex_col().min_w_0().w_full().text_size(px(13.0)).line_height(px(18.0))
            .when(!words.is_empty(), |body| body.child(
                div().w_full().flex().flex_wrap().items_center()
                    .debug_selector({ let id = message.id.clone(); move || format!("notification-text-{id}") })
                    .children(words),
            ))
            .when(!labels.is_empty(), |body| body.child(div().text_color(Theme::text_tertiary()).child(labels)))
            .into_any_element()
    }

    /// Everything under the author line: the text, attachments, embeds, poll, components, expiry notice and the
    /// reactions. The chat rows and the inbox previews (React `MessageItemLite` `contentOnly`) share it.
    pub(crate) fn message_body(&mut self, message: &Message, cx: &mut Context<Self>) -> gpui::Div {
        self.message_body_parts(message, None, false, MESSAGE_LINE_HEIGHT, None, None, cx).0
    }

    /// [`Self::message_body`], with the reaction chips handed back separately when `split_reactions` is set (the compact
    /// layout draws them as their own row under the message).
    fn message_body_parts(
        &mut self, message: &Message, photo: Option<AnyElement>, split_reactions: bool, line_height: f32,
        mut grouped_receipt: Option<AnyElement>, menu_message: Option<std::rc::Rc<Message>>, cx: &mut Context<Self>,
    ) -> (gpui::Div, Option<gpui::Div>) {
        if super::conversation_tools::is_private(message) && photo.is_none() {
            return (div().child(crate::i18n::tr("conversation.photo")), None);
        }
        // The text of a one-time photo is only a fallback for clients that cannot show one.
        let bare;
        let message = if photo.is_some() {
            bare = Message {
                content: String::new(),
                attachments: Vec::new(),
                sticker_items: Vec::new(),
                embeds: serde_json::Value::Null,
                components: None,
                poll: None,
                forwarded_from: None,
                ..message.clone()
            };
            &bare
        } else {
            message
        };
        let mut reaction_row = None;
        // Keep natural vertical height inside column layouts; grouped/compact rows apply `flex_1`
        // only when laying out horizontally.
        let mut body = message_body_column(message).children(photo);
        if message.flags & super::announcement::SOURCE_DELETED != 0 {
            return (body.child(div().text_size(px(14.)).italic().text_color(Theme::text_muted()).child(crate::i18n::tr("announcement.sourceDeleted"))), None);
        }
        // Forwarded-from header (React forwarded-message label), above the content.
        if message.forwarded_from.as_ref().is_some_and(|f| !f.is_null()) {
            body = body.child(Self::forward_header());
        }

        body = body.children(self.message_stickers(message, cx));
        let attachments = self.attachments_block(message, cx);
        let has_attachments = attachments.is_some();
        body = body.children(attachments);

        // Legacy GIF: the whole content is just a Tenor URL — render it as a GIF, not a link.
        let legacy_gif = is_tenor_gif_url(message.content.trim());
        let invite = self.message_invite_card(message, cx);
        let edited = (!message.content.is_empty() && message.edited_at.is_some()).then(|| {
            div()
                .debug_selector(|| "message-edited-label".into())
                .text_size(px(11.0))
                .text_color(Theme::text_tertiary())
                .child(crate::i18n::tr("chat.message.edited"))
        });
        if let Some(invite) = invite {
            body = body.child(invite);
        } else if legacy_gif {
            let source = message.content.trim();
            let video = reqwest::Url::parse(source).is_ok_and(|url| url.path().to_ascii_lowercase().ends_with(".mp4"));
            if video {
                let attachment = crate::app_api::Attachment {
                    id: format!("legacy-gif-{}", message.id),
                    url: source.to_owned(),
                    content_type: "video/mp4".to_owned(),
                    ..Default::default()
                };
                let items = std::rc::Rc::new(vec![attachment.clone()]);
                body = body.child(self.media_frame(&attachment, None, &items, 0, cx));
            } else if let Some(picture) = self.images.get_fit_playing(source, 300, true, cx) {
                body = body.child(
                    div()
                        .mt(px(4.0))
                        .max_w(px(360.0))
                        .max_h(px(360.0))
                        .rounded(px(8.0))
                        .overflow_hidden()
                        .child(
                            crate::media::picture(picture, format!("gif-content-{}", message.id))
                                .max_w(px(360.0))
                                .max_h(px(360.0))
                                .object_fit(ObjectFit::Contain),
                        ),
                );
            }
            body = body.children(edited);
        } else {
            let mentions: Mentions = text::mentions_of(&message.mentions);
            // Edited text uses inline spans so the marker can follow the last word on a wrapped line.
            // `render` has a one-element fast path for plain text (a full-width block that cannot share a line with the
            // compact name): with a lead name the text is flowed word by word like an edited one
            let wrap_plain = edited.is_none() && self.message_ui.compact_lead.is_none() && grouped_receipt.is_none();
            let words = text::render_message(self, cx, message, &mentions, wrap_plain, menu_message);
            if !words.is_empty() || edited.is_some() {
                let lead = self.message_ui.compact_lead.take();
                body = body.child(
                    div().w_full().flex().flex_wrap().items_center().line_height(px(line_height))
                        // Reserve room for the checks so they cannot wrap onto a line of their own.
                        .when(grouped_receipt.is_some(), |text| text.pr(px(20.0)))
                        .when(has_attachments, |text| text.mt(px(4.0)))
                        .children(lead.map(|name| div().flex_none().mr(px(6.0)).child(name)))
                        .children(words)
                        .children(edited.map(|label| label.ml(px(8.0)).flex_none().whitespace_nowrap()))
                        .children(grouped_receipt.take().map(|checks| {
                            div().flex_none().ml(px(4.0)).mr(px(-20.0)).child(checks)
                        })),
                );
            }
        }

        // Embeds and polls follow the message text.
        if let Some(block) = self.embeds_block(message, cx) {
            body = body.child(block);
        }
        if let Some(poll) = message.poll.as_ref().filter(|poll| !poll.is_null()) {
            body = body.child(self.poll_card(message, poll, cx));
        }
        if let Some(components) = self.message_components(message, cx) { body = body.child(components); }

        if let Some(checks) = grouped_receipt {
            // A media-only follow-up has no text line. Place the checks beside the media.
            body = div().flex().flex_col().min_w_0().child(
                div().flex().items_end().gap(px(6.0))
                    .child(div().min_w_0().child(body))
                    .child(checks),
            );
        }

        // Ephemeral / expiry notice (React `MessageExpiryNotice`): a small clock + relative label
        // for a self-destructing message.
        if let Some(expires) = message.expires_at.as_deref().filter(|s| !s.is_empty()) {
            if let Some(label) = expiry_label(expires) {
                body = body.child(
                    div().id(SharedString::from(format!("message-expiry-{}", message.id)))
                        .mt(px(4.0))
                        .flex()
                        .items_center()
                        .gap(px(4.0))
                        .text_size(px(11.0))
                        .text_color(Theme::text_muted())
                        .child(icon(crate::ui::action_icons::DURATION, 12.0, Theme::text_muted()))
                        .child(SharedString::from(label))
                        .when_some(super::expiry::expiry_tooltip(expires), |notice, tip| notice.simple_tooltip(format!("expiry-tip-{}", message.id), tip)),
                );
            }
        }

        // Reactions
        if !message.reactions.is_empty() {
            let mut chips = div().mt(px(6.0)).flex().flex_wrap().gap(px(4.0));
            for (position, reaction) in message.reactions.iter().enumerate() {
                let (message_id, sent, mine) = (message.id.clone(), reaction.emoji.clone(), reaction.me);
                let url = reaction_url(&reaction.emoji);
                let picture = url.as_deref().and_then(|url| self.images.get_playing(url, 19, crate::media::is_gif(url), cx));
                let chip_key = format!("reaction-chip-{}-{position}", message.id);
                chips = chips.child(
                    div()
                        .id(gpui::ElementId::Name(SharedString::from(format!(
                            "reaction-{}-{}",
                            message.id, reaction.emoji
                        ))))
                        .relative()
                        .h(px(32.0))
                        .px(px(10.0))
                        .flex()
                        .items_center()
                        .gap(px(8.0))
                        .rounded(px(10.0))
                        .border_1()
                        .border_color(if mine {
                            mix(Theme::border_default(), Theme::accent_primary(), 0.28)
                        } else {
                            Theme::border_default()
                        })
                        .bg(if mine {
                            mix(Theme::surface_raised(), Theme::accent_primary(), 0.10)
                        } else {
                            Theme::surface_raised()
                        })
                        .cursor_pointer()
                        .hover(move |style| style.bg(if mine {
                            mix(Theme::interactive_hover(), Theme::accent_primary(), 0.14)
                        } else {
                            Theme::interactive_hover()
                        }))
                        .text_size(px(14.0))
                        .text_color(if mine {
                            Theme::text_primary()
                        } else {
                            Theme::text_secondary()
                        })
                        .child(match picture {
                            Some(picture) => crate::media::picture(picture,format!("reaction-{}-{position}",message.id))
                                .size(px(19.0))
                                .object_fit(ObjectFit::Contain)
                                .into_any_element(),
                            None => div()
                                .size(px(19.0)).text_size(px(16.0))
                                .child(SharedString::from(if url.is_none() {
                                    reaction.emoji.clone()
                                } else {
                                    String::new()
                                }))
                                .into_any_element(),
                        })
                        // `text-sm font-medium tabular-nums`
                        .child(div().font(crate::theme::tabular(crate::theme::inter(FontWeight::MEDIUM))).child(SharedString::from(reaction.count.to_string())))
                        .child(crate::ui::anchor::surface_probe(chip_key.clone()))
                        .on_hover({
                            let (hover_message, hover_emoji, hover_count) = (message.id.clone(), reaction.emoji.clone(), reaction.count as i64);
                            cx.listener(move |this, over: &bool, window, cx| {
                                // Centre the popup on the chip, independent of the entry point.
                                let at = match crate::ui::anchor::bounds(&chip_key) {
                                    Some(chip) => gpui::point(chip.center().x - px(128.0), chip.top()),
                                    None => {
                                        let pointer = window.mouse_position();
                                        gpui::point(pointer.x - px(128.0), pointer.y - px(18.0))
                                    }
                                };
                                let target = crate::reaction_hover::ReactionHover {
                                    window: window.window_handle().window_id(),
                                    message_id: hover_message.clone(),
                                    emoji: hover_emoji.clone(),
                                    count: hover_count,
                                    at,
                                };
                                this.reaction_hover_changed(*over, false, target, cx);
                            })
                        })
                        // Left-click toggles the reaction (React behaviour). The reaction-detail
                        // dialog is NOT opened from the chip; it opens from the hover popup instead
                        // (see reaction_hover.rs — clicking the popup card opens the dialog).
                        .when(!self.message_ui.read_only && self.message_channel_permission(super::message_actions::ADD_REACTIONS), |chip| chip.on_click(cx.listener(move |this, _, _, cx| {
                            this.toggle_reaction(message_id.clone(), sent.clone(), mine, cx)
                        }))),
                );
            }
            if split_reactions {
                reaction_row = Some(chips);
            } else {
                body = body.child(chips);
            }
        }
        (body, reaction_row)
    }

    // ==================== MESSAGE ROW (with hover actions) ====================
    fn command_header(&mut self, message: &Message, compact: bool, cx: &mut Context<Self>) -> Option<AnyElement> {
        message.interaction_metadata.as_ref().and_then(|meta| {
            if crate::wire::uint(&meta["type"]) != Some(2) { return None; }
            let user = &meta["user"];
            let name = user["display_name"].as_str().filter(|s| !s.is_empty()).or_else(|| user["username"].as_str())?;
            let id = crate::wire::id(&meta["command_id"])?;
            let command = meta["name"].as_str()?.to_owned();
            let (before, after) = crate::i18n::tr("chat.message.usedCommand").split_once("{command}")?;
            let avatar = user["avatar_url"].as_str().filter(|url| !url.is_empty())
                .and_then(|url| self.images.get(url, 16, cx))
                .map(|picture| crate::media::picture(picture, format!("command-avatar-{}", message.id))
                    .size(px(16.0)).flex_none().rounded_full().object_fit(ObjectFit::Cover));
            Some(div().debug_selector(|| "slash-attribution".into()).w_full().flex().items_center().gap(px(4.0)).overflow_hidden()
                .text_size(px(12.0)).text_color(Theme::text_muted())
                .child(div().ml(px(if compact {12.0} else {21.0})).mt(px(8.0))
                    .w(px(if compact {12.0} else {33.0})).h(px(13.0)).flex_none()
                    .border_l_2().border_t_2().rounded_tl(px(8.0)).border_color(Theme::border_default()))
                .children(avatar)
                .child(div().min_w_0().truncate().font_weight(FontWeight::MEDIUM).child(name.to_owned()))
                .when(!before.is_empty(), |el| el.child(before.trim()))
                .child(div().id(SharedString::from(format!("command-{}", message.id)))
                    .debug_selector(|| "slash-command-label".into())
                    .min_w_0().truncate().rounded(px(3.0)).px(px(3.0)).bg(Theme::surface_inset())
                    .text_color(Theme::accent_primary_text()).cursor_pointer().hover(|s| s.underline())
                    .child(format!("/{command}"))
                    .on_click(cx.listener(move |this, _, window, cx| {
                        cx.stop_propagation();
                        this.open_command_mention(id.clone(), command.clone(), window, cx);
                    })))
                .when(!after.is_empty(), |el| el.child(after.trim())).into_any_element())
        })
    }

    fn interaction_card(&mut self, message: &Message, display: &str, cx: &mut Context<Self>) -> AnyElement {
        let thinking = message.deferred;
        let accent = if thinking { Theme::accent_primary() } else { tw::emerald_500() };
        let ink = if thinking { Theme::accent_primary_text() } else { tw::emerald_400() };
        let badge = if thinking { Theme::accent_subtle() } else { alpha(accent, 0.2) };
        let author_id = super::message_policy::message_author_id(message).parse::<i64>().unwrap_or_default();
        let clickable = author_id > 0 && !self.message_ui.read_only;
        let own = self.data().is_some_and(|data| data.me.id == author_id);
        let open_profile = std::rc::Rc::new(cx.listener(move |this, event: &gpui::ClickEvent, _, cx| {
            cx.stop_propagation();
            this.open_user_popover(author_id, own, gpui::Bounds { origin: event.position(), size: gpui::Size::default() }, cx);
        }));
        let avatar = message.author.as_ref().and_then(|author| author.avatar_url.as_deref()).filter(|url| !url.is_empty());
        let picture = avatar.and_then(|url| self.images.get(url, 32, cx));
        let face = div().size_full().rounded_full().overflow_hidden().flex().items_center().justify_center()
            .bg(gpui::linear_gradient(135.0, gpui::linear_color_stop(alpha(accent, 0.8), 0.0),
                gpui::linear_color_stop(gpui::rgb(if thinking { 0x7cb302 } else { 0x065f46 }), 1.0)));
        let face = match picture {
            Some(picture) => face.child(img(picture).size_full().rounded_full().object_fit(ObjectFit::Cover)),
            None => face.font(crate::theme::inter(FontWeight::BOLD)).text_size(px(12.0))
                .text_color(if thinking { Theme::surface_raised() } else { Theme::text_primary() })
                .child(display.chars().next().map(|ch| ch.to_uppercase().to_string()).unwrap_or_default()),
        };
        let avatar_profile = open_profile.clone();
        let avatar = div().id("interaction-avatar").size(px(36.0)).flex_none().rounded_full().border_2()
            .border_color(if thinking { alpha(accent, 0.4) } else { alpha(accent, 0.3) })
            .when(clickable, |avatar| avatar.cursor_pointer().hover(|style| style.border_color(alpha(accent, 0.5)))
                .on_click(move |event, window, cx| avatar_profile(event, window, cx)))
            .child(face);
        let identity = div().flex().items_center().gap(px(8.0)).line_height(px(20.0))
            .child(div().id("interaction-author").min_w_0().truncate().text_size(px(14.0)).font(crate::theme::inter(FontWeight::SEMIBOLD))
                .text_color(ink).child(display.to_owned())
                .when(clickable, |name| name.cursor_pointer().hover(|style| style.underline())
                    .on_click(move |event, window, cx| open_profile(event, window, cx))))
            .when(is_bot_message(message), |row| {
                row.children(self.bot_name_mark(author_id, &format!("interaction-{}", message.id), 14.0, cx))
            })
            .child(Self::message_badge("BOT", ink, badge))
            .when(!thinking, |row| row.child(div().flex_none().text_size(px(12.0)).text_color(Theme::text_muted()).child(short_time(&message.created_at))));
        let mut details = div().flex_1().min_w_0().child(identity);
        if thinking {
            let mut dots = div().flex().items_center().gap(px(2.0));
            for index in 0..3usize {
                dots = dots.child(div().relative().size(px(6.0)).rounded_full().bg(accent)
                    .with_animation(("thinking-dot", index), Animation::new(std::time::Duration::from_secs(1)).repeat(), move |dot, elapsed| {
                        let phase = (elapsed + 1.0 - index as f32 * 0.15).fract();
                        dot.top(px(-2.0 * (1.0 + (phase * std::f32::consts::TAU).cos())))
                    }));
            }
            details = details.child(div().mt(px(4.0)).flex().items_center().gap(px(6.0))
                .text_size(px(14.0)).line_height(px(20.0)).text_color(Theme::text_tertiary())
                .child(crate::i18n::tr("chat.message.thinking")).child(dots));
        }
        let mut header = div().flex().items_center().gap(px(8.0)).child(avatar).child(details);
        if !thinking && !self.message_ui.read_only && message.interaction_id.is_some() {
            let message = message.clone();
            header = header.child(div().id("dismiss-private-card").flex_none().p(px(6.0)).rounded(px(8.0))
                .invisible().group_hover("interaction-card", |style| style.visible())
                .cursor_pointer().hover(|style| style.bg(Theme::interactive_active()))
                .child(icon("icons/lucide-x.svg", 16.0, Theme::text_tertiary()))
                .on_click(cx.listener(move |this, _, _, cx| {
                    cx.stop_propagation();
                    this.dismiss_ephemeral_message(&message, cx);
                })));
        }
        let mut content = div().flex().flex_col().p(px(12.0)).child(header);
        if !thinking {
            content = content.child(div().mt(px(8.0)).pl(px(42.0)).min_w_0().child(self.message_body(message, cx)));
        }
        let edge = alpha(accent, if thinking { 0.4 } else { 0.0 });
        let middle = alpha(accent, if thinking { 0.6 } else { 0.5 });
        // GPUI overflow masks are rectangular. Round the painted halves themselves.
        let gradient = |edge, middle, top, bottom| div().w_full().flex()
            .child(div().flex_1().h_full().rounded_tl(top).rounded_bl(bottom)
                .bg(gpui::linear_gradient(90.0, gpui::linear_color_stop(edge, 0.0), gpui::linear_color_stop(middle, 1.0))))
            .child(div().flex_1().h_full().rounded_tr(top).rounded_br(bottom)
                .bg(gpui::linear_gradient(90.0, gpui::linear_color_stop(middle, 0.0), gpui::linear_color_stop(edge, 1.0))));
        let radius = px(12.0);
        // Paint the top corners at their full radius, then keep the first two pixels.
        let stripe = div().relative().h(px(2.0)).overflow_hidden()
            .child(gradient(edge, middle, radius, px(0.0)).absolute().top_0().left_0().h(radius * 2.0));
        let stripe = if thinking {
            stripe.with_animation("thinking-stripe", Animation::new(std::time::Duration::from_secs(2)).repeat(), |stripe, elapsed| {
                stripe.opacity(0.75 + 0.25 * (elapsed * std::f32::consts::TAU).cos())
            }).into_any_element()
        } else { stripe.into_any_element() };
        let frame = gradient(
            if thinking { Theme::accent_subtle() } else { alpha(accent, 0.30) },
            if thinking { alpha(accent, 0.30) } else { alpha(ink, 0.20) },
            radius + px(1.0),
            radius + px(1.0),
        ).h_full().absolute().inset_0();
        let frame = if thinking {
            frame.with_animation("thinking-frame", Animation::new(std::time::Duration::from_secs(2)).repeat(), |frame, elapsed| {
                frame.opacity(0.75 + 0.25 * (elapsed * std::f32::consts::TAU).cos())
            }).into_any_element()
        } else { frame.opacity(0.6).into_any_element() };
        div().w_full().px(px(15.0)).py(px(7.0))
            .children(self.command_header(message, false, cx))
            .child(div().id(SharedString::from(format!("interaction-card-{}", message.id)))
                .debug_selector(move || if thinking { "thinking-card".into() } else { "private-message-card".into() })
                .group("interaction-card").relative().w_full().min_w_0().rounded(radius + px(1.0)).p(px(1.0))
                .child(frame)
                .child(div().w_full().min_w_0().rounded(radius).overflow_hidden().bg(alpha(Theme::surface_raised(), 0.95))
                    .child(stripe).child(content)
                    .when(!thinking, |card| card.child(div().px(px(12.0)).py(px(8.0)).flex().items_center().flex_wrap().gap(px(8.0))
                        .debug_selector(|| "private-message-footer".into())
                        .border_t_1().border_color(alpha(accent, 0.10)).bg(alpha(accent, 0.05))
                        .rounded_bl(radius).rounded_br(radius)
                        .text_size(px(12.0)).line_height(px(16.0)).text_color(alpha(ink, 0.7))
                        .child(icon("icons/solar-eye-closed-bold-duotone.svg", 14.0, alpha(ink, 0.7)).flex_none())
                        .child(crate::i18n::tr("chat.message.onlyYouCanSee"))
                        .child(div().text_color(Theme::text_muted()).child("•"))
                        .child(div().text_color(Theme::text_muted()).child(crate::i18n::tr("chat.message.notSaved")))))))
            .into_any_element()
    }

    /// Renders a single message row with avatar, header, content, and hover actions.
    /// `grouped` collapses the avatar/header for a same-author follow-up message.
    pub(crate) fn message_row(&mut self, message: &Message, grouped: bool, cx: &mut Context<Self>) -> AnyElement {
        self.message_row_with_pending(message, grouped, None, [MESSAGE_PADDING; 2], RowMode::Chat, cx)
    }

    /// The overlay shares HomeView with the chat. It must not inherit a hovered
    /// row or overwrite the main window's hover bounds for the same message.
    pub(crate) fn passive_message_row(&mut self, message: &Message, grouped: bool, cx: &mut Context<Self>) -> AnyElement {
        self.message_row_with_pending(message, grouped, None, [MESSAGE_PADDING; 2], RowMode::Passive, cx)
    }

    pub(crate) fn guest_message_row(&mut self, message: &Message, layout: GuestRowLayout, cx: &mut Context<Self>) -> AnyElement {
        let padding = [
            if layout.grouped { 0.0 } else { MESSAGE_PADDING },
            if layout.joins_next { 0.0 } else { MESSAGE_PADDING },
        ];
        let mode = RowMode::Guest { has_attachments: layout.has_attachments };
        let row = self.message_row_with_pending(message, layout.grouped, None, padding, mode, cx);
        div().w_full().overflow_hidden()
            .debug_selector(|| format!("guest-message-{}", message.id))
            .when(layout.show_date, |d| d.child(self.date_separator(&format_date_separator(&message.created_at))))
            .child(div().w_full().pt(px(if !layout.grouped && !self.compact_chat_rows() { 8.0 } else { 0.0 })).child(row))
            .into_any_element()
    }

    fn compact_chat_rows(&self) -> bool {
        self.data().is_some_and(|data| data.me.settings.pointer("/appearance/messageDensity")
            .and_then(|value| value.as_str()) == Some("compact"))
    }

    fn message_row_with_pending(
        &mut self, message: &Message, grouped: bool, pending_files: Option<&[String]>,
        [top, bottom]: [f32; 2], mode: RowMode, cx: &mut Context<Self>,
    ) -> AnyElement {
        let interactive = matches!(mode, RowMode::Chat);
        let guest = matches!(mode, RowMode::Guest { .. });
        let author = message.author.clone().unwrap_or_default();
        let display = author
            .display_name
            .clone()
            .filter(|name| !name.is_empty())
            .unwrap_or_else(|| author.username.clone());
        // React: clicking a message author's avatar or name opens the centered profile modal
        // (user-details popover → profile). Webhook messages have no real user to show.
        let author_id = if author.id > 0 { author.id } else { message.author_id.parse().unwrap_or(0) };
        let author_is_self = self.data().is_some_and(|data| data.me.id == author_id);
        let author_clickable = !guest && author_id > 0 && message.webhook_id.is_none();

        let individual_dm = self.dm.as_ref().and_then(|state| self.data()?.dms.get(state.index)).is_some_and(|dm| !dm.is_group);
        if !individual_dm && self.stores.blocked_users.contains_key(&author_id.to_string()) && !self.message_ui.revealed_blocked.contains(&message.id) {
            let id = message.id.clone();
            return div().w_full().px(px(16.0)).py(px(4.0)).flex().gap(px(14.0))
                .child(div().size(px(44.0)).flex_none().flex().items_center().justify_center().rounded_full().bg(Theme::surface_inset())
                    .child(icon("icons/solar-eye-closed-bold-duotone.svg", 14.0, Theme::text_muted())))
                .child(div().flex_1().min_w_0().flex().flex_col().gap(px(4.0))
                    .when(!grouped, |row| row.child(div().text_size(px(15.0)).text_color(Theme::text_muted()).child(SharedString::from(display.clone()))))
                    .child(div().w_full().p(px(12.0)).rounded(px(8.0)).border_1().border_color(Theme::border_subtle()).bg(alpha(Theme::surface_overlay(), 0.4))
                        .flex().items_center().gap(px(12.0)).child(icon("icons/solar-eye-closed-bold-duotone.svg", 16.0, Theme::text_tertiary()))
                        .child(div().flex_1().min_w_0().text_size(px(12.0)).text_color(Theme::text_muted()).child(SharedString::from(crate::i18n::tr("chat.message.blockedContent"))))
                        .child(div().id(SharedString::from(format!("reveal-message-{id}"))).cursor_pointer().px(px(12.0)).py(px(6.0))
                            .rounded(px(6.0)).text_size(px(12.0)).text_color(tw::red_400()).bg(alpha(tw::red_500(), 0.15))
                            .child(SharedString::from(crate::i18n::tr("chat.showMessage")))
                            .on_click(cx.listener(move |this, _, _, cx| { this.message_ui.revealed_blocked.insert(id.clone()); cx.notify(); })))))
                .into_any_element();
        }

        if message.deferred || Self::message_ephemeral(message) {
            return self.interaction_card(message, &display, cx);
        }
        let compact = self.compact_chat_rows();
        // Compact layout: the name is the first inline item of the text, so a wrapped line starts at the left edge under it
        // (the web's `<span>name:</span> text`). Rows with attachments, embeds, a poll... keep the name beside the block.
        let compact_block = compact && (pending_files.is_some() || matches!(mode, RowMode::Guest { has_attachments: true }) || (!guest && has_message_blocks(message)));
        let msg_key = format!("msg-{}", message.id);
        // The live membership wins over the snapshot even if the last role was removed.
        let guild_author = (compact || !grouped) && author_clickable && message.message_type != "webhook" && !message.guild_id.is_empty();
        let membership = guild_author.then(|| self.visible_member(&message.guild_id, author_id)).flatten();
        let roles = membership.map_or(message.author_role_ids.as_slice(), |member| member.role_ids.as_slice());
        let has_catalog = self.stores.guild_roles.get(&message.guild_id).is_some_and(|roles| !roles.is_empty());
        let fallback = if guild_author && !roles.is_empty() && has_catalog {
            None
        } else if let Some(member) = membership {
            member.color.map(gpui::rgb)
        } else {
            author_color(author.color)
        };
        let name_color = fallback.map(Into::into).unwrap_or(Theme::text_primary());
        let mut author_label = (compact || !grouped).then(|| {
            if guild_author {
                let hovered = interactive && self.message_ui.hovered_message.as_deref() == Some(message.id.as_str());
                self.guild_role_name(&message.guild_id, author_id, display.clone(), roles, hovered)
            } else {
                crate::name_style::name(Some(author_id).filter(|id| *id > 0 && message.webhook_id.is_none()), display.clone())
            }
        });
        let mut role_icon = if guild_author && !roles.is_empty() {
            let ids = roles.to_vec();
            self.member_role_icon(&message.guild_id, ids.iter().map(String::as_str), None, &msg_key, cx)
        } else { None };
        let mut verification = if (compact || !grouped) && is_bot_message(message) {
            self.bot_name_mark(author_id, &msg_key, 14.0, cx)
        } else {
            None
        };
        let compact_name: Option<AnyElement> = if compact {
        let mention_name = display.clone();
        let name = div().id(SharedString::from(format!("compact-name-{}", message.id)))
            .flex().items_center().gap(px(4.0))
            .text_size(px(15.0)).line_height(px(MESSAGE_LINE_HEIGHT)).font(crate::theme::inter(FontWeight::MEDIUM))
            .text_color(name_color)
            .when(author_clickable, |name| name.cursor_pointer().hover(|style| style.underline()))
            // the member's name style (font, effects) as in the cozy layout, then the colon
            .child(div().flex().items_center()
                .children(author_label.take())
                .children(verification.take().map(|mark| div().ml(px(4.0)).flex_none().child(mark)))
                .children(role_icon.take())
                .child(":"))
            .when(message.flags & super::announcement::COPY != 0, |name| name.child(Self::announcement_copy_icon(&msg_key)))
            .when(message.webhook_id.is_some() && message.flags & super::announcement::COPY == 0, |name| name.child(Self::message_badge(
                "HOOK", tw::purple_400(), alpha(tw::purple_500(), 0.15),
            )))
            .on_click(cx.listener(move |this, _: &gpui::ClickEvent, window, cx| {
                // React: the name inserts a mention into the composer (the avatar opens the profile)
                if author_clickable {
                    cx.stop_propagation();
                    this.insert_composer_mention(author_id, &mention_name, window, cx);
                }
            }))
            ;
            Some(name.into_any_element())
        } else { None };
        let mut name_beside = None;
        if let Some(name) = compact_name {
            if compact_block || guest { name_beside = Some(name); } else { self.message_ui.compact_lead = Some(name); }
        }
        let mut receipt = if interactive && pending_files.is_none() {
            self.conversation_receipt(message)
        } else {
            None
        };
        let with_checks = receipt.is_some();
        let mut inline_receipt = if grouped && !compact { receipt.take() } else { None };
        let photo = (!guest && super::conversation_tools::is_private(message)).then(|| {
            let card = self.private_photo_card(message, interactive, inline_receipt.take(), cx);
            div().when(!compact, |el| el.pt(px(4.0))).child(card).into_any_element()
        });
        // Inline emoji and the surrounding row share the same menu eligibility and message.
        let menu_message = (interactive && !self.message_ui.read_only && !self.selecting_messages())
            .then(|| std::rc::Rc::new(message.clone()));
        let (mut body, reaction_row) = match mode {
            RowMode::Guest { has_attachments } => (guest_body(message, has_attachments), None),
            _ => self.message_body_parts(message, photo, compact, MESSAGE_LINE_HEIGHT, inline_receipt, menu_message.clone(), cx),
        };
        if interactive && pending_files.is_none() && message.deleted_at.is_none() {
            body = body.children(self.announcement_footer(message, cx));
            body = body.children(self.message_thread_link(message, cx));
        }
        // not taken by the text (an invite card, a GIF, no text at all): the name stays beside the body
        if !guest && name_beside.is_none() { name_beside = self.message_ui.compact_lead.take(); }
        if let Some(files) = pending_files {
            body = body.children(files.iter().map(|name| {
                div().mt(px(4.0)).flex().items_center().gap(px(6.0)).text_size(px(13.0))
                    .text_color(Theme::text_secondary())
                    .child(icon("icons/solar-file-bold-duotone.svg", 16.0, Theme::text_muted()))
                    .child(SharedString::from(name.clone()))
            }));
        }

        let forum_post = self.server.as_ref().and_then(|state| state.forum.as_ref()).and_then(|forum| forum.post.as_ref());
        let answer = forum_post.is_some_and(|post| post.answer_message_id.as_deref() == Some(&message.id));
        let original_poster = forum_post.is_some_and(|post| post.thread_channel_id == message.channel_id && post.author_id == author_id);

        // Hover actions toolbar (reply / edit / delete / more)
        // The 34px toolbar straddles the row's actual top edge without changing
        // message padding or reserving space in the row's layout.
        let hover_toolbar = if interactive && pending_files.is_none() && !self.message_ui.read_only && !self.selecting_messages() && !message.deferred && self.editing.as_deref() != Some(&message.id) && message.deleted_at.is_none() {
            self.hover_actions(message, with_checks && !compact, cx)
        } else { div().into_any_element() };

        if message.deleted_at.is_some() {
            body = body.child(div().flex().items_center().gap(px(6.0)).text_size(px(11.0)).text_color(tw::red_400())
                .child(icon("icons/solar-trash-bin-trash-bold-duotone.svg", 14.0, tw::red_400()))
                .child(crate::i18n::tr("moderation.reportUI.deleted")));
        }

        let command_row = self.command_header(message, compact, cx);
        // Full-width reply row above the message (React's `ReplyPreview` with its L connector).
        let reply_row = message.reply_to.as_ref().and_then(|reply| {
            let id = crate::wire::id(&reply["id"])?;
            let preview = self.reply_preview(reply, cx)?;
            Some(
                div()
                    .id(ElementId::Name(format!("reply-row-{}", message.id).into()))
                    .w_full()
                    .flex()
                    .items_start()
                    .rounded(px(2.0))
                    .cursor_pointer()
                    .hover(|s| s.bg(Theme::interactive_active()))
                    .on_click(cx.listener(move |this, _, _, cx| this.jump_to_message(id.clone(), cx)))
                    .child(
                        // ml-[21px] mr-1 mt-2 w-[33px] h-[13px] border-l-2 border-t-2 rounded-tl-lg.
                        div()
                            // compact: the 16px avatar + 4px gap end where the message's name column starts (48px), so the
                            // replied-to name lines up with the author names below
                            .ml(px(if compact { 12.0 } else { 21.0 }))
                            .mr(px(4.0))
                            .mt(px(8.0))
                            .w(px(if compact { 12.0 } else { 33.0 }))
                            .h(px(13.0))
                            .flex_none()
                            .border_l_2()
                            .border_t_2()
                            .rounded_tl(px(8.0))
                            .border_color(Theme::border_default()),
                    )
                    .child(div().pt(px(1.0)).flex_1().min_w(px(0.0)).child(preview)),
            )
        });

        let reserve_checks = compact && interactive && self.conversation_receipts_enabled(&message.channel_id);
        let clock = div()
            .flex_none()
            .text_size(px(if compact { 12.0 } else { 13.0 }))
            .line_height(px(MESSAGE_LINE_HEIGHT))
            .text_color(Theme::text_muted())
            .when(reserve_checks, |el| el.w(px(36.0)).text_right())
            .when(grouped && !compact, |el| {
                el.invisible().group_hover("", |style| style.visible())
            })
            .debug_selector(|| format!("message-clock-{}", message.id))
            .child(SharedString::from(short_time(&message.created_at)));
        let timestamp = div()
            .id(ElementId::Name(format!("{msg_key}-time").into()))
            .flex_none().flex().items_center()
            .gap(px(if compact { 2.0 } else { 3.0 }))
            .child(clock)
            .children(receipt);

        let row = if compact {
            let block = compact_block;
            // Keep the time, name and text on the same line even when the message wraps.
            div().id(ElementId::Name(msg_key.clone().into())).group("").relative().w_full().px(px(16.0))
                .flex().flex_col()
                .children(command_row)
                .children(reply_row)
                .child(div().w_full().flex().items_start().gap(px(8.0))
                    .child(if reserve_checks { timestamp.w(px(56.0)) } else { timestamp.w(px(40.0)).justify_end() })
                    .child(match name_beside {
                        None => div().flex_1().min_w_0().child(body),
                        Some(name) => div().flex_1().min_w_0().flex().items_start().when(block, |content| content.flex_col()).gap(px(8.0)).child(name)
                            .child(body.when(!block, |body| body.flex_1())),
                    }))
                // the reactions are a row of their own under the message, in line with its text
                .children(reaction_row.map(|chips| div().w_full().pl(px(48.0)).child(chips.mt(px(4.0)))))
                .child(hover_toolbar)
        } else if grouped {
            // Only the hover clock goes in the gutter. Checks follow the last word.
            div()
                .id(ElementId::Name(msg_key.clone().into()))
                .group("")
                .relative()
                .w_full()
                .flex()
                .pl(px(74.0))
                .pr(px(16.0))
                .child(
                    timestamp.absolute().top(px(top)).left(px(16.0)).w(px(40.0)).justify_center(),
                )
                .child(div().flex_1().min_w(px(0.0)).flex().flex_col().child(body))
                // Hover actions toolbar: last child, so it paints above the body.
                .child(
                    hover_toolbar,
                )
        } else {
            let profile_id = if message.webhook_id.is_none() { author_id } else { 0 };
            let face = self.avatar_in_row(&msg_key, author.avatar_url.as_deref(), &display, 44., 14.0, None, cx);
            let face = crate::profile_effects::avatar(profile_id, 44., face, crate::ui::gif::hovered(&msg_key));
            let name_base = div()
                .when(with_checks, |el| el.min_w_0().truncate())
                .text_size(px(15.0))
                .font(crate::theme::inter(FontWeight::MEDIUM))
                .text_color(name_color)
                .children(author_label.take());
            let name_el: AnyElement = if author_clickable {
                let mention_name = display.clone();
                name_base
                    .id(ElementId::Name(format!("{msg_key}-name").into()))
                    .cursor_pointer()
                    .hover(|s| s.underline())
                    .on_click(cx.listener(move |this, _: &gpui::ClickEvent, window, cx| {
                        this.insert_composer_mention(author_id, &mention_name, window, cx);
                    }))
                    .into_any_element()
            } else {
                name_base.into_any_element()
            };
            let mut head = div().flex().items_center().line_height(px(MESSAGE_LINE_HEIGHT)).gap(px(8.0)).child(name_el).children(verification).children(role_icon);
            // Identity badges (React: HOOK for webhooks, BOT for bots/applications), after the name.
            if message.flags & super::announcement::COPY != 0 {
                head = head.child(Self::announcement_copy_icon(&msg_key));
            } else if message.webhook_id.is_some() {
                head = head.child(Self::message_badge(
                    "HOOK",
                    tw::purple_400(),
                    alpha(tw::purple_500(), 0.15),
                ));
            } else if is_bot_message(message) {
                head = head.child(Self::message_badge("BOT", tw::blue_400(), alpha(tw::blue_500(), 0.15)));
            }
            if original_poster {
                head = head.child(div().id("forum-original-poster")
                    .child(Self::message_badge("OP", Theme::accent_primary_text(), Theme::accent_subtle()))
                    .simple_tooltip(format!("{msg_key}-op"), crate::i18n::tr("forum.originalPoster")));
            }
            if answer {
                head = head.child(div().id("forum-answer")
                    .child(Self::message_badge(crate::i18n::tr("forum.answer"), Theme::status_success(), Theme::status_success_subtle()))
                    .simple_tooltip(format!("{msg_key}-answer"), crate::i18n::tr("forum.markedAsAnswer")));
            }
            // Server-booster badge (React `is_booster`): a small accent gas-station glyph. The trigger is a
            // fixed 20px box (like the profile badges) so the whole glyph area opens the tooltip, which is the
            // badge card: the glyph on top, a capped width and wrapped lines.
            if author.is_booster {
                let title = crate::i18n::tr("userDetailsPopover.serverBooster").to_owned();
                let since = author.boosted_since.as_deref().filter(|date| !date.is_empty())
                    .map(|since| crate::i18n::format("userDetailsPopover.boosterSince", &[("date", &format_date_separator(since))]))
                    .unwrap_or_default();
                let label = crate::ui::user_badges::icon_label(
                    "icons/solar-gas-station-bold-duotone.svg",
                    Theme::accent_primary(),
                    SharedString::from(title.clone()),
                    SharedString::from(since),
                );
                head = head.child(
                    div()
                        .id(ElementId::Name(format!("{msg_key}-booster").into()))
                        .size(px(20.0))
                        .flex_none()
                        .flex()
                        .items_center()
                        .justify_center()
                        .child(icon("icons/solar-gas-station-bold-duotone.svg", 16.0, Theme::accent_primary()))
                        .rich_tooltip(format!("{msg_key}-booster"), title, Side::Top, label),
                );
            }
            head = head.child(timestamp);
            // Pinned marker in the header (React: a pin glyph next to the time).
            if super::suggestions::active_pin(message) {
                head = head.child(div().id("message-pin-marker").flex_none().child(icon(
                    crate::ui::action_icons::PIN,
                    14.0,
                    Theme::text_tertiary(),
                )).simple_tooltip(format!("{msg_key}-pinned"), crate::i18n::tr("chat.message.pinned")));
            }
            
            div()
                .id(ElementId::Name(msg_key.clone().into()))
                .group("")
                .relative()
                .w_full()
                .flex()
                .flex_col()
                .px(px(16.0))
                .children(command_row)
                .children(reply_row)
                .child(
                    div()
                        .w_full()
                        .flex()
                        .gap(px(14.0))
                        .child({
                            let avatar_box = div().flex_none().w(px(44.0)).h(px(44.0));
                            let el: AnyElement = if author_clickable {
                                avatar_box
                                    .id(ElementId::Name(format!("{msg_key}-avatar").into()))
                                    .cursor_pointer()
                                    // no scale-down on press: the avatar is a large picture, not a button
                                    .press_scale(false)
                                    .on_click(cx.listener(move |this, event: &gpui::ClickEvent, _, cx| {
                                        let at = event.position();
                                        let anchor = gpui::Bounds { origin: at, size: gpui::size(px(0.0), px(0.0)) };
                                        this.open_user_popover(author_id, author_is_self, anchor, cx);
                                    }))
                                    .child(face)
                                    .into_any_element()
                            } else {
                                avatar_box.child(face).into_any_element()
                            };
                            el
                        })
                        .child(div().flex_1().min_w(px(0.0)).flex().flex_col().child(head).child(body)),
                )
                .child(hover_toolbar)
        }
        .pt(px(top))
        .pb(px(bottom));
        
        if pending_files.is_some() {
            return row.opacity(0.7).into_any_element();
        }

        if guest {
            return row.border_l_2().border_color(gpui::transparent_black())
                .hover(|s| s.bg(Theme::interactive_hover())).into_any_element();
        }

        // Keep the 14px indicator and its 12px inset clear of long lines in both modes.
        let row = row.when(!self.message_ui.read_only && self.message_can_delete(message), |row| row.pr(px(32.0)));

        // Pinned highlight (React: amber left border + faint amber wash on a pinned message).
        let editing = self.editing.as_deref() == Some(&message.id);
        let own_group_broadcast = author_is_self && self.dm.as_ref().is_some_and(|dm| dm.group_members.is_some())
            && message.mentions["mention_here"] == true;
        let mentioned = !own_group_broadcast && self.data().is_some_and(|data| super::message_actions::mentions_user(message, data.me.id));
        let selected = self.message_is_selected(message);
        let mention_highlight = mentioned && !editing && !answer && !selected;
        // Set the row hover style once, shared by compact, grouped and header layouts.
        // Adding another hover for mentions would trigger GPUI's "hover style already set" panic.
        let row = row.when(interactive, |row| {
            let hovered = self.message_ui.hovered_message.as_deref() == Some(message.id.as_str());
            let hover_id = message.id.clone();
            let background = if mention_highlight {
                alpha(Theme::accent_subtle(), 0.8)
            } else if individual_dm && self.wallpaper_scene().is_some() {
                alpha(Theme::interactive_hover(), 0.35)
            } else {
                Theme::interactive_hover()
            };
            row.child(crate::ui::anchor::surface_probe(format!("message-row-bounds-{}", message.id)))
                .on_hover_with_layout(cx.listener(move |this, over, window, cx| {
                    this.message_hover_changed(&hover_id, *over, window, cx);
                }))
                .when(hovered, |row| row.bg(background))
                .when(!selected, |row| row.hover(move |style| style.bg(background)))
        })
            // every row reserves the 2px left border (transparent unless highlighted), so a reply / mention / pinned
            // row's text starts at the same x as its neighbours'
            .border_l_2()
            .border_color(gpui::transparent_black())
            .when(super::suggestions::active_pin(message) && !answer, |row| {
            row.border_l_2()
                .border_color(alpha(tw::amber_500(), 0.4))
                .bg(alpha(tw::amber_500(), 0.05))
        }).when(answer, |row| row.border_l_2().border_color(tw::emerald_500()).bg(alpha(tw::emerald_500(), 0.08)))
            .when(mention_highlight, |row| row.border_l_2().border_color(Theme::accent_primary()).bg(Theme::accent_subtle()))
            .when(editing, |row| row.border_1().border_color(alpha(tw::blue_500(), 0.2)).bg(alpha(tw::blue_500(), 0.1)))
            .when(message.deleted_at.is_some(), |row| row.border_l_2().border_color(alpha(tw::red_500(), 0.6)).bg(alpha(tw::red_500(), 0.05)))
            .when(selected, |row| row.bg(gpui::transparent_black()).border_color(gpui::transparent_black()));

        // Jump-to-message highlight (React `highlightId`: blue wash + blue left border, ~2.5s then
        // fades). Rendered as an absolutely-positioned overlay inside the row so the wash fades
        // without dimming the message text; `with_animation` drives a 0 -> 1 delta each frame, and
        // the fade applies `1 - delta` so the wash eases out over the window. Takes precedence over
        // the pinned amber wash, matching React's ordering.
        let highlight_fresh = self.server.as_ref().map(|state| &state.pagination).or_else(|| self.dm.as_ref().map(|state| &state.pagination)).and_then(|pagination| pagination.highlight.as_ref()).and_then(
            |(id, at)| {
                let elapsed = at.elapsed().as_millis();
                (!selected && id == &message.id && elapsed < crate::home::HIGHLIGHT_MS).then_some(elapsed)
            },
        );
        let row = row.when_some(highlight_fresh, |row, _elapsed| {
            let remaining = crate::home::HIGHLIGHT_MS.saturating_sub(_elapsed);
            let wash = div()
                .absolute()
                .inset_0()
                .border_l_2()
                .border_color(tw::blue_500())
                .bg(alpha(tw::blue_500(), 0.1))
                .with_animation(
                    ElementId::Name(format!("jump-highlight-{}", message.id).into()),
                    Animation::new(std::time::Duration::from_millis(remaining as u64)).with_easing(ease_in_out),
                    |el, delta| el.opacity(1.0 - delta),
                );
            row.child(wash)
        });

        // Add right-click context menu
        let row = row.when_some(menu_message, |row, menu_message| row.on_mouse_down(
            gpui::MouseButton::Right,
            cx.listener(move |this, event: &gpui::MouseDownEvent, window, cx| {
                cx.stop_propagation();
                this.show_message_menu((*menu_message).clone(), event.position, window, cx)
            }),
        ));
        
        row.into_any_element()
    }

    /// Flatten a message slice into virtualization-ready [`ChatItem`]s: date separators, system
    /// messages, and real messages with their precomputed `grouped` flag. Pure data (no element
    /// building, no `cx`) so the virtualized `list()` can measure/render any single item by index.
    /// Mirrors the React Chat.tsx ordering (separators between days, same-author grouping within
    /// ten minutes).
    /// React groups by the embedded `author.id`. Some REST pages omit the top-level `author_id`
    /// (it deserializes to an empty string), which used to group every following message under the
    /// first author, so the embedded id wins here and the raw field is only the fallback.
    fn author_key(message: &Message) -> String {
        message
            .author
            .as_ref()
            .map(|author| author.id.to_string())
            .filter(|id| id != "0")
            .unwrap_or_else(|| message.author_id.clone())
    }

    fn build_chat_items(
        messages: &[Message],
        pending: &[Rc<PendingMessage>],
        now: chrono::DateTime<chrono::Local>,
    ) -> (Vec<ChatItem>, Option<chrono::DateTime<chrono::FixedOffset>>) {
        enum Source<'a> {
            Confirmed(usize),
            Pending(&'a Rc<PendingMessage>),
        }

        let mut confirmed = messages.iter().enumerate().peekable();
        let mut pending = pending.iter().map(|draft| (message_order_key(&draft.message).0, draft)).collect::<Vec<_>>();
        pending.sort_by_key(|(sent_at, _)| *sent_at);
        let mut pending = pending.into_iter().peekable();
        let mut items: Vec<ChatItem> = Vec::with_capacity(messages.len() + pending.len() + 8);
        let mut previous: Option<(String, Option<String>, i64, bool)> = None;
        let mut previous_date: Option<String> = None;
        let mut previous_day = None;
        let today = now.date_naive();
        let mut next_expiry = None;

        loop {
            let pending_first = pending.peek().is_some_and(|(sent_at, _)| {
                confirmed.peek().is_none_or(|(_, next)| *sent_at < message_order_key(next).0)
            });
            let (source, message) = if pending_first {
                let (_, draft) = pending.next().expect("peeked pending message");
                (Source::Pending(draft), &draft.message)
            } else if let Some((index, message)) = confirmed.next() {
                (Source::Confirmed(index), message)
            } else {
                break;
            };
            if let Some(expires_at) = message.expires_at.as_deref()
                .and_then(|at| chrono::DateTime::parse_from_rfc3339(at).ok())
            {
                if expires_at <= now {
                    continue;
                }
                next_expiry = Some(next_expiry.map_or(expires_at, |next: chrono::DateTime<_>| next.min(expires_at)));
            }
            let time = chrono::DateTime::parse_from_rfc3339(&message.created_at).ok();
            let day = time.map(|time| time.with_timezone(&chrono::Local).date_naive());
            if previous_day != Some(day) {
                let label = day
                    .map(|day| date_separator_label(day, today))
                    .unwrap_or_default();
                if previous_date.as_ref() != Some(&label) {
                    items.push(ChatItem::DateSeparator { date: label.clone() });
                    previous_date = Some(label);
                }
                previous_day = Some(day);
            }
            // System messages (join/leave/boost/pin) reset grouping and render inline.
            match source {
                Source::Confirmed(index) if super::message_policy::system_message(message) => {
                    items.push(ChatItem::System(index));
                    previous = None;
                    continue;
                }
                _ => {}
            }

            let when = time.map_or(0, |time| time.timestamp());
            // React `showHeader`: the same author (and the same webhook), within ten minutes after the
            // previous message, no reply, and neither message is a self-destructing one. A message
            // whose time cannot be read or that is older than the previous one never joins a group.
            let expires = message.expires_at.as_deref().is_some_and(|e| !e.is_empty());
            let author = Self::author_key(message);
            let group_gap = previous.as_ref().is_none_or(|(id, webhook, _, prev_expires)| {
                *id != author || *webhook != message.webhook_id || expires || *prev_expires
            }) || message.reply_to.is_some() || message.interaction_metadata.is_some();
            let grouped = previous.as_ref().is_some_and(|(id, webhook, at, prev_expires)| {
                *id == author
                    && *webhook == message.webhook_id
                    && within_message_group(*at, when)
                    && !expires
                    && !*prev_expires
            }) && message.message_type != "system"
                && message.reply_to.is_none() && message.interaction_metadata.is_none();
            previous = Some((author, message.webhook_id.clone(), when, expires));

            items.push(match source {
                Source::Confirmed(index) => ChatItem::Message { index, grouped, group_gap },
                Source::Pending(draft) => ChatItem::Pending { draft: draft.clone(), grouped, group_gap },
            });
        }

        (items, next_expiry)
    }

    /// [`build_chat_items`] plus the top-of-list states driven by [`ChatMeta`]:
    /// - when more older messages still exist (`has_more`), the leading date separator is dropped
    ///   (React hides the top separator until the first/complete page is loaded);
    /// - while an older page is loading, three skeleton rows are prepended;
    /// - once the oldest page is loaded (`!has_more`), the welcome block is prepended.
    ///
    /// The list is rendered from THIS vector, so `jump_to_message` must index into it too (the
    /// leading welcome/skeleton rows shift message indices).
    fn with_chat_list_markers(mut items: Vec<ChatItem>, messages: &[Message], meta: &ChatMeta) -> Vec<ChatItem> {
        // Hide the very top date separator until we know there are no older messages — otherwise a
        // separator would sit above messages that are not actually the start of that day.
        if meta.has_more && matches!(items.first(), Some(ChatItem::DateSeparator { .. })) {
            items.remove(0);
        }
        if let Some(first_unread) = &meta.first_unread {
            if let Some(index) = items.iter().position(|item| {
                item.message_index().is_some_and(|index| &messages[index].id == first_unread)
            }) {
                if index > 0 {
                    if let ChatItem::DateSeparator { date } = &items[index - 1] {
                        items[index - 1] = ChatItem::NewMessages { date: Some(date.clone()) };
                    } else {
                        items.insert(index, ChatItem::NewMessages { date: None });
                    }
                } else {
                    items.insert(0, ChatItem::NewMessages { date: None });
                }
            }
        }
        let mut prefix: Vec<ChatItem> = Vec::new();
        if !meta.has_more {
            prefix.push(ChatItem::Welcome);
        }
        if !prefix.is_empty() {
            prefix.extend(items);
            items = prefix;
        }
        items
    }

    /// Render one precomputed [`ChatItem`] by index for the virtualized `list()`. All real
    /// message rendering (body, attachments, reactions, hover actions, context menu) goes through
    /// the single `message_row` path.
    fn render_chat_item(
        &mut self, items: &[ChatItem], ix: usize, messages: &[Message], meta: &ChatMeta, cx: &mut Context<Self>,
    ) -> AnyElement {
        let (message, grouped, group_gap, pending_files) = match &items[ix] {
            ChatItem::Welcome => return self.welcome_block(meta, cx),
            ChatItem::DateSeparator { date } => return self.date_separator(date),
            ChatItem::NewMessages { date } => return self.new_message_marker(date.as_deref()),
            ChatItem::Pending { draft, grouped, group_gap } => {
                (&draft.message, *grouped, *group_gap, Some(draft.files.as_slice()))
            }
            ChatItem::System(index) => {
                let message = &messages[*index];
                return div().id(SharedString::from(format!("system-message-{}", message.id))).group("system-message").relative()
                    .w_full().child(self.system_message_row(message, true, cx))
                    .children(self.message_selection_overlay(message, cx))
                    .when(!self.selecting_messages() && self.can_select_message(message), |row| {
                        let target = message.clone();
                        row.on_mouse_down(gpui::MouseButton::Right, cx.listener(move |this, event: &gpui::MouseDownEvent, window, cx| {
                            cx.stop_propagation();
                            this.show_message_menu(target.clone(), event.position, window, cx);
                        }))
                    })
                    .into_any_element();
            }
            ChatItem::Message { index, grouped, group_gap } => {
                (&messages[*index], *grouped, *group_gap, None)
            }
        };

        let padding = message_padding(items, ix, messages);
        let compact = self.compact_chat_rows();
        // Padding is part of the virtual row's measured height.
        let row = self.message_row_with_pending(message, grouped, pending_files, padding, RowMode::Chat, cx);
        div().relative().w_full().pt(px(if group_gap && !compact { 8.0 } else { 0.0 }))
            .child(row)
            .when(pending_files.is_none(), |item| item.children(self.message_selection_overlay(message, cx)))
            .into_any_element()
    }

    /// The message the conversation `channel` is being opened at, if any. The first-page loaders ask
    /// this so a notification / link into a message fetches the page AROUND it directly, instead of
    /// loading the newest page first and replacing it a moment later.
    pub(crate) fn take_jump_on_open(&mut self, channel: &str) -> Option<String> {
        match self.nav.jump_on_open.take() {
            Some((open, message)) if open == channel => Some(message),
            _ => None,
        }
    }

    /// Fall back to the newest page (used when a jump that replaced the first-page load fails).
    fn reload_newest(&mut self, scope: &(Option<String>, String), cx: &mut Context<Self>) {
        if scope.0.is_some() {
            self.load_channel_messages(scope.1.clone(), cx);
        } else if let Some(index) = self.data().and_then(|data| data.dms.iter().position(|dm| dm.channel_id == scope.1)) {
            self.open_dm_history(index, true, cx);
        }
    }

    /// Reveal a message in either chat, fetching its surrounding history if needed.
    pub(crate) fn jump_to_message(&mut self, message_id: String, cx: &mut Context<Self>) {
        self.nav.message_request = None;
        if let Some(forum) = self.server.as_mut().and_then(|state| state.forum.as_mut()) {
            forum.pending_sidebar_post = None;
        }
        if !self.can_read_chat_history() {
            self.toast(crate::auth::ToastKind::Error, crate::i18n::tr("messageJump.notFound"), "", cx);
            return;
        }
        let Some(scope) = self.open_scope() else { return };
        self.reveal_stream_chat_for_jump();
        if self.open_voice_scope().is_some() {
            self.voice.panel.chat_open = true;
        } else if self.app_uses_floating_chat() {
            self.set_app_chat_open(true, cx);
        }
        let (messages, pagination) = if let Some(state) = self.server.as_mut() {
            (&state.messages, &mut state.pagination)
        } else if let Some(state) = self.dm.as_mut() {
            (&state.messages, &mut state.pagination)
        } else { return };
        let loading = matches!(messages, crate::home::Fetch::Loading);
        if loading && pagination.jump.as_deref() == Some(message_id.as_str()) {
            return; // this very jump is already being fetched
        }
        pagination.jump = Some(message_id.clone());
        if matches!(messages, crate::home::Fetch::Ready(rows) if rows.iter().any(|row| row.id == message_id && !super::expiry::message_expired(row))) {
            cx.notify();
            return;
        }
        if loading {
            // A first-page load for this conversation is still in flight: its newest page must not
            // land before or on top of the page around the target.
            self.realtime.history_epoch = self.realtime.history_epoch.wrapping_add(1);
        }
        pagination.newer_arrived = false;
        let account = self.realtime.generation;
        let history = self.realtime.history_epoch;
        let (guild, channel) = scope.clone();
        let target = message_id.clone();
        self.run_in_background(
            move |api| {
                let query = crate::app_api::MessageQuery { around: Some(target), ..crate::app_api::MessageQuery::history_page() };
                match guild {
                    Some(guild) => api.list_messages(&guild, &channel, &query),
                    None => api.list_dm_messages(&channel, &query),
                }
            },
            move |this, result, cx| {
                if this.realtime.generation != account || this.realtime.history_epoch != history
                    || this.open_scope().as_ref() != Some(&scope) { return; }
                let (messages, pagination) = if let Some(state) = this.server.as_mut() {
                    (&mut state.messages, &mut state.pagination)
                } else if let Some(state) = this.dm.as_mut() {
                    (&mut state.messages, &mut state.pagination)
                } else { return };
                if pagination.jump.as_deref() != Some(&message_id) { return; }
                let mut page = match result {
                    Ok(page) => page,
                    Err(error) => {
                        pagination.jump = None;
                        let still_loading = matches!(messages, crate::home::Fetch::Loading);
                        let key = if matches!(error.status, Some(403 | 404)) { "messageJump.notFound" } else { "messageJump.failed" };
                        this.toast(crate::auth::ToastKind::Error, crate::i18n::tr(key), "", cx);
                        if still_loading { this.reload_newest(&scope, cx); }
                        return;
                    }
                };
                page.messages.retain(|row| row.channel_id.is_empty() || row.channel_id == scope.1);
                if !page.messages.iter().any(|row| row.id == message_id && !super::expiry::message_expired(row)) {
                    pagination.jump = None;
                    let still_loading = matches!(messages, crate::home::Fetch::Loading);
                    this.toast(crate::auth::ToastKind::Error, &crate::i18n::tr("messageJump.notFound"), "", cx);
                    if still_loading { this.reload_newest(&scope, cx); }
                    return;
                }
                page.messages.sort_by_cached_key(message_order_key);
                this.realtime.history_epoch = this.realtime.history_epoch.wrapping_add(1);
                pagination.has_more = page.page_info.has_next;
                pagination.oldest_cursor = (!page.page_info.next_cursor.is_empty()).then_some(page.page_info.next_cursor);
                pagination.loading_older = false;
                // The around endpoint reports newer pages through has_prev.
                // A live message can arrive after the server took its snapshot.
                pagination.around_history = page.page_info.has_prev || std::mem::take(&mut pagination.newer_arrived);
                pagination.loading_newer = false;
                pagination.newer_retry = None;
                pagination.preserve_tail = false;
                pagination.reveal_marker = false;
                pagination.epoch = pagination.epoch.wrapping_add(1);
                *messages = crate::home::Fetch::Ready(page.messages.into());
                this.replay_pending_messages(&scope.1, cx);
                cx.notify();
            },
            cx,
        );
    }

    /// One 32px header action button (React `DMHeader` right-side `Button variant="link"`): a 20px
    /// icon, tertiary by default and primary on hover; an `active` button takes the accent colour on
    /// the accent-subtle background (search / pinned toggles). `on_click` may be `None` for a
    /// not-yet-wired action (the button is visible but inert).
    fn dm_header_button(
        &self,
        id: &'static str,
        svg: &'static str,
        tip: &str,
        active: bool,
        new_dot: bool,
        on_click: Option<Box<dyn Fn(&mut Self, &mut Context<Self>) + 'static>>,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        // React ChannelHeader: an active action is just text-primary over a subtle surface — no
        // accent tint. Inactive is text-tertiary; both lift to interactive-hover on hover.
        let color = if active { Theme::text_primary() } else { Theme::text_tertiary() };
        let mut button = crate::ui::Button::frame(id)
            .size(px(32.0))
            .flex()
            .flex_none()
            .items_center()
            .justify_center()
            .rounded(px(6.0))
            .when(active, |b| b.bg(Theme::surface_overlay()))
            .cursor_pointer()
            .hover(|s| s.bg(Theme::interactive_hover()))
            .simple_tooltip_at(id, [SharedString::from(tip.to_owned())], Side::Bottom)
            .child(icon(svg, 20.0, color));
        if let Some(handler) = on_click {
            button = button.on_click(cx.listener(move |this, _, _, cx| handler(this, cx)));
        }
        // The red "new pins" dot (React `hasNewPins`), bottom-left of the pin button.
        div()
            .relative()
            .child(button)
            .when(new_dot, |wrap| {
                wrap.child(
                    div()
                        .absolute()
                        .bottom(px(4.0))
                        .left(px(4.0))
                        .size(px(8.0))
                        .rounded_full()
                        .bg(alpha(tw::red_400(), 0.7)),
                )
            })
            .into_any_element()
    }

    /// The three bouncing dots React draws for a typing indicator (`animate-bounce`). GPUI 0.2 has no
    /// element animation, so the dots are static — the colour and layout still read as "typing".
    fn typing_dots() -> AnyElement {
        let dot = || div().size(px(4.0)).rounded_full().bg(tw::green_400());
        div()
            .flex()
            .items_center()
            .gap(px(2.0))
            .child(dot())
            .child(dot())
            .child(dot())
            .into_any_element()
    }

    /// Rich DM header (React `components/app/DMHeader.tsx`): left is the avatar with its presence
    /// badge, the clickable name (+ an App badge for bots) and a second line (typing → playing →
    /// status word for 1:1, "N typing" for groups); right is the action row (voice call, edit-group,
    /// pinned, profile-panel toggle, search). The server channel header is untouched — this renders
    /// only in the DM branch of `chat_pane`.
    /// `floating` matches React: the DM floating layout (`dm_floating`) wraps the header in its own
    /// card like React's `ChannelHeader` (`h-[57px] mx-3 mt-3 rounded-lg border bg-surface-raised`),
    /// while the flush server/`chat_pane` path keeps the edge-to-edge bottom-bordered strip.
    fn dm_header(&mut self, info: DmHeaderInfo, cx: &mut Context<Self>) -> AnyElement {
        if self.selecting_messages() {
            return self.message_selection_header(true, cx);
        }
        // ---- avatar + presence badge ----
        let surface = Theme::surface_raised();
        use crate::ui::GifHover;
        let hover_key = format!("dm-header-avatar-{}", info.channel_id);
        let playing = !info.blocked && crate::ui::gif::hovered(&hover_key);
        let face: AnyElement = match info.avatar.as_deref().and_then(|url| self.images.get_playing(url, 32, playing, cx)) {
            Some(picture) => crate::media::picture(picture, "dm-header-avatar".to_owned())
                .size(px(32.0))
                .flex_none()
                .object_fit(ObjectFit::Cover)
                .map(|p| if info.group { p.rounded(px(6.0)) } else { p.rounded_full() })
                .into_any_element(),
            None if info.group => div()
                .size(px(32.0))
                .flex_none()
                .rounded_full()
                .bg(Theme::surface_overlay())
                .flex()
                .items_center()
                .justify_center()
                .child(icon("icons/solar-users-group-rounded-bold-duotone.svg", 22.0, Theme::text_tertiary()))
                .into_any_element(),
            None => div()
                .size(px(32.0))
                .flex_none()
                .rounded_full()
                .bg(Theme::surface_overlay())
                .flex()
                .items_center()
                .justify_center()
                .text_size(px(14.0))
                .font(crate::theme::inter(FontWeight::SEMIBOLD))
                .text_color(Theme::text_primary())
                .child(crate::home::initial(&info.title))
                .into_any_element(),
        };
        // React `renderAvatar`: a 32px circle; for a 1:1 DM (`!isGroup && userId`) it is
        // `cursor-pointer group/avatar` with a black overlay that fades from 0 → 30% on hover,
        // signalling it opens the profile. Mirror that with a named group + `group_hover` overlay.
        let clickable = !info.group && info.person_id.is_some();
        let face_box = div()
            .id("dm-header-avatar")
            .gif_hover(hover_key)
            .relative()
            .size(px(32.0))
            .flex_none()
            .map(|b| if info.group { b.rounded(px(6.0)) } else { b.rounded_full() })
            .overflow_hidden()
            .child(face)
            .when(clickable, |b| {
                b.group("dm-header-avatar")
                    .cursor_pointer()
                    // React `DMHeader`: clicking the 1:1 avatar opens the centered profile modal
                    // (`open_profile_modal` resolves the open DM's participant itself).
                    .on_click(cx.listener(|this, _, _, cx| this.open_profile_modal(cx)))
                    .child(
                        // bg-black/0 → group-hover/avatar:bg-black/30
                        div()
                            .absolute()
                            .inset_0()
                            .rounded_full()
                            .bg(alpha(tw::black(), 0.0))
                            .group_hover("dm-header-avatar", |s| s.bg(alpha(tw::black(), 0.3))),
                    )
            });
        let effects = crate::profile_effects::visible(if info.group || info.bot || info.blocked { 0 } else { info.person_id.unwrap_or_default() });
        let portrait = gpui::uniform_scale(face_box, crate::profile_effects::portrait_scale(effects));
        let avatar = div().relative().size(px(32.)).flex_none().child(portrait)
            .children(crate::profile_effects::frame(effects, 32., playing)).when(
            !info.group && info.has_presence,
            |wrap| {
                wrap.child(
                    div()
                        .absolute()
                        .bottom(px(-2.0))
                        .right(px(-2.0))
                        .child(presence_badge(info.presence, info.mobile_online, 14.0, 2.0, surface)),
                )
            },
        );

        // ---- name row + second line ----
        let name_row = div()
            .flex()
            .items_center()
            .gap(px(6.0))
            .child(
                div()
                    .id("dm-header-name")
                    .min_w_0().truncate()
                    .text_size(px(14.0))
                    // React `text-sm` leading is 14px/20px; GPUI's default line box is phi()
                    // (~22.6px at 14px), which opens an extra gap above the status line. Pin it.
                    .line_height(px(20.0))
                    .font(crate::theme::inter(FontWeight::SEMIBOLD))
                    .text_color(Theme::text_primary())
                    .when(!info.group, |n| n.cursor_pointer().hover(|s| s.underline()))
                    .child(crate::name_style::name(info.person_id, info.title.clone()))
                    .when(!info.group, |name|name.on_click(cx.listener(|this,_,_,cx|{cx.stop_propagation();this.open_profile_modal(cx);}))),
            )
            .when(info.bot, |row| {
                row.children(info.person_id.filter(|_| !info.blocked).and_then(|id| self.bot_name_mark(id, "dm-header", 14., cx))).child(
                    div()
                        .flex()
                        .flex_none()
                        .items_center()
                        .gap(px(4.0))
                        .px(px(6.0))
                        .py(px(2.0))
                        .rounded(px(6.0))
                        .bg(alpha(tw::emerald_500(), 0.15))
                        .child(icon("icons/dm-app-badge.svg", 12.0, tw::emerald_400()))
                        .child(
                            div()
                                .text_size(px(9.0))
                                .font(crate::theme::inter(FontWeight::MEDIUM))
                                .text_color(tw::emerald_400())
                                .child(SharedString::from(crate::i18n::tr("userDetailsPopover.app"))),
                        ),
                )
            });

        // Second line: typing → playing → status word (1:1, non-bot); "N typing" for groups.
        let second: Option<AnyElement> = if info.group {
            info.typing.then(|| {
                let label = if info.typing_count <= 1 {
                    crate::i18n::format("dm.typingUser", &[("name", &info.typing_name)])
                } else {
                    crate::i18n::format("dm.typingCount", &[("count", &info.typing_count.to_string())])
                };
                div()
                    .flex()
                    .items_center()
                    .gap(px(4.0))
                    .text_size(px(12.0))
                    .line_height(px(16.0))
                    .text_color(tw::green_400())
                    .child(Self::typing_dots())
                    .child(SharedString::from(label))
                    .into_any_element()
            })
        } else if !info.bot {
            if info.typing {
                Some(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(4.0))
                        .text_size(px(12.0))
                        .line_height(px(16.0))
                        .text_color(tw::green_400())
                        .child(Self::typing_dots())
                        .child(SharedString::from(crate::i18n::tr("dm.typing")))
                        .into_any_element(),
                )
            } else if !info.activity_name.is_empty() {
                let (prefix, suffix) =
                    crate::i18n::tr("member.playing").split_once("{{name}}").unwrap_or_default();
                Some(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(4.0))
                        .text_size(px(12.0))
                        .line_height(px(16.0))
                        .text_color(tw::green_400())
                        .child(div().size(px(6.0)).rounded_full().bg(tw::green_500()))
                        .child(SharedString::from(format!("{prefix}{}{suffix}", info.activity_name)))
                        .into_any_element(),
                )
            } else if info.has_presence {
                let key = match info.presence {
                    1 => "dm.statusOnline",
                    2 => "dm.statusIdle",
                    3 => "dm.statusDnd",
                    _ => "dm.statusOffline",
                };
                Some(
                    div()
                        .text_size(px(12.0))
                        .line_height(px(16.0))
                        .text_color(Theme::text_tertiary())
                        .child(SharedString::from(crate::i18n::tr(key)))
                        .into_any_element(),
                )
            } else {
                None
            }
        } else {
            None
        };

        let left = div()
            .flex()
            .items_center()
            .gap(px(8.0))
            .child(avatar)
            .child(div().flex().flex_col().child(name_row).children(second));

        // ---- right action row ----
        let mut actions = div().flex().items_center().gap(px(2.0));
        let compact = info.compact;
        // Voice call (non-bot, callable): disabled while a call is starting, ringing or running (`isCallActive`).
        if info.can_call && !compact {
            let call_active = self.call.active();
            actions = actions.child(self.dm_header_button(
                "dm-header-call",
                "icons/solar-phone-bold.svg",
                crate::i18n::tr(if call_active { "dm.callOngoing" } else { "dm.voiceCall" }),
                false,
                false,
                (!call_active).then(|| Box::new(|this: &mut Self, cx: &mut Context<Self>| this.dm_call_start(cx)) as Box<dyn Fn(&mut Self, &mut Context<Self>) + 'static>),
                cx,
            ));
        }
        if info.group && !compact && self.owned_group_dm().is_some_and(|(dm, _)| dm.channel_id == info.channel_id) {
            actions = actions.child(self.dm_header_button(
                "dm-header-edit-group",
                "icons/solar-pen-new-round-bold.svg",
                crate::i18n::tr("dm.editGroup"),
                false,
                false,
                Some(Box::new(|this: &mut Self, cx| {
                    this.open_edit_group(cx);
                })),
                cx,
            ));
        }
        if !compact {
            actions = actions.children(self.conversation_settings_trigger(cx))
                .child(self.dm_notification_trigger(info.channel_id.clone(), cx));
        }
        actions = actions.child(self.pins_trigger(cx));
        // Profile-panel toggle (React `onToggleUserProfile`). Flips `HomeView::dm_profile_open`,
        // which `render_body`'s DM branch binds the right-hand profile panel's visibility to.
        let panel_open = info.profile_panel_open;
        if compact {
            actions = actions.child(Self::room_chat_close_key(false, cx));
        } else {
        actions = actions.child(self.dm_header_button(
            "dm-header-profile-toggle",
            "icons/solar-users-group-rounded-bold.svg",
            crate::i18n::tr(if panel_open { "dm.hideUserProfile" } else { "dm.showUserProfile" }),
            panel_open,
            false,
            Some(Box::new(|this: &mut Self, cx| {
                if this.search_visible() {
                    this.close_search(cx);
                    this.dm_profile_open = true;
                } else {
                    this.dm_profile_open = !this.dm_profile_open;
                }
                crate::dm_profile::pref::set_show_user_profile(this.dm_profile_open);
                cx.notify();
            })),
            cx,
        ));
        actions = actions.child(self.search_trigger(cx));
        }

        div()
            .h(px(57.0))
            .flex_none()
            .flex()
            .items_center()
            .justify_between()
            .gap(px(8.0))
            .mx(px(12.0))
            .mt(px(12.0))
            .px(px(12.0))
            .rounded(px(8.0))
            .bg(surface)
            .child(left)
            .child(actions)
            .into_any_element()
    }

    /// One channel header shared by regular chat and the floating voice chat.
    pub(crate) fn channel_chat_header(&mut self, prefix: &'static str, title: String, topic: Option<String>, cx: &mut Context<Self>) -> AnyElement {
        self.channel_chat_header_with(prefix, title, topic, Vec::new(), None, cx)
    }

    /// `channel_chat_header` with `extra` elements (a forum thread's status badges and subscribe button) between the
    /// title and the action keys, as React's `ChannelHeader` children.
    pub(crate) fn channel_chat_header_with(
        &mut self,
        prefix: &'static str,
        title: String,
        topic: Option<String>,
        extra: Vec<AnyElement>,
        custom_actions: Option<AnyElement>,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        // React `getChannelTypeIcon`: rules get the shield, forums the round chat, every other text channel the hash
        let open_channel = if self.has_server_preview() {
            self.discovery_sidebar().and_then(|sidebar| {
                let selected = sidebar.selected.as_deref()?;
                sidebar.categories.iter().flat_map(|c| &c.channels).find(|c| c.id == selected)
                    .map(|c| (c.channel_type.clone(), c.avatar_url.clone()))
            })
        } else if prefix == "#" {
            self.server.as_ref().and_then(|server| {
                let open = server.channel.as_deref()?;
                if let crate::home::Fetch::Ready(categories) = &server.channels {
                    categories
                        .iter()
                        .flat_map(|category| category.channels.iter())
                        .find(|row| row.id == open)
                        .map(|row| (row.channel_type.clone(), row.avatar_url.clone().filter(|url| !url.is_empty())))
                } else {
                    None
                }
            })
        } else {
            None
        };
        // a forum has neither pins nor search; its member toggle is disabled while a topic sits in the side panel
        let is_forum = open_channel.as_ref().is_some_and(|(kind, _)| kind == "forum");
        let thread_in_panel = self.thread_split().is_some() || is_forum
            && self.server.as_ref().and_then(|state| state.forum.as_ref()).is_some_and(|forum| forum.post.is_some());
        let announcement = open_channel.as_ref().is_some_and(|(kind, _)| kind == "announcement") && custom_actions.is_none() && !self.has_server_preview();
        let actions = if self.has_server_preview() {
            None
        } else {
            custom_actions.or_else(|| self.channel_header_actions(is_forum, thread_in_panel, cx))
        };
        let kind_icon = match open_channel.as_ref().map(|(kind, _)| kind.as_str()) {
            Some("rules") => "icons/solar-shield-bold-duotone.svg",
            Some("forum") => "icons/solar-chat-round-bold-duotone.svg",
            Some("app") => "icons/solar-widget-bold-duotone.svg",
            Some(kind @ ("announcement" | "stage")) => crate::server::channel_type_icon(kind),
            Some("voice") | Some("stream") => "icons/solar-volume-loud-bold-duotone.svg",
            _ if prefix == "#" => "icons/lucide-hash.svg",
            _ => "icons/solar-volume-loud-bold-duotone.svg",
        };
        let channel_picture = open_channel.and_then(|(_, avatar)| avatar);
        let tile = match channel_picture.as_deref() {
            // the channel picture with the type badge at its corner (`size-[1.875rem]`, badge `size-4`, -bottom-1.5 -right-1.5)
            Some(url) => div()
                .relative()
                .size(px(30.0))
                .flex_none()
                .child(self.avatar_shaped(Some(url), &title, 30.0, 12.0, Some(4.0), cx))
                .child(
                    div()
                        .absolute()
                        .bottom(px(-6.0))
                        .right(px(-6.0))
                        .size(px(16.0))
                        .rounded(px(4.0))
                        .bg(Theme::surface_raised())
                        .border_1()
                        .border_color(Theme::surface_raised())
                        .flex()
                        .items_center()
                        .justify_center()
                        .child(icon(kind_icon, 10.0, Theme::text_tertiary())),
                )
                .into_any_element(),
            None => div()
                .size(px(30.0))
                .flex_none()
                .flex()
                .items_center()
                .justify_center()
                .rounded(px(4.0))
                .bg(alpha(Theme::surface_inset(), 0.5))
                .child(icon(kind_icon, 16.0, Theme::text_tertiary()))
                .into_any_element(),
        };
        let topic = topic.as_deref().filter(|topic| !topic.trim().is_empty());
        let has_topic = topic.is_some();
        // ChannelHeaderBar (Slint) / ChannelHeader (React): h-[57px] mx-3 mt-3 px-3, a 30px
        // icon tile, the name (16px semibold) and the topic after a small dot.
        div()
            .h(px(57.0))
            .flex_none()
            .flex()
            .items_center()
            .gap(px(10.0))
            .mx(px(12.0))
            .mt(px(12.0))
            .px(px(12.0))
            .rounded(px(8.0))
            .bg(Theme::surface_raised())
            .when(self.has_discovery_guest(), |header| header.child(
                div().flex_none().debug_selector(|| "guest-back".into()).child(
                    crate::ui::IconButton::new("visitor-back", "icons/solar-arrow-left-linear.svg")
                        .tooltip(crate::i18n::tr("discoverGuest.back"))
                        .on_click(cx.listener(|this, _, _, cx| this.close_discovery_guest(cx))),
                )
            ))
            .child(
                div()
                    .id("channel-topic-trigger")
                    .debug_selector(|| "channel-header-title".into())
                    .flex_1()
                    .min_w(px(0.0))
                    .flex()
                    .items_center()
                    .gap(px(10.0))
                    .when(has_topic && !self.has_server_preview(), |header| {
                        header.cursor_pointer().on_click(cx.listener(|this, _, _, cx| {
                            this.open_channel_topic(cx);
                        }))
                    })
                    .child(tile)
                    .child(
                        div()
                            .min_w_0()
                            .truncate()
                            .when(has_topic, |title| title.max_w(gpui::relative(0.65)))
                            .text_size(px(16.0))
                            .font(crate::theme::inter(FontWeight::SEMIBOLD))
                            .text_color(Theme::text_secondary())
                            .child(SharedString::from(title)),
                    )
                    .when(has_topic, |header| header.child(div().size(px(6.0)).flex_none().rounded_full().bg(Theme::surface_inset())))
                    .children(topic.map(|topic| {
                        div()
                            .flex_1()
                            .min_w(px(0.0))
                            .truncate()
                            .text_size(px(14.0))
                            .font(crate::theme::inter(FontWeight::MEDIUM))
                            .text_color(Theme::text_muted())
                            .child(crate::server::channel_topic_preview(topic))
                    })),
            )
            .children(extra)
            .when(announcement, |header| header.relative().child(self.announcement_width(cx)).children(self.announcement_follow(false, cx)))
            .children(actions)
            .into_any_element()
    }

    pub(crate) fn chat_panel_frame(header: AnyElement) -> gpui::Div {
        div()
            .flex_1()
            .min_w(px(0.0))
            .h_full()
            .flex()
            .flex_col()
            .bg(Theme::surface_base())
            .child(header)
    }

    /// Title bar and scrolling message list. `messages` is `None` while loading.
    #[allow(clippy::too_many_arguments)]
    pub fn chat_pane(
        &mut self,
        prefix: &'static str,
        title: String,
        placeholder: String,
        side_panel: Option<AnyElement>,
        items: Option<ChatRows>,
        meta: ChatMeta,
        error: Option<String>,
        list_state: ListState,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        self.composer
            .update(cx, |input, cx| input.set_placeholder(placeholder, cx));
        self.sync_announcement(cx);
        let header = if self.selecting_messages() {
            self.message_selection_header(true, cx)
        } else {
            self.channel_chat_header(prefix, title, meta.welcome_topic.clone(), cx)
        };
        // The header spans the chat and the member/search panel beneath it.
        let not_in_list = self.not_in_list_bar(cx);
        let split = self.thread_split();
        // Pressing anything of the channel makes it the chat in use again while a thread is open beside it.
        let header = match split.as_ref().map(|(parent, _)| parent.clone()) {
            Some(parent) => div().flex_none().w_full().flex().flex_col()
                .capture_any_mouse_down(cx.listener(move |this, _, _, cx| { this.activate_pane(&parent, cx); }))
                .child(header).into_any_element(),
            None => header,
        };
        let covered = self.thread_covers_channel();
        let body = (!covered).then(|| {
            let body = self.chat_body(items, meta, error, list_state, cx);
            let card = div()
                .id("channel-chat-card")
                .debug_selector(|| "channel-chat-card".into())
                .flex_1()
                .min_w(px(0.0))
                .m(px(12.0))
                .flex()
                .flex_col()
                .overflow_hidden()
                .rounded(px(8.0))
                .bg(Theme::surface_raised())
                .relative()
                .child(body);
            let Some((parent, _)) = split.clone() else { return card };
            let dropped = parent.clone();
            card.mr_0()
                .rounded(px(12.0))
                .capture_any_mouse_down(cx.listener(move |this, _, _, cx| { this.activate_pane(&parent, cx); }))
                .on_drop(cx.listener(move |this, files: &gpui::ExternalPaths, _, cx| this.drop_in_pane(&dropped, files, cx)))
        });
        let row = div()
            .flex_1()
            .min_h(px(0.0))
            .min_w_0()
            .relative()
            .flex()
            .when(split.is_some(), |row| self.thread_resize_area(row, cx).overflow_hidden())
            .child(self.thread_space_probe(cx))
            .children(body)
            .children(side_panel);
        Self::chat_panel_frame(header)
            .children(not_in_list)
            .child(row)
            .into_any_element()
    }

    /// The "replying to" / "editing" bar inside the input box (React `MessageInput`: `text-xs p-2
    /// border-b border-border-strong/50`, a blue icon + label, the target, and the close button).
    fn compose_bar(&mut self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let close = |cx: &mut Context<Self>| {
            div()
                .id("cancel-compose")
                .size(px(24.0))
                .flex()
                .flex_none()
                .items_center()
                .justify_center()
                .rounded(px(6.0))
                .cursor_pointer()
                .text_color(Theme::text_tertiary())
                .hover(|style| style.text_color(Theme::text_secondary()))
                .child(icon("icons/lucide-x.svg", 16.0, Theme::text_tertiary()))
                .on_click(cx.listener(|this, _, _, cx| this.cancel_compose(cx)))
        };
        let bar = div()
            .flex()
            .items_center()
            .justify_between()
            .gap(px(8.0))
            .p(px(8.0))
            .text_size(px(12.0))
            .border_b_1()
            .border_color(alpha(Theme::border_strong(), 0.5));
        if self.editing.is_some() {
            return Some(
                bar.child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(8.0))
                        .child(icon("icons/solar-pen-bold-duotone.svg", 18.0, tw::blue_400()))
                        .child(
                            div()
                                .font(crate::theme::inter(FontWeight::MEDIUM))
                                .text_color(tw::blue_300())
                                .child(SharedString::from(crate::i18n::tr("chat.editingMessage"))),
                        ),
                )
                .child(close(cx))
                .into_any_element(),
            );
        }
        let reply = self.reply.clone()?;
        let mention = self.mention_on_reply;
        // React `renderComposerReplyPreview`: the quoted text with its server emoji (14px), mentions and
        // markdown on one clipped line.
        let quoted = if reply.content.trim().is_empty() {
            reply.snippet.clone()
        } else {
            truncate_reply_text(&reply.content, 80).split('\n').map(str::trim).filter(|line| !line.is_empty()).collect::<Vec<_>>().join(" ")
        };
        let mentions = text::mentions_of(&reply.mentions);
        let style = text::Style { size: 12.0, color: Theme::text_secondary(), flat_headers: true, ..text::Style::body() };
        let words = text::render_sized(self, cx, &format!("compose-reply-{}", reply.id), &quoted, &mentions, style, Some(14.0));
        Some(
            bar.child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .items_center()
                    .gap(px(8.0))
                    .child(icon("icons/solar-reply-bold-duotone.svg", 18.0, tw::blue_400()))
                    .child(
                        div()
                            .flex_none()
                            .font(crate::theme::inter(FontWeight::MEDIUM))
                            .text_color(tw::blue_300())
                            .child(SharedString::from(crate::i18n::tr("chat.replyingTo"))),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .h(px(16.0))
                            .overflow_hidden()
                            .flex()
                            .flex_wrap()
                            .items_center()
                            .text_color(Theme::text_secondary())
                            .child(div().flex_none().child(SharedString::from(format!("{}: ", reply.author))))
                            .children(words),
                    ),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(6.0))
                    .flex_none()
                    .when(!reply.is_own, |row| {
                        row.child(
                            div()
                                .id("mention-on-reply")
                                .size(px(24.0))
                                .flex()
                                .items_center()
                                .justify_center()
                                .rounded(px(6.0))
                                .cursor_pointer()
                                .text_size(px(14.0))
                                .font(crate::theme::inter(FontWeight::BOLD))
                                .when(mention, |b| {
                                    b.text_color(tw::blue_400())
                                        .bg(alpha(tw::blue_500(), 0.15))
                                        .border_1()
                                        .border_color(alpha(tw::blue_500(), 0.4))
                                        .hover(|s| s.bg(alpha(tw::blue_500(), 0.25)))
                                })
                                .when(!mention, |b| {
                                    b.text_color(alpha(Theme::text_tertiary(), 0.5))
                                        .hover(|s| s.bg(Theme::surface_inset()).text_color(Theme::text_secondary()))
                                })
                                .child("@")
                                .simple_tooltip_at(
                                    format!("mention-on-reply-tip-{}-{mention}", reply.id),
                                    [crate::i18n::tr(if mention { "chat.mentionOnReplyOn" } else { "chat.mentionOnReplyOff" })],
                                    crate::ui::tooltip::Side::Top,
                                )
                                .on_click(cx.listener(|this, _, _, cx| this.toggle_mention_on_reply(cx))),
                        )
                    })
                    .child(close(cx)),
            )
            .into_any_element(),
        )
    }

    /// One 5.5-sized composer action (React `p-1.5 rounded-md`, tertiary, lifting to secondary on a
    /// surface-inset hover; `accent` is the send button's accent-subtle hover).
    fn composer_button(id: &'static str, svg: &'static str, size: f32, accent: bool) -> gpui::Stateful<gpui::Div> {
        crate::ui::Button::frame(id)
            .debug_selector(move || id.into())
            .p(px(6.0))
            .flex()
            .flex_none()
            .items_center()
            .justify_center()
            .rounded(px(6.0))
            .cursor_pointer()
            .when(accent, |b| b.hover(|s| s.bg(Theme::accent_subtle())))
            .when(!accent, |b| b.hover(|s| s.bg(Theme::surface_inset())))
            .child(icon(svg, size, if accent { Theme::accent_primary_text() } else { Theme::text_tertiary() }))
    }

    /// Shared message composer with inline emoji, attachment/emoji/GIF pickers and voice recording.
    pub(super) fn composer_box(
        &mut self,
        bar: Option<AnyElement>,
        mut jump_button: Option<AnyElement>,
        cx: &mut Context<Self>,
    ) -> (AnyElement, Option<AnyElement>) {
        if let Some(banner) = self.composer_restricted_banner(cx) {
            return (banner, jump_button);
        }
        let text = self.composer.read(cx).text();
        let limit = self.composer_message_limit();
        let count = text.encode_utf16().count();
        let too_many_bytes = crate::chat::emoji::to_shortcodes(text).len() > limit * 4;
        let over_limit = count > limit || too_many_bytes;
        let mut emoji_urls = std::collections::HashMap::new();
        for (at, _) in text.match_indices('<') {
            let Some((id, animated, _)) = crate::chat::emoji::guild_emoji(&text[at..]) else { continue };
            if let Some(row) = self.stores.guild_emojis.values().find_map(|guild| guild.get(id)) {
                if row["available"].as_bool() == Some(false) { continue; }
                if let Some(url) = row["image_url"].as_str().filter(|url| !url.is_empty()) {
                    emoji_urls.insert(id.to_owned(), (url.to_owned(), row["animated"].as_bool().unwrap_or(animated) || crate::media::is_gif(url)));
                }
            }
        }
        self.composer.update(cx, |input, _| input.set_inline_emoji_urls(emoji_urls));
        let mention_labels = self.composer_mentions(self.composer.read(cx).text());
        self.composer.update(cx, |input, _| input.set_mention_labels(mention_labels));
        let has_text = !self.composer.read(cx).text().trim().is_empty() || self.open_scope().and_then(|(_,channel)|self.composer_attachments.get(&channel)).is_some_and(|files|!files.is_empty());
        let focus = gpui::Focusable::focus_handle(self.composer.read(cx), cx);
        let editor_focus = focus.clone();
        let sending = self.open_scope().and_then(|(_, channel)| self.message_ui.composer_sending.get(&channel));
        let progress = sending.and_then(|progress| progress.as_ref())
            .map(|progress| progress.load(std::sync::atomic::Ordering::Relaxed));
        let sending = sending.is_some();
        let send_disabled = over_limit || sending || self.composer_retry_remaining().is_some();
        let send = Self::composer_button("composer-send", "icons/solar-plain-bold-duotone.svg", 20.0, true)
            .when(send_disabled, |button| button.opacity(0.5))
            .when(!send_disabled, |button| button.on_click(cx.listener(|this, _, _, cx| this.send(cx))));
        use crate::chat::emoji_picker::{Mode, Source};
        let compact_picker = self.message_ui.compact_composer_picker;
        let picker_mode = self.message_ui.emoji_picker.as_ref().filter(|_| !crate::ui::anchor::muted()).filter(|p| matches!(p.source, Source::Compose)).map(|p| p.mode);
        // The single trigger toggles the whole picker, including an open GIF or sticker tab.
        let trigger_mode = if compact_picker { picker_mode.unwrap_or(Mode::Emoji) } else { Mode::Emoji };
        let emoji_open = picker_mode == Some(trigger_mode);
        let sticker_open = picker_mode == Some(Mode::Stickers);
        let gif_open = picker_mode == Some(Mode::Gif);
        let (expiry_active, expiry_label) = self.composer_expiry_label();
        let expiry_ink = if expiry_active { Theme::accent_primary_text() } else { Theme::text_tertiary() };
        let expiry = div().id("composer-expiry").relative().h(px(32.0)).px(px(6.0)).rounded(px(6.0))
            .flex().items_center().gap(px(4.0)).cursor_pointer()
            .child(crate::ui::anchor::surface_probe("composer-expiry-bounds"))
            .hover(|style| style.bg(Theme::surface_inset()))
            .child(icon("icons/solar-hourglass-bold.svg", 22.0, expiry_ink))
            .when(expiry_active, |button| button.child(div().max_w(px(96.0)).truncate().text_size(px(13.0)).font(crate::theme::inter(gpui::FontWeight::MEDIUM))
                .text_color(expiry_ink).child(expiry_label.clone())))
            .simple_tooltip("composer-expiry-title", format!("{}: {expiry_label}", crate::i18n::tr("messageExpiry.title")))
            .on_click(cx.listener(|this, _, window, cx| this.show_expiry_menu(window, cx)));
        let tail: AnyElement = if sending {
            // React `MessageInput`: a `size-5` ring (r=8, stroke 2, track at 20 %) that fills with the
            // upload progress, spinning on its own while the progress is unknown
            let ring: AnyElement = match progress {
                Some(value) => upload_ring(value, Theme::text_muted()),
                None => crate::ui::spinner("composer-send-spinner", 20.0, Theme::text_muted()).into_any_element(),
            };
            div().size(px(32.0)).flex_none().flex().items_center().justify_center().child(ring).into_any_element()
        } else if has_text {
            send.into_any_element()
        } else {
            Self::composer_button("composer-mic", "icons/solar-microphone-bold.svg", 20.0, false)
                .on_click(cx.listener(|this, _, _, cx| { cx.stop_propagation(); this.start_voice_recording(cx); }))
                .into_any_element()
        };
        if let Some(bar) = self.voice_recorder_bar(cx) {
            return (bar, jump_button);
        }
        let command_input = self.composer_command_input(cx);
        let autocomplete = self.composer_autocomplete_layer(cx);
        let command_suggestions = self.composer_command_suggestions(cx);
        let suggestions = command_suggestions.or(autocomplete).map(|dropdown| {
            div().absolute().bottom(gpui::relative(1.0)).left_0().right_0().mb(px(8.0))
                .flex().flex_col().gap(px(8.0))
                .children(jump_button.take().map(|button| div().flex().justify_center().child(button)))
                .child(dropdown)
        });
        // Voice chat can resize independently of the window. Match MessageInput's 480px
        // breakpoint, including the two 1px borders, and redraw only when crossing it.
        let home = cx.entity();
        let pane = self.open_scope().map(|(_, channel)| channel);
        let measure = gpui::canvas(
            move |bounds, _, cx| {
                let compact = bounds.size.width + px(2.0) < px(480.0);
                if compact != compact_picker {
                    home.update(cx, |this, cx| {
                        this.in_pane(pane.as_deref(), |this| this.message_ui.compact_composer_picker = compact);
                        cx.notify();
                    });
                }
            },
            |_, _, _, _| {},
        ).absolute().inset_0();
        let composer = div()
            .id("composer-box")
            .debug_selector(|| "composer-box".into())
            .w_full()
            .min_w_0()
            .track_focus(&focus)
            .capture_action(cx.listener(|this, _: &crate::input::Paste, window, cx| this.paste_composer_attachment(window, cx)))
            .relative()
            .child(measure)
            .children(self.tour_probe(crate::app_tour::Target::Messages))
            .flex()
            .flex_col()
            .rounded(px(12.0))
            // GPUI adds the raised gradient to theme borders in dark mode.
            .border_1()
            .border_color(Theme::border_subtle())
            .bg(Theme::surface_overlay())
            .children(bar)
            .children(self.composer_formatting_toolbar(cx))
            .children(suggestions)
            .child(
                div()
                    .w_full()
                    .min_w_0()
                    .flex()
                    .items_center()
                    .gap(px(4.0))
                    .p(px(8.0))
                    .child(Self::composer_button("composer-attach", "icons/solar-paperclip-bold-duotone.svg", 22.0, false).relative().child(crate::ui::anchor::surface_probe("composer-attach")).on_click(cx.listener(|this,_,window,cx|{cx.stop_propagation();this.show_composer_attachments(window,cx);})))
                    // Reserve the buttons' real widths through flex layout; the shared editor
                    // wraps and grows inside the remaining space without per-screen padding.
                    .child(div().id("composer-editor").flex().flex_col().flex_1().min_w_0()
                        .min_h(px(32.0)).justify_center().overflow_hidden().cursor_text()
                        .when(command_input.is_none(), |editor| editor
                            .on_mouse_down(gpui::MouseButton::Left, move |_, window, cx| {
                                window.focus(&editor_focus);
                                cx.stop_propagation();
                            })
                            .child(self.composer.clone()))
                        .children(command_input))
                    .child(
                        Self::composer_button("composer-emoji", "icons/solar-emoji-funny-circle-bold.svg", 22.0, emoji_open)
                            .when(emoji_open, |b| b.bg(Theme::accent_subtle()))
                            .relative()
                            .child(crate::ui::anchor::surface_probe("composer-emoji"))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                cx.stop_propagation();
                                this.toggle_composer_picker(trigger_mode, cx);
                            })),
                    )
                    .when(!compact_picker, |row| row.child(
                        Self::composer_button("composer-gif", "icons/icon-gif.svg", 24.0, gif_open)
                            .when(gif_open, |b| b.bg(Theme::accent_subtle()))
                            .on_click(cx.listener(|this, _, _, cx| {
                                cx.stop_propagation();
                                this.toggle_composer_picker(Mode::Gif, cx);
                            })),
                    ))
                    .when(!compact_picker && self.editing.is_none() && !sending && self.message_channel_permission(crate::permissions::SEND_STICKERS), |row| row.child(
                        Self::composer_button("composer-stickers", "icons/sticker.svg", 22.0, sticker_open)
                            .when(sticker_open, |b| b.bg(Theme::accent_subtle()))
                            .on_click(cx.listener(|this, _, _, cx| {
                                cx.stop_propagation();
                                this.toggle_composer_picker(Mode::Stickers, cx);
                            })),
                    ))
                    .when(self.editing.is_none() && !sending, |row| row.child(expiry.flex_none()))
                    .child(tail),
            )
            .when(count > limit * 4 / 5 || over_limit, |composer| {
                let error = if too_many_bytes { "chat.upload.tooLongBytes" } else { "chat.upload.tooLong" };
                composer.child(div().flex().justify_end().gap(px(4.0)).px(px(12.0)).pb(px(4.0))
                    .text_size(px(12.0)).text_color(if over_limit { Theme::danger() } else { Theme::text_muted() })
                    .child(format!("{count}/{limit}"))
                    .when(over_limit, |counter| counter.child(crate::i18n::tr(error))))
            })
            .into_any_element();
        (composer, jump_button)
    }

    /// Floating DM header above a row with the chat and optional profile card.
    /// The enclosing shell's `surface_base` shows through the gaps between cards.
    #[allow(clippy::too_many_arguments)]
    pub fn dm_floating(
        &mut self,
        placeholder: String,
        header: DmHeaderInfo,
        items: Option<ChatRows>,
        meta: ChatMeta,
        error: Option<String>,
        list_state: ListState,
        profile: Option<AnyElement>,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        self.composer
            .update(cx, |input, cx| input.set_placeholder(placeholder, cx));
        let header_copy = header.clone();
        let header = self.dm_header(header, cx);
        let call_panel = self.dm_call_panel(cx);
        let fullscreen_call = self.voice.panel.fullscreen && self.voice.panel.chat_open && self.dm_call_channel().is_some();
        self.shape_conversation_card(fullscreen_call, call_panel.is_some());
        let body = self.chat_body(items, meta, error, list_state, cx);
        // a call that is fullscreen takes the chat into its own layer, beside the room
        let (body, fullscreen_body) = if fullscreen_call {
            (div().into_any_element(), Some(body))
        } else {
            self.voice.panel.fullscreen_chat = None;
            (body, None)
        };
        if let Some(chat_body) = fullscreen_body {
            // the DM's own header card, with the close key at its far right
            let mut compact = header_copy;
            compact.compact = true;
            let head = self.dm_header(compact, cx);
            self.voice.panel.fullscreen_chat = Some(self.voice_chat_panel(head, chat_body, cx));
        }

        let chat_card = div()
            .flex_1()
            .min_w(px(0.0))
            .min_h(px(0.0))
            .m(px(12.0))
            .flex()
            .flex_col()
            .overflow_hidden()
            .rounded(px(8.0))
            .bg(Theme::surface_raised())
            .children(call_panel)
            .child(div().flex_1().min_h(px(0.0)).flex().flex_col().child(body));

        // Floating header card (mx-3 mt-3), then chat card (m-3) + profile card row.
        // The header's mt-3 and the chat card's mt-3 leave a ~12px vertical gap between them,
        // both left-aligned at 12px; outer surface_base shows through all gaps.
        div()
            .flex_1()
            .min_w(px(0.0))
            .h_full()
            .flex()
            .flex_col()
            .bg(Theme::surface_base())
            .child(header)
            .child(
                div()
                    .flex_1()
                    .min_h(px(0.0))
                    .w_full()
                    .flex()
                    .overflow_hidden()
                    .child(chat_card)
                    .children(profile),
            )
            .into_any_element()
    }

    /// The virtualized message list plus the composer, with no header and no outer background.
    /// Shared by `chat_pane` (server channels) and the DM floating layout (`render_body`), which
    /// supply their own header strip and wrap this in a rounded card.
    ///
    /// The message area is a variable-height GPUI `list()` driven by the persistent `list_state`
    /// (`ListAlignment::Bottom`, kept on `ServerState`/`DmState`). It measures and paints only the
    /// viewport's items, so a 1000+ message channel costs the same as a short one. Each row owns
    /// its true height (markdown wrap, images, replies, reactions), which `uniform_list` could not
    /// do. Smooth wheel scrolling comes for free from the vendored `list.rs` patch (it eases wheel
    /// notches through the shared `div::smooth_scroll` module, same as the home sidebar's dm-list).
    ///
    /// The list is `reset` only when the item COUNT changes (channel switch or a new message); with
    /// Bottom alignment a reset sticks the view to the newest message, reproducing the old
    /// `scroll_to_bottom()` behaviour. A data-only re-render (presence/typing/edit) leaves the
    /// count unchanged, so measured heights and scroll position survive untouched.
    /// Size the virtualized `list_state` to `items` so the on-screen message does NOT jump when
    /// older messages are prepended. This is the heart of scroll-anchored pagination:
    ///
    /// - A channel/DM switch or anything that is NOT a front-prepend → `reset` (Bottom alignment
    ///   sticks the view to the newest message, like the first load).
    /// - Older messages prepended (the first message id changed while the previous first message is
    ///   still present) → `splice(0..0, added)`. The vendored `ListState::splice` shifts the scroll
    ///   anchor's `item_ix` by the inserted count and leaves its `offset_in_item` untouched, so the
    ///   viewport stays pinned to the same message while the list grows upward.
    /// - A plain append (new message at the bottom) or an in-place data change → size by a trailing
    ///   `splice`/`reset` on count change only (never every frame — a reset drops one paint of
    ///   wheel events, which is what stutters the scroll).
    ///
    /// Returns whether the current state is near the top (first few items visible) and more older
    /// messages exist, so the caller can kick off `load_older_messages`.
    pub(crate) fn sync_chat_list(rows: &ChatRows, own_id: Option<&str>, pagination: &mut crate::home::Pagination, list_state: &ListState) {
        let items = &rows.items;
        let first_index = items.iter().position(|item| item.message_index().is_some());
        let first_id = first_index.and_then(|index| rows.message_id(&items[index]));
        let new_count = items.len();
        let new_keys: Vec<u64> = items.iter().map(|item| rows.item_key(item)).collect();

        if pagination.synced_epoch != Some(pagination.epoch) {
            // The messages were REPLACED, not edited: a channel/DM switch, a fresh first page
            // (also "jump to newest"), or an "around" page for a jump. Whatever the item count is
            // (two 50-message pages often have the SAME count) the old measured heights and the old
            // scroll anchor belong to other messages, so start from scratch. `reset` leaves the
            // list following the newest message; the unread divider or a jump target then moves it.
            pagination.synced_epoch = Some(pagination.epoch);
            list_state.reset(new_count);
            if pagination.jump.is_none() && std::mem::take(&mut pagination.reveal_marker) {
                // React keeps the first unread message in view: the list opens at the divider.
                // Only a load that really marked one asks for this, so a stale marker can never
                // pull the view away from the bottom after "jump to newest".
                if let Some(marker) = items.iter().position(|item| matches!(item, ChatItem::NewMessages { .. })) {
                    list_state.scroll_to(gpui::ListOffset { item_ix: marker, offset_in_item: px(0.0) });
                }
            }
        } else if pagination.last_keys != new_keys {
            Self::apply_list_changes(rows, own_id, pagination, list_state, &new_keys);
        }

        pagination.preserve_tail = false;
        pagination.last_keys = new_keys;
        if pagination.last_first_id.as_deref() != first_id {
            pagination.last_first_id = first_id.map(str::to_owned);
        }
        pagination.last_first_index = first_index.unwrap_or(0);
        let last_id = items.iter().rev().find_map(|item| rows.message_id(item));
        if pagination.last_last_id.as_deref() != last_id {
            pagination.last_last_id = last_id.map(str::to_owned);
        }
        pagination.last_item_count = new_count;
        if let Some(target) = pagination.jump.as_ref() {
            if let Some(index) = items.iter().position(|item| rows.message_id(item) == Some(target.as_str())) {
                // Index-anchored, so it does not depend on the heights of rows that were never
                // measured (`scroll_to_reveal_item` sums those as zero and lands somewhere else).
                // A target that is already fully on screen stays where it is.
                let on_screen = list_state.bounds_for_item(index).is_some_and(|bounds| {
                    let view = list_state.viewport_bounds();
                    bounds.top() >= view.top() && bounds.bottom() <= view.bottom()
                });
                if !on_screen {
                    list_state.scroll_to(gpui::ListOffset { item_ix: index, offset_in_item: px(0.0) });
                }
                pagination.highlight = pagination.jump.take().map(|id| (id, std::time::Instant::now()));
            }
        }
    }

    /// The rows changed but it is still the same conversation: older messages were prepended,
    /// something arrived at the end, or a row in between appeared/vanished (a deleted or expired
    /// message, the unread divider, a date separator). The list is told exactly which rows changed
    /// so the vendored `splice` keeps the reader's anchor; a blanket `reset` would snap to the newest
    /// message and lose the position.
    fn apply_list_changes(rows: &ChatRows, own_id: Option<&str>, pagination: &crate::home::Pagination, list_state: &ListState, new_keys: &[u64]) {
        let items = &rows.items;
        let old_keys = &pagination.last_keys;
        let (old_len, new_len) = (old_keys.len(), new_keys.len());
        if list_state.item_count() != old_len {
            // The list and our record of it disagree (should not happen): rebuild rather than guess.
            list_state.reset(new_len);
            return;
        }

        // A message sent from this client always pulls the view back to the newest message, even
        // when the user was scrolled away reading history (React's "own message ⇒ follow" rule).
        // Only messages after the previous newest message can be genuine appends.
        let previous_tail = pagination.last_first_id.as_ref().and_then(|_| {
            pagination.last_last_id.as_deref().and_then(|id| {
                items.iter().rposition(|item| rows.message_id(item) == Some(id))
            })
        });
        let own_append = !pagination.preserve_tail && previous_tail.is_some_and(|tail| own_id.is_some_and(|me| {
            items[tail + 1..].iter().any(|item| rows.is_by(item, me))
        }));
        let at_bottom = !pagination.preserve_tail && list_state.is_at_bottom(px(4.0));
        if pagination.preserve_tail {
            list_state.scroll_to(list_state.logical_scroll_top());
        }

        let prefix = old_keys.iter().zip(new_keys).take_while(|(a, b)| a == b).count();
        let suffix = old_keys[prefix..].iter().rev().zip(new_keys[prefix..].iter().rev()).take_while(|(a, b)| a == b).count();
        let changed_front = prefix == 0;
        let changed_tail = suffix == 0;

        if changed_front && changed_tail && old_len > 0 && new_len > 0 {
            // Both ends moved in the same frame (e.g. an older page and a realtime message). Keep the
            // reader on the previous first message, then reconcile the tail by count.
            let old_anchor = pagination.last_first_index;
            let new_anchor = pagination.last_first_id.as_deref()
                .and_then(|previous| items.iter().position(|item| rows.message_id(item) == Some(previous)));
            match new_anchor {
                Some(new_anchor) if old_anchor <= old_len => {
                    if !own_append { list_state.scroll_to(list_state.logical_scroll_top()); }
                    list_state.splice(0..old_anchor, new_anchor);
                    let count = list_state.item_count();
                    if new_len > count {
                        list_state.splice(count..count, new_len - count);
                    } else if new_len < count {
                        list_state.splice(new_len..count, 0);
                    }
                    if own_append || at_bottom { list_state.scroll_to_bottom(); }
                }
                _ => list_state.reset(new_len),
            }
            return;
        }

        let removed = old_len - prefix - suffix;
        let added = new_len - prefix - suffix;
        if changed_front && !own_append {
            // History/loading rows preserve the reader anchor rather than enabling bottom-follow just
            // because the previous list was near its end.
            list_state.scroll_to(list_state.logical_scroll_top());
        }
        list_state.splice(prefix..prefix + removed, added);
        if changed_tail && new_len > old_len && (own_append || at_bottom) {
            list_state.scroll_to_bottom();
        }
    }

    /// Whether the open list is near the top with older messages still to load — the render-time
    /// trigger that mirrors React's `scrollOffset < 300 && has_next`. The anchor item index (the
    /// MEASURED-space scroll position) is small only near the top, so a low index plus `has_more`
    /// means we should fetch the next older page.
    pub(crate) fn near_top_wants_older(pagination: &crate::home::Pagination, list_state: &ListState) -> bool {
        pagination.has_more
            && !pagination.loading_older
            && pagination.oldest_cursor.is_some()
            // item_ix is the anchor (first partially visible) item; <= 4 ≈ within ~300px of the top
            // for typical row heights, a bit before the actual top like the web's 300px pre-trigger.
            && list_state.logical_scroll_top().item_ix <= 4
    }

    pub(crate) fn chat_body(
        &mut self,
        items: Option<ChatRows>,
        meta: ChatMeta,
        error: Option<String>,
        list_state: ListState,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let failed_sends = self.failed_send_rows(cx);
        let pending_without_history = if items.is_none() && self.can_read_chat_history() {
            self.open_scope().and_then(|(_, channel)| self.message_ui.pending_messages.get(&channel))
                .map(|pending| Self::build_chat_items(&[], pending, chrono::Local::now()).0)
                .unwrap_or_default()
        } else {
            Vec::new()
        };
        let dm_privacy = self.own_dm_privacy_banner(cx);
        let has_privacy_banner = dm_privacy.is_some();
        let around_history = self.server.as_ref().map(|s|s.pagination.around_history).or_else(||self.dm.as_ref().map(|s|s.pagination.around_history)).unwrap_or(false);
        let can_read_history = self.can_read_chat_history();
        if can_read_history { self.update_expiry_clock(cx); }
        let typing = if can_read_history { self.active_typing_users() } else { Vec::new() };
        if can_read_history && items.is_some() {
            if let Some(scope) = self.open_scope().filter(|(guild, channel)| around_history || self.unread.channel(channel).unread > 0 || (guild.is_none() && self.auth.window_active)) {
                // A splice adds unmeasured rows whose height is initially zero.
                // Check the actual tail after layout before paging or clearing unread.
                let view = cx.weak_entity();
                let list = list_state.clone();
                cx.defer(move |cx| {
                    let count = list.item_count();
                    let viewport = list.viewport_bounds();
                    if count == 0 || viewport.size.height <= px(0.) { return; }
                    // A bottom-aligned list follows its tail with an anchor *past*
                    // the last row. In that state bounds_for_item returns None even
                    // for a fully visible short page. Keep paging across a real gap.
                    let following_tail = list.logical_scroll_top().item_ix == count;
                    if around_history && following_tail {
                        if !list.is_at_bottom(px(150.)) { return; }
                    } else {
                        let Some(last) = list.bounds_for_item(count - 1) else { return };
                        let tolerance = px(if around_history { 150.0 } else { 4.0 });
                        if scope.0.is_none() && !around_history {
                            if last.top() >= viewport.bottom() || last.bottom() <= viewport.top() || last.size.height <= px(0.0) { return; }
                        } else if last.bottom() > viewport.bottom() + tolerance || !list.is_at_bottom(tolerance) { return; }
                    }
                    let _ = view.update(cx, |view, cx| view.in_pane(Some(&scope.1), |view| {
                        if view.open_scope().as_ref() != Some(&scope) { return; }
                        if around_history {
                            view.load_newer_messages(cx);
                        } else {
                            view.acknowledge_open_channel(cx);
                        }
                    }));
                });
            }
        }
        let show_jump = can_read_history && items.is_some() && (around_history || !list_state.is_at_bottom(px(4.0)));
        // A jump can reset the list before the new rows have been measured.
        // Reconcile once after layout, including channels without an unread marker.
        if can_read_history && items.is_some() && !around_history {
            let list = list_state.clone();
            let view = cx.weak_entity();
            cx.defer(move |cx| {
                if list.viewport_bounds().size.height > px(0.) && show_jump == list.is_at_bottom(px(4.)) {
                    let _ = view.update(cx, |_, cx| cx.notify());
                }
            });
        }
        let jump_state = list_state.clone();
        let jump_button = show_jump.then(|| {
            div().id("jump-to-latest-message")
                .debug_selector(|| "jump-to-latest-message".into())
                .flex().items_center().gap(px(8.0))
                .block_mouse_except_scroll()
                .on_mouse_down(gpui::MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .px(px(16.0)).py(px(8.0)).rounded_full()
                .bg(gpui::Rgba { a: 1.0, ..Theme::accent_primary() }).text_color(gpui::black())
                .border_1().border_color(Theme::accent_border())
                .text_size(px(14.0)).line_height(px(20.0)).font(crate::theme::inter(FontWeight::MEDIUM))
                .shadow_md().cursor_pointer()
                .hover(|style| style.bg(gpui::Rgba { a: 1.0, ..Theme::accent_primary() }))
                .child(icon("icons/lucide-arrow-down.svg", 16.0, gpui::black()))
                .child(crate::i18n::tr("chat.jumpToNewest"))
                .on_click(cx.listener(move |this, _, _, cx| {
                    cx.stop_propagation();
                    if around_history {
                        if let Some((Some(_), channel)) = this.open_scope() { this.load_channel_messages(channel, cx); }
                        else if let Some(index) = this.dm.as_ref().map(|state| state.index) { this.open_dm_history(index, true, cx); }
                    } else { jump_state.scroll_to_bottom(); }
                    cx.notify();
                }))
                .into_any_element()
        });
        let bar = self.compose_bar(cx);
        let (composer_box, jump_button) = if self.attachment_preview_open() {
            (div().into_any_element(), jump_button)
        } else {
            self.composer_box(bar, jump_button, cx)
        };

        let ready = items.is_some() && can_read_history;
        let audio_inset = if self.audio_floating() { px(Self::AUDIO_STRIP_HEIGHT) } else { px(0.) };
        let pin_banner = self.pin_banner(ready, audio_inset, cx);
        let pin_inset = if pin_banner.is_some() { Self::PIN_BANNER_GAP + Self::PIN_BANNER_HEIGHT } else { 0. };
        let audio_strip = self.audio_strip(ready, cx);
        let overlay_inset = audio_inset + px(pin_inset);
        let message_area: AnyElement = match (items, error) {
            // React `Chat.tsx`: a centred lock with the title and the description under it (not the composer's banner)
            _ if !can_read_history => div().flex_1().w_full().p(px(24.0)).flex().items_center().justify_center()
                .child(
                    div().max_w(px(448.0)).flex().flex_col().items_center().gap(px(12.0))
                        .child(icon("icons/solar-lock-bold-duotone.svg", 80.0, Theme::text_tertiary()))
                        .child(
                            div().flex().flex_col().items_center()
                                .child(
                                    div().mb(px(4.0)).text_center().text_size(px(16.0)).line_height(px(24.0))
                                        .font(crate::theme::inter(FontWeight::MEDIUM)).text_color(Theme::text_secondary())
                                        .child(SharedString::from(crate::i18n::tr("chat.noPermissionReadHistory"))),
                                )
                                .child(
                                    div().text_center().text_size(px(12.0)).line_height(px(16.0)).text_color(Theme::text_tertiary())
                                        .child(SharedString::from(crate::i18n::tr("chat.noPermissionReadHistoryDesc"))),
                                ),
                        ),
                ).into_any_element(),
            (Some(items), _) => {
                // The list is sized/spliced by the caller (`sync_chat_list`) so the scroll anchor
                // is preserved when older messages are prepended; here we only render.
                let this = cx.entity();
                let loading_older = items.loading_older;
                let bar_state = list_state.clone();
                // Only an explicit jump should move the list. Use the measured rows
                // to reveal the source below the floating controls.
                if let Some(target) = self.take_audio_jump() {
                    if let Some(index) = items.items.iter().position(|item| items.message_id(item) == Some(target)) {
                        let list = list_state.clone();
                        let view = cx.weak_entity();
                        cx.defer(move |cx| {
                            let Some(row) = list.bounds_for_item(index) else { return };
                            let overlap = list.viewport_bounds().top() + overlay_inset - row.top();
                            if overlap > px(0.) {
                                list.scroll_by(-overlap);
                                let _ = view.update(cx, |_, cx| cx.notify());
                            }
                        });
                    }
                }
                let pane = self.open_scope().map(|(_, channel)| channel);
                let message_list = list(list_state, move |ix, _window, cx| {
                    this.update(cx, |view, cx| view.draw_pane(pane.as_deref(), |view| {
                        view.render_chat_item(&items.items, ix, &items.messages, &meta, cx)
                    }))
                })
                .flex_1();
                // Thin overlay scrollbar (Slint chat scrollbar reference).
                div()
                    .relative()
                    .flex_1()
                    .min_h(px(0.0))
                    .flex()
                    .flex_col()
                    .child(message_list)
                    .child(crate::ui::anchor::surface_probe("message-scroll-viewport"))
                    .when(loading_older, |area| area.child(
                        div().absolute().top(overlay_inset + px(8.0)).left_0().right_0().flex().justify_center()
                            .child(div().size(px(24.0)).rounded_full().bg(Theme::surface_overlay())
                                .flex().items_center().justify_center()
                                .child(crate::ui::spinner("chat-history-loading", 16.0, Theme::text_muted())))
                    ))
                    .children(audio_strip)
                    .children(pin_banner)
                    .child(crate::ui::scrollbar(
                        "chat-messages-scrollbar",
                        crate::ui::ScrollMetrics::from_list(&bar_state),
                        crate::ui::ScrollTarget::List(bar_state.clone()),
                    ))
                    .into_any_element()
            }
            (None, Some(_)) => div()
                .id("messages")
                .flex_1()
                .flex().flex_col().items_center().justify_center().gap(px(12.0)).p(px(24.0))
                .text_size(px(14.0)).text_color(Theme::text_secondary())
                .child(crate::i18n::tr("chat.historyLoadFailed"))
                .child(crate::ui::Btn::new("chat-history-retry", crate::i18n::tr("common.retry"))
                    .kind(crate::ui::BtnKind::Secondary).height(36.0)
                    .on_click(cx.listener(|this, _, _, cx| {
                        if let Some((Some(_), channel)) = this.open_scope() {
                            this.load_channel_messages(channel, cx);
                        } else if let Some(index) = this.dm.as_ref().map(|state| state.index) {
                            this.open_dm_history(index, true, cx);
                        }
                    })))
                .into_any_element(),
            _ => div()
                .id("messages")
                .flex_1()
                .overflow_y_scroll()
                .pb(px(12.0))
                .child(self.skeleton_loading())
                .into_any_element(),
        };

        let drop_denial = self.file_drop_denial();
        let can_drop = self.editing.is_none() && drop_denial.is_none();
        *self.chat_drop_target.borrow_mut() = self.open_scope().filter(|_| can_drop).map(|(_, channel)| channel);
        let body = div()
            .id("chat-body")
            .flex_1()
            .min_h(px(0.0))
            .flex()
            .flex_col()
            .relative()
            .group("chat-body")
            .children(self.conversation_wallpaper())
            .child(message_area)
            .children(pending_without_history.iter().enumerate()
                .filter(|(_, item)| matches!(item, ChatItem::Pending { .. }))
                .map(|(ix, _)| self.render_chat_item(&pending_without_history, ix, &[], &ChatMeta::default(), cx)))
            .children(failed_sends)
            .when(!typing.is_empty(), |body| body.child(self.typing_indicator_row(&typing, cx)))
            .child(
                div()
                    .relative()
                    .flex_none()
                    .px(px(12.0))
                    // React: the own-DM-privacy banner brings its own `pt-3`, so the strip above it is not added on top
                    .pt(px(if has_privacy_banner { 0.0 } else { 8.0 }))
                    .pb(px(12.0))
                    .flex()
                    .flex_col()
                    .children(dm_privacy)
                    .children(self.composer_slowmode())
                    .child(composer_box)
                    .children(jump_button.map(|button|
                        div().absolute().bottom(gpui::relative(1.0)).left_0().w_full().mb(px(16.0))
                            .flex().justify_center().child(button)
                    )),
            )
            .when(self.editing.is_none() && cx.active_drag_is::<gpui::ExternalPaths>(), |body| {
                // Files are being dragged over the app: the zone appears wherever the cursor is; without the
                // permission it says why nothing can be dropped (React: DragDropOverlay + canAttachFiles).
                let (title, description) = match &drop_denial {
                    None => (crate::i18n::tr("dragDrop.dropFilesHere").to_owned(), crate::i18n::tr("dragDrop.dropDescription").to_owned()),
                    Some((title, description)) => (title.clone(), description.clone()),
                };
                let denied = drop_denial.is_some();
                body.child(div()
                    .absolute().inset_0()
                    .flex().flex_col().justify_center().items_center().gap(px(8.0)).p(px(24.0))
                    .rounded(px(8.0)).border_2().border_color(if denied { alpha(Theme::text_tertiary(), 0.5) } else { Theme::accent_border() })
                    .bg(alpha(Theme::surface_overlay(), 0.94))
                    .child(icon(if denied { "icons/solar-forbidden-bold-duotone.svg" } else { "icons/solar-import-bold-duotone.svg" }, 40.0,
                        if denied { Theme::text_tertiary() } else { Theme::accent_primary() }))
                    .child(div().text_size(px(18.0)).text_color(Theme::text_primary()).child(title))
                    .when(!description.is_empty(), |zone| zone.child(div().text_size(px(14.0)).text_color(Theme::text_secondary()).child(description))))
            });
        if ready { self.route_motion.page(body) } else { body.into_any_element() }
    }
}

#[cfg(test)]
mod pagination_tests {
    use super::{ChatHistory, ChatItem, ChatMeta, ChatRows};
    use crate::app_api::Message;
    use crate::home::HomeView;
    use std::rc::Rc;

    fn msg(id: &str, created_at: &str) -> Message {
        Message {
            id: id.to_string(),
            author_id: "1".to_string(),
            created_at: created_at.to_string(),
            ..Default::default()
        }
    }

    fn meta(has_more: bool, loading_older: bool) -> ChatMeta {
        ChatMeta { has_more, loading_older, ..Default::default() }
    }

    #[gpui::test]
    fn deleting_message_restores_toolbar_under_stationary_pointer(cx: &mut gpui::TestAppContext) {
        use gpui::{px, size, Modifiers};
        cx.update(|cx| {
            jubbio_ui::init(cx);
            crate::input::bind_keys(cx);
        });
        let (view, cx) = cx.add_window_view(|_, cx| {
            let mut home = HomeView::create(cx, false);
            home.bench_start("chat-history".into(), cx);
            home.bench = None;
            let me = home.data().unwrap().me.id;
            for row in home.open_rows_mut().unwrap().iter_mut().rev().take(16) {
                row.author_id = me.to_string();
                row.author.as_mut().unwrap().id = me;
                row.content = "Same line".into();
            }
            home
        });
        cx.simulate_resize(size(px(1280.0), px(960.0)));
        view.read_with(cx, |home, _| home.server.as_ref().unwrap().messages_list.scroll_to_bottom());
        cx.update(|window, cx| window.draw(cx).clear());
        let body = cx.debug_bounds("message-body-495").unwrap();
        cx.simulate_mouse_move(body.center(), None, Modifiers::shift());
        let mut pointer = cx.debug_bounds("message-action-delete-495").unwrap().center();
        pointer.y += px(6.0);
        cx.simulate_mouse_move(pointer, None, Modifiers::shift());
        // Deliver the deletion locally. No further mouse event should be needed.
        view.update(cx, |home, cx| {
            let channel_id = home.open_scope().unwrap().1;
            home.apply(vec![crate::gateway::GatewayEvent::MessageDeleted(crate::gateway::MessageDeleted {
                channel_id, message_id: "495".into(),
            })], cx);
        });
        cx.run_until_parked();
        cx.update(|window, cx| window.draw(cx).clear());
        assert!(cx.debug_bounds("message-action-delete-495").is_none());
        let hovered = view.read_with(cx, |home, _| home.message_ui.hovered_message.clone()).unwrap();
        let button = match hovered.as_str() {
            "494" => cx.debug_bounds("message-action-delete-494"),
            "496" => cx.debug_bounds("message-action-delete-496"),
            _ => panic!("unexpected row {hovered}"),
        }.unwrap();
        assert!(button.contains(&pointer));
        cx.simulate_mouse_move(gpui::point(px(2.0), px(2.0)), None, Modifiers::none());
        view.read_with(cx, |home, _| assert!(home.message_ui.hovered_message.is_none()));
    }

    #[gpui::test]
    fn composer_picker_follows_panel_width(cx: &mut gpui::TestAppContext) {
        use crate::chat::emoji_picker::Mode;
        use gpui::{div, prelude::*, px, size, AppContext, Modifiers};

        struct Panel(gpui::Entity<HomeView>, f32);
        impl Render for Panel {
            fn render(&mut self, _: &mut gpui::Window, cx: &mut gpui::Context<Self>) -> impl IntoElement {
                let composer = self.0.update(cx, |home, cx| home.composer_box(None, None, cx).0);
                div().w(px(self.1)).child(composer)
            }
        }

        cx.update(|cx| {
            jubbio_ui::init(cx);
            crate::input::bind_keys(cx);
        });
        let (panel, cx) = cx.add_window_view(|_, cx| {
            Panel(cx.new(|cx| {
                let mut home = HomeView::create(cx, false);
                home.bench_start("chat-history".into(), cx);
                home.bench = None;
                home.stores.guild_emojis.entry("qa-guild".into()).or_default();
                home
            }), 640.0)
        });
        let home = panel.read_with(cx, |panel, _| panel.0.clone());
        cx.simulate_resize(size(px(1280.0), px(800.0)));
        for width in [640.0, 360.0, 479.0, 480.0] {
            panel.update(cx, |panel, cx| {
                panel.1 = width;
                cx.notify();
            });
            // Measure the panel, then paint the controls for its new width.
            cx.update(|window, cx| window.draw(cx).clear());
            cx.update(|window, cx| window.draw(cx).clear());
            assert_eq!(cx.debug_bounds("composer-box").unwrap().size.width, px(width));
            for id in ["composer-attach", "composer-emoji", "composer-mic"] {
                assert!(cx.debug_bounds(id).is_some(), "{id} at {width}px");
            }
            for id in ["composer-gif", "composer-stickers"] {
                assert_eq!(cx.debug_bounds(id).is_some(), width >= 480.0, "{id} at {width}px");
            }
            if width == 360.0 {
                let trigger = cx.debug_bounds("composer-emoji").unwrap().center();
                cx.simulate_click(trigger, Modifiers::none());
                home.update(cx, |home, _| {
                    let picker = home.message_ui.emoji_picker.as_mut().unwrap();
                    assert!(picker.mode == Mode::Emoji);
                    // Simulate switching tabs without requesting GIFs over the network.
                    picker.mode = Mode::Gif;
                });
                cx.update(|window, cx| window.draw(cx).clear());
                cx.simulate_click(trigger, Modifiers::none());
                home.read_with(cx, |home, _| assert!(home.message_ui.emoji_picker.is_none()));
            }
        }
    }

    #[gpui::test]
    fn grouped_text_uses_the_same_spacing_as_wrapped_lines(cx: &mut gpui::TestAppContext) {
        use gpui::{list, prelude::*, px, size, AppContext, ListAlignment, ListState};

        struct Chat(gpui::Entity<HomeView>, ChatRows);
        impl Render for Chat {
            fn render(&mut self, _: &mut gpui::Window, _: &mut gpui::Context<Self>) -> impl IntoElement {
                let home = self.0.clone();
                let rows = self.1.clone();
                let state = ListState::new(rows.len(), ListAlignment::Top, px(0.0));
                list(state, move |ix, _, cx| {
                    home.update(cx, |home, cx| home.render_chat_item(&rows.items, ix, &rows.messages, &meta(true, false), cx))
                }).size_full()
            }
        }

        let history = ChatHistory::from(vec![
            Message { content: "First".into(), ..msg("1", "2026-12-01T12:00:00Z") },
            Message { content: "Second".into(), ..msg("2", "2026-12-01T12:00:01Z") },
            Message { content: "A longer line ".repeat(8), ..msg("3", "2026-12-01T12:00:02Z") },
            Message { content: "Next".into(), author_id: "2".into(), ..msg("4", "2026-12-01T12:00:04Z") },
        ]);
        let pending = Rc::new(super::PendingMessage {
            nonce: "draft".into(),
            message: Message { content: "Sending".into(), ..msg("draft", "2026-12-01T12:00:03Z") },
            files: Vec::new(),
        });
        cx.update(|cx| {
            jubbio_ui::init(cx);
            crate::input::bind_keys(cx);
        });
        let (_, cx) = cx.add_window_view(|_, cx| {
            Chat(cx.new(|cx| HomeView::create(cx, false)), history.chat_rows(&meta(true, false), &[pending]))
        });
        cx.simulate_resize(size(px(360.0), px(600.0)));
        cx.update(|window, cx| window.draw(cx).clear());
        let first = cx.debug_bounds("message-text-1-0").unwrap();
        let second = cx.debug_bounds("message-text-2-0").unwrap();
        let wrapped = cx.debug_bounds("message-text-3-0").unwrap();
        let draft = cx.debug_bounds("message-body-draft").unwrap();
        let next = cx.debug_bounds("message-body-4").unwrap();
        assert_eq!(first.size.height, px(24.0));
        assert_eq!(second.top(), first.bottom());
        assert_eq!(wrapped.top(), second.bottom());
        assert!(wrapped.size.height > first.size.height);
        assert_eq!(draft.top(), wrapped.bottom());
        assert!(next.top() > draft.bottom() + first.size.height);
    }

    // Two messages on the same day => exactly one leading date separator (base layout).
    #[test]
    fn same_day_has_one_leading_separator() {
        let messages = [msg("1", "2024-12-09T10:00:00Z"), msg("2", "2024-12-09T10:05:00Z")];
        let (items, _) = HomeView::build_chat_items(&messages, &[], chrono::Local::now());
        assert!(matches!(items.first(), Some(ChatItem::DateSeparator { .. })));
        assert_eq!(items.iter().filter(|item| matches!(item, ChatItem::DateSeparator { .. })).count(), 1);
    }

    #[test]
    fn invalid_dates_keep_one_separator_and_do_not_group() {
        let messages = [
            msg("1", "2024-12-09T10:00:00Z"),
            msg("2", "invalid"),
            msg("3", "invalid"),
            msg("4", "2024-12-09T10:05:00Z"),
        ];
        let (items, _) = HomeView::build_chat_items(&messages, &[], chrono::Local::now());
        let labels: Vec<_> = items.iter().filter_map(|item| match item {
            ChatItem::DateSeparator { date } => Some(date.as_str()),
            _ => None,
        }).collect();
        assert_eq!(labels.len(), 3);
        assert_eq!(labels[0], labels[2]);
        assert_eq!(labels[1], "");
        assert!(!items.iter().any(|item| matches!(item, ChatItem::Message { grouped: true, .. })));
    }

    // While older pages remain (`has_more`), the TOP date separator is hidden and no welcome is
    // shown — the first message is not actually the start of that day / the conversation.
    #[test]
    fn has_more_hides_top_separator_and_welcome() {
        let messages = [msg("1", "2024-12-09T10:00:00Z"), msg("2", "2024-12-09T10:05:00Z")];
        let history = ChatHistory::from(Vec::from(messages));
        let items = history.chat_rows(&meta(true, false), &[]).items;
        assert!(!matches!(items.first(), Some(ChatItem::DateSeparator { .. })));
        assert!(!items.iter().any(|i| matches!(i, ChatItem::Welcome)));
    }

    // Loading state must not change the virtual rows or invalidate their measured heights.
    #[test]
    fn loading_older_reuses_the_same_message_rows() {
        let messages = [msg("1", "2024-12-09T10:00:00Z")];
        let history = ChatHistory::from(Vec::from(messages));
        let before = history.chat_rows(&meta(true, false), &[]);
        let loading = history.chat_rows(&meta(true, true), &[]);
        let after = history.chat_rows(&meta(true, false), &[]);
        assert!(Rc::ptr_eq(&before.items, &loading.items));
        assert!(Rc::ptr_eq(&loading.items, &after.items));
        assert!(loading.loading_older);
        assert!(!after.loading_older);
    }

    // At the oldest page (`!has_more`), the welcome block leads the list and the first-day
    // separator is kept (this really is the start of the conversation).
    #[test]
    fn oldest_page_shows_welcome_at_top() {
        let messages = [msg("1", "2024-12-09T10:00:00Z"), msg("2", "2024-12-09T10:05:00Z")];
        let history = ChatHistory::from(Vec::from(messages));
        let items = history.chat_rows(&meta(false, false), &[]).items;
        assert!(matches!(items.first(), Some(ChatItem::Welcome)));
        assert!(matches!(items.get(1), Some(ChatItem::DateSeparator { .. })));
    }

    // A REST page can omit the top-level `author_id`; grouping must follow the embedded `author.id`
    // like the web, so two authors never share a block and one author still groups.
    #[test]
    fn grouping_follows_embedded_author_id_when_the_top_level_is_missing() {
        let row = |id: &str, author: i64, at: &str| Message {
            author: Some(crate::app_api::UserMeta { id: author, ..Default::default() }),
            author_id: String::new(),
            ..msg(id, at)
        };
        let (items, _) = HomeView::build_chat_items(
            &[row("1", 7, "2024-12-09T10:00:00Z"), row("2", 8, "2024-12-09T10:01:00Z"), row("3", 8, "2024-12-09T10:02:00Z")],
            &[],
            chrono::Local::now(),
        );
        let grouped: Vec<bool> = items
            .iter()
            .filter_map(|item| match item {
                ChatItem::Message { grouped, .. } => Some(*grouped),
                _ => None,
            })
            .collect();
        assert_eq!(grouped, [false, false, true]);
    }

    #[test]
    fn pending_rows_group_at_their_local_send_time() {
        let incoming = Message { author_id: "2".into(), ..msg("3", "2026-11-29T11:00:02Z") };
        let history = ChatHistory::from(vec![msg("1", "2026-11-29T11:00:00Z"), incoming]);
        let pending = |id: &str, time: &str, reply_to| Rc::new(super::PendingMessage {
            nonce: id.into(),
            message: Message { reply_to, ..msg(id, time) },
            files: Vec::new(),
        });
        let pending = [
            pending("pending-a", "2026-11-29T11:00:01Z", None),
            pending("pending-b", "2026-11-29T11:00:03Z", None),
            pending("pending-c", "2026-11-29T11:00:04Z", Some(serde_json::json!({"id": "1"}))),
        ];
        let rows = history.chat_rows(&meta(true, false), &pending);
        let ids = rows.items.iter().filter_map(|item| rows.message_id(item)).collect::<Vec<_>>();
        assert_eq!(ids, ["1", "pending-a", "3", "pending-b", "pending-c"]);
        assert!(matches!(rows.items[1], ChatItem::Pending { grouped: true, group_gap: false, .. }));
        assert!(matches!(rows.items[3], ChatItem::Pending { grouped: false, group_gap: true, .. }));
        assert!(matches!(rows.items[4], ChatItem::Pending { grouped: false, group_gap: true, .. }));
    }

    #[test]
    fn cache_reuses_rows_until_expiry_edit_or_marker_change() {
        let at = |text| chrono::DateTime::parse_from_rfc3339(text).unwrap().with_timezone(&chrono::Local);
        let now = at("2026-11-29T12:00:00Z");
        let mut history = ChatHistory::from(vec![
            Message { expires_at: Some("2026-11-29T12:00:02Z".into()), ..msg("temporary", "2026-11-29T11:00:00Z") },
            msg("2", "2026-11-29T11:01:00Z"),
        ]);
        let meta = meta(true, false);
        let old = history.chat_rows_at(&meta, &[], now, "en");
        let unchanged = history.chat_rows_at(&meta, &[], now + chrono::TimeDelta::seconds(1), "en");
        assert!(Rc::ptr_eq(&old.items, &unchanged.items));
        assert!(Rc::ptr_eq(&old.messages, &unchanged.messages));
        let expired_at = at("2026-11-29T12:00:02Z");
        let expired = history.chat_rows_at(&meta, &[], expired_at, "en");
        assert_eq!(expired.len(), 1);
        assert_eq!(expired.message_id(&expired.items[0]), Some("2"));
        assert_eq!(old.len(), 2);

        history.edit()[1].content = "edited".into();
        let edited = history.chat_rows_at(&meta, &[], expired_at, "en");
        assert!(!Rc::ptr_eq(&expired.items, &edited.items));
        assert_eq!(edited.messages[1].content, "edited");
        assert!(expired.messages[1].content.is_empty());

        let marked = history.chat_rows_at(&ChatMeta { first_unread: Some("2".into()), ..meta }, &[], expired_at, "en");
        assert!(matches!(marked.items[0], ChatItem::NewMessages { .. }));
    }

    #[test]
    fn prepending_older_rows_keeps_the_reader_on_the_same_message() {
        let mut history = ChatHistory::from(vec![msg("2", "2026-11-29T11:01:00Z"), msg("3", "2026-11-29T11:02:00Z")]);
        let meta = meta(true, false);
        let mut pagination = crate::home::Pagination::default();
        let list = gpui::ListState::new(0, gpui::ListAlignment::Bottom, gpui::px(0.0));
        HomeView::sync_chat_list(&history.chat_rows(&meta, &[]), Some("1"), &mut pagination, &list);
        list.scroll_to(gpui::ListOffset { item_ix: 1, offset_in_item: gpui::px(12.0) });
        history.edit().insert(0, msg("1", "2026-11-29T11:00:00Z"));
        let rows = history.chat_rows(&meta, &[]);
        HomeView::sync_chat_list(&rows, Some("1"), &mut pagination, &list);
        let anchor = list.logical_scroll_top();
        assert_eq!(rows.message_id(&rows.items[anchor.item_ix]), Some("3"));
        assert_eq!(anchor.offset_in_item, gpui::px(12.0));
    }

    #[test]
    fn loading_indicators_and_final_history_page_preserve_the_reader_anchor() {
        let mut history = ChatHistory::from(vec![msg("2", "2026-11-29T11:01:00Z"), msg("3", "2026-11-29T11:02:00Z")]);
        let mut pagination = crate::home::Pagination::default();
        let list = gpui::ListState::new(0, gpui::ListAlignment::Bottom, gpui::px(0.0));
        HomeView::sync_chat_list(&history.chat_rows(&meta(true, false), &[]), Some("1"), &mut pagination, &list);
        list.scroll_to(gpui::ListOffset { item_ix: 1, offset_in_item: gpui::px(12.0) });
        for metadata in [meta(true, true), meta(true, false), meta(true, true), meta(false, false)] {
            if !metadata.has_more { history.edit().insert(0, msg("1", "2026-11-29T11:00:00Z")); }
            let rows = history.chat_rows(&metadata, &[]);
            HomeView::sync_chat_list(&rows, Some("1"), &mut pagination, &list);
            let anchor = list.logical_scroll_top();
            assert_eq!(rows.message_id(&rows.items[anchor.item_ix]), Some("3"));
            assert_eq!(anchor.offset_in_item, gpui::px(12.0));
        }
    }

    #[test]
    fn a_real_own_send_still_follows_the_bottom_during_history_loading() {
        let mut history = ChatHistory::from(vec![msg("2", "2026-11-29T11:01:00Z"), msg("3", "2026-11-29T11:02:00Z")]);
        let mut pagination = crate::home::Pagination::default();
        let list = gpui::ListState::new(0, gpui::ListAlignment::Bottom, gpui::px(0.0));
        HomeView::sync_chat_list(&history.chat_rows(&meta(true, false), &[]), Some("1"), &mut pagination, &list);
        list.scroll_to(gpui::ListOffset { item_ix: 0, offset_in_item: gpui::px(7.0) });
        history.edit().insert(0, msg("1", "2026-11-29T11:00:00Z"));
        history.edit().push(msg("4", "2026-11-29T11:03:00Z"));
        let rows = history.chat_rows(&meta(true, false), &[]);
        HomeView::sync_chat_list(&rows, Some("1"), &mut pagination, &list);
        assert!(list.is_at_bottom(gpui::px(0.0)));
        assert_eq!(list.item_count(), rows.len());
    }

    fn numbered(range: std::ops::RangeInclusive<u32>) -> Vec<Message> {
        range.map(|id| msg(&id.to_string(), "2026-11-29T11:00:00Z")).collect()
    }

    fn sized(history: &ChatHistory, pagination: &mut crate::home::Pagination, list: &gpui::ListState) -> ChatRows {
        let rows = history.chat_rows(&meta(true, false), &[]);
        HomeView::sync_chat_list(&rows, Some("1"), pagination, list);
        rows
    }

    // Two pages of the same size: the around page of a jump, or "jump to newest" after it. The list
    // used to keep the previous scroll position (the count did not change, so nothing was reset).
    #[test]
    fn replaced_messages_of_the_same_count_start_from_the_bottom() {
        let mut history = ChatHistory::from(numbered(1..=50));
        let mut pagination = crate::home::Pagination::default();
        let list = gpui::ListState::new(0, gpui::ListAlignment::Bottom, gpui::px(0.0));
        sized(&history, &mut pagination, &list);
        list.scroll_to(gpui::ListOffset { item_ix: 10, offset_in_item: gpui::px(5.0) });

        *history.edit() = numbered(101..=150);
        pagination.epoch += 1; // what a fresh first page / around page does
        let rows = sized(&history, &mut pagination, &list);
        assert_eq!(rows.len(), 50);
        assert_eq!(list.logical_scroll_top().item_ix, list.item_count(), "must follow the newest message");
        assert!(list.is_at_bottom(gpui::px(0.0)));
    }

    #[test]
    fn a_stale_unread_marker_does_not_pull_jump_to_newest_into_the_middle() {
        let mut history = ChatHistory::from(numbered(1..=20));
        let mut pagination = crate::home::Pagination::default();
        let list = gpui::ListState::new(0, gpui::ListAlignment::Bottom, gpui::px(0.0));
        let with_marker = ChatMeta { first_unread: Some("5".into()), ..meta(true, false) };
        pagination.reveal_marker = true;
        let rows = history.chat_rows(&with_marker, &[]);
        HomeView::sync_chat_list(&rows, Some("1"), &mut pagination, &list);
        let anchor = list.logical_scroll_top().item_ix;
        assert!(matches!(rows.items[anchor], ChatItem::NewMessages { .. }), "first load opens at the divider");

        // Reload the newest page: the marker is still stored, but this load did not ask for it.
        *history.edit() = numbered(1..=20);
        pagination.epoch += 1;
        pagination.reveal_marker = false;
        let rows = history.chat_rows(&with_marker, &[]);
        HomeView::sync_chat_list(&rows, Some("1"), &mut pagination, &list);
        assert_eq!(list.logical_scroll_top().item_ix, list.item_count());
    }

    #[test]
    fn deleting_a_message_keeps_the_reader_where_they_are() {
        let mut history = ChatHistory::from(numbered(1..=10));
        let mut pagination = crate::home::Pagination::default();
        let list = gpui::ListState::new(0, gpui::ListAlignment::Bottom, gpui::px(0.0));
        sized(&history, &mut pagination, &list);
        list.scroll_to(gpui::ListOffset { item_ix: 5, offset_in_item: gpui::px(9.0) });
        let reading = "6"; // the row at index 5

        history.edit().remove(1); // above the reader
        let rows = sized(&history, &mut pagination, &list);
        let anchor = list.logical_scroll_top();
        assert_eq!(rows.message_id(&rows.items[anchor.item_ix]), Some(reading));
        assert_eq!(anchor.offset_in_item, gpui::px(9.0));

        history.edit().remove(8); // below the reader
        let rows = sized(&history, &mut pagination, &list);
        let anchor = list.logical_scroll_top();
        assert_eq!(rows.message_id(&rows.items[anchor.item_ix]), Some(reading));
        assert_eq!(list.item_count(), rows.len());

        history.edit().remove(4); // the row the reader is on
        let rows = sized(&history, &mut pagination, &list);
        assert!(list.logical_scroll_top().item_ix < rows.len(), "the anchor stays inside the list");
        assert!(!list.is_at_bottom(gpui::px(0.0)) || list.logical_scroll_top().item_ix == rows.len());
    }

    #[test]
    fn a_jump_target_is_scrolled_to_by_index_and_highlighted() {
        let history = ChatHistory::from(numbered(1..=30));
        let mut pagination = crate::home::Pagination::default();
        let list = gpui::ListState::new(0, gpui::ListAlignment::Bottom, gpui::px(0.0));
        sized(&history, &mut pagination, &list);
        pagination.jump = Some("7".into());
        let rows = sized(&history, &mut pagination, &list);
        assert_eq!(rows.message_id(&rows.items[list.logical_scroll_top().item_ix]), Some("7"));
        assert!(pagination.jump.is_none());
        assert_eq!(pagination.highlight.as_ref().map(|(id, _)| id.as_str()), Some("7"));
    }

    #[test]
    fn a_new_message_at_the_end_follows_only_when_the_reader_is_at_the_bottom() {
        let mut history = ChatHistory::from(numbered(1..=10));
        let mut pagination = crate::home::Pagination::default();
        let list = gpui::ListState::new(0, gpui::ListAlignment::Bottom, gpui::px(0.0));
        sized(&history, &mut pagination, &list);
        list.scroll_to(gpui::ListOffset { item_ix: 3, offset_in_item: gpui::px(2.0) });
        let mut incoming = msg("11", "2026-11-29T11:00:00Z");
        incoming.author_id = "2".into();
        history.edit().push(incoming);
        let rows = sized(&history, &mut pagination, &list);
        let anchor = list.logical_scroll_top();
        assert_eq!(rows.message_id(&rows.items[anchor.item_ix]), Some("4"));
        assert_eq!(anchor.offset_in_item, gpui::px(2.0));
    }

    #[test]
    fn newer_history_including_my_messages_does_not_follow_the_new_tail() {
        let mut history = ChatHistory::from(numbered(1..=10));
        let mut pagination = crate::home::Pagination::default();
        let list = gpui::ListState::new(0, gpui::ListAlignment::Bottom, gpui::px(0.0));
        sized(&history, &mut pagination, &list);
        list.scroll_to(gpui::ListOffset { item_ix: 4, offset_in_item: gpui::px(3.0) });
        history.edit().extend(numbered(11..=20));
        pagination.preserve_tail = true;
        let rows = sized(&history, &mut pagination, &list);
        let anchor = list.logical_scroll_top();
        assert_eq!(rows.message_id(&rows.items[anchor.item_ix]), Some("5"));
        assert_eq!(anchor.offset_in_item, gpui::px(3.0));
        assert!(!pagination.preserve_tail);
    }

    #[test]
    fn scrolling_to_the_top_while_loading_does_not_jump_to_each_new_page() {
        let mut history = ChatHistory::from((101..=150).map(|id| msg(&id.to_string(), "2026-11-29T11:00:00Z")).collect::<Vec<_>>());
        let mut pagination = crate::home::Pagination::default();
        pagination.has_more = true;
        pagination.oldest_cursor = Some("101".into());
        let list = gpui::ListState::new(0, gpui::ListAlignment::Bottom, gpui::px(0.0));
        HomeView::sync_chat_list(&history.chat_rows(&meta(true, false), &[]), Some("1"), &mut pagination, &list);
        for start in [51, 1] {
            let visible_message = history[0].id.clone();
            list.scroll_to(gpui::ListOffset { item_ix: 0, offset_in_item: gpui::px(7.0) });
            HomeView::sync_chat_list(&history.chat_rows(&meta(true, true), &[]), Some("1"), &mut pagination, &list);
            // More upward wheel input arrives while the HTTP request is still in flight.
            // This must remain a real message, never a transient loading row.
            list.scroll_to(gpui::ListOffset { item_ix: 0, offset_in_item: gpui::px(0.0) });
            let older = (start..start + 50).map(|id| msg(&id.to_string(), "2026-11-29T11:00:00Z"));
            history.edit().splice(0..0, older);
            let rows = history.chat_rows(&meta(true, false), &[]);
            HomeView::sync_chat_list(&rows, Some("1"), &mut pagination, &list);
            let anchor = list.logical_scroll_top();
            assert_eq!(rows.message_id(&rows.items[anchor.item_ix]), Some(visible_message.as_str()));
            assert_eq!(anchor.offset_in_item, gpui::px(0.0));
            assert!(!HomeView::near_top_wants_older(&pagination, &list), "A preserved anchor must not trigger cascading page loads");
        }
    }
}

/// React `MessageInput` upload ring: `size-5` svg, circle r=8 / stroke 2, a 20 % track and a round-capped
/// arc from 12 o'clock that grows with `percent`.
fn upload_ring(percent: u8, color: gpui::Rgba) -> AnyElement {
    let fraction = (percent.min(100) as f32) / 100.0;
    gpui::canvas(
        |_, _, _| (),
        move |bounds, _, window, _| {
            use gpui::{point, PathBuilder};
            let center = bounds.center();
            let radius = 8.0_f32;
            let mut arc = |degrees: f32, color: gpui::Rgba| {
                let mut path = PathBuilder::stroke(px(2.0));
                let start = -std::f32::consts::FRAC_PI_2;
                let at = |angle: f32| point(center.x + px(angle.cos() * radius), center.y + px(angle.sin() * radius));
                let steps = (degrees / 6.0).ceil().max(1.0) as usize;
                path.move_to(at(start));
                for step in 1..=steps {
                    path.line_to(at(start + (degrees * step as f32 / steps as f32).to_radians()));
                }
                if let Ok(path) = path.build() {
                    window.paint_path(path, color);
                }
            };
            arc(359.9, crate::theme::alpha(color, 0.2));
            if fraction > 0.0 {
                arc((fraction * 359.9).max(1.0), color);
            }
        },
    )
    .size(px(20.0))
    .into_any_element()
}
