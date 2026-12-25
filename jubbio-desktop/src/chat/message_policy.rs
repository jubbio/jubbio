//! Pure rules of React MessageItemLite / MessageContextMenu.
use super::emoji;
use crate::app_api::Message;

pub(crate) const VIEW_CHANNEL: u64 = 1024;
pub(crate) const SEND_MESSAGES: u64 = 2048;
pub(crate) const READ_MESSAGE_HISTORY: u64 = 65536;
pub(crate) const ADD_REACTIONS: u64 = 64;
pub(crate) const MANAGE_MESSAGES: u64 = 8192;
pub(crate) const ADMINISTRATOR: u64 = 8;
pub(crate) fn selection_belongs_to_message(key: &str, id: &str) -> bool {
    key == id
        || key
            .strip_prefix(id)
            .is_some_and(|suffix| suffix.starts_with(":component:"))
}

pub(crate) fn channel_has_permission(mask: Option<u64>, permission: u64) -> bool {
    mask.is_some_and(|bits| bits & ADMINISTRATOR != 0 || bits & VIEW_CHANNEL != 0 && bits & permission != 0)
}

pub(crate) fn message_author_id(message: &Message) -> String {
    message
        .author
        .as_ref()
        .filter(|author| author.id > 0)
        .map(|author| author.id.to_string())
        .unwrap_or_else(|| message.author_id.clone())
}

/// Server creation time orders confirmed rows. Snowflakes break ties and date older payloads
/// that omit `created_at`.
pub(crate) fn message_order_key(message: &Message) -> (i64, u64) {
    const JUBBIO_EPOCH_MS: i64 = 1_640_995_200_000;
    let id = message.id.parse::<u64>().unwrap_or_default();
    let sent_at = chrono::DateTime::parse_from_rfc3339(&message.created_at)
        .map(|time| time.timestamp_micros())
        .unwrap_or_else(|_| if id == 0 { 0 } else { (JUBBIO_EPOCH_MS + (id >> 22) as i64) * 1000 });
    (sent_at, id)
}

pub(crate) fn patch_message_content(message: &mut Message, response: &serde_json::Value) {
    if let Some(content) = response.get("content") {
        message.content = content.as_str().unwrap_or_default().to_owned();
    }
    if let Some(embeds) = response.get("embeds") {
        message.embeds = embeds.clone();
    }
    if let Some(components) = response.get("components") {
        message.components = components.as_array().cloned();
    }
    if let Some(mentions) = message_mentions(response, &message.mentions) {
        message.mentions = mentions;
    }
    if let Some(attachments) = response["attachments"].as_array() {
        if let Ok(attachments) = serde_json::from_value(serde_json::Value::Array(attachments.clone())) {
            message.attachments = attachments;
        }
    }
}

pub(crate) fn message_mentions(
    event: &serde_json::Value,
    current: &serde_json::Value,
) -> Option<serde_json::Value> {
    use serde_json::{Value, json};

    let flags = ["mention_here", "mention_everyone"];
    let mentions = event.get("mentions");
    if !flags.iter().any(|flag| event[*flag].is_boolean()) {
        return mentions.cloned();
    }
    let mut grouped = match mentions.unwrap_or(current) {
        Value::Object(fields) => fields.clone(),
        Value::Array(users) => serde_json::Map::from_iter([("users".into(), json!(users))]),
        _ => serde_json::Map::new(),
    };
    for flag in flags {
        if let Some(value) = event[flag].as_bool() {
            grouped.insert(flag.into(), json!(value));
        }
    }
    Some(Value::Object(grouped))
}

pub(crate) fn patch_interaction_message(
    message: &mut Message,
    response: &serde_json::Value,
    interaction: &serde_json::Value,
) {
    patch_message_content(message, response);
    if let Some(flags) = crate::wire::uint(&response["flags"]).and_then(|flags| i64::try_from(flags).ok()) {
        message.flags = flags | (message.flags & (64 | 32768));
    }
    message.interaction_id = crate::wire::id(&interaction["interaction_id"]);
    message.deferred = false;
}

pub(super) fn channel_mention_icon(kind: &str) -> Option<&'static str> {
    matches!(kind, "announcement" | "stage" | "url").then(|| crate::server::channel_type_icon(kind))
}

fn system_key(kind: &str) -> Option<&'static str> {
    Some(match kind {
        "member_join" | "system" => "systemMessages.memberJoin",
        "member_leave" => "systemMessages.memberLeave",
        "boost" | "tier_up" => "systemMessages.boost",
        "call_started" => "systemMessages.callStarted",
        "call_missed" => "systemMessages.callMissed",
        "call_ended" => "systemMessages.callEnded",
        "message_pinned" => "systemMessages.messagePinned",
        "channel_follow_add" => "systemMessages.channelFollowAdd",
        _ => return None,
    })
}

pub(crate) fn system_message(message: &Message) -> bool {
    message.content_type == "system" || system_key(&message.message_type).is_some()
}

/// The chat row supplies a placeholder for its clickable author. Previews supply the name.
pub(crate) fn system_text(kind: &str, content: &str, username: &str) -> Option<String> {
    use crate::i18n::{format, tr_dynamic};

    let key = system_key(kind)?;
    // Follow events carry the literal source "Server #channel", never a template key.
    if kind == "channel_follow_add" {
        return Some(format(key, &[("username", username), ("channel", content)]));
    }
    let template_key = format!("systemMessages.{content}");
    let has_template = ["WELCOME_", "LEAVE_", "BOOST_", "TIER_UP_"].iter().any(|prefix| {
        content.strip_prefix(prefix).is_some_and(|suffix| !suffix.is_empty() && suffix.bytes().all(|byte| byte.is_ascii_digit()))
    }) && !tr_dynamic(&template_key).is_empty();
    let key = if has_template { &template_key } else { key };
    let duration = content.split_once("duration:").and_then(|(_, tail)| {
        tail.split(|ch: char| !ch.is_ascii_digit()).next()?.parse::<u64>().ok()
    }).map(|seconds| format!("{}:{:02}", seconds / 60, seconds % 60)).unwrap_or_default();
    Some(format(key, &[("username", username), ("duration", &duration)]))
}

/// React utils/messageText.ts: only content and type-10 component text, in wire order.
pub(crate) fn message_text(message: &Message) -> String {
    fn visit(nodes: &[serde_json::Value], parts: &mut Vec<String>) {
        for node in nodes {
            if crate::wire::uint(&node["type"]) == Some(10) {
                if let Some(text) = node["content"].as_str().filter(|text| !text.trim().is_empty()) {
                    parts.push(text.to_owned());
                }
            }
            if let Some(children) = node["components"].as_array() {
                visit(children, parts);
            }
        }
    }
    let mut parts = Vec::new();
    if !message.content.trim().is_empty() {
        parts.push(message.content.clone());
    }
    if let Some(nodes) = &message.components {
        visit(nodes, &mut parts);
    }
    parts.join("\n\n")
}

pub(crate) fn guild_emojis(text: &str) -> Vec<(String, String)> {
    let mut found = Vec::new();
    let mut rest = text;
    while let Some(start) = rest.find('<') {
        rest = &rest[start..];
        if let Some((id, _, len)) = emoji::guild_emoji(rest) {
            let token = &rest[..len];
            let name = token
                .trim_start_matches('<')
                .trim_start_matches("a:")
                .trim_start_matches(':')
                .split(':')
                .next()
                .unwrap_or("");
            found.push((id.to_owned(), name.to_owned()));
            rest = &rest[len..];
        } else {
            rest = &rest[1..];
        }
    }
    found
}

pub(crate) fn mentions_user(message: &Message, user: i64) -> bool {
    let id = user.to_string();
    let mentions = &message.mentions;
    if ["everyone", "mention_here", "mention_everyone"]
        .iter()
        .any(|key| mentions[*key] == true)
    {
        return true;
    }
    let users = if mentions.is_array() {
        mentions.as_array()
    } else {
        mentions["users"].as_array()
    };
    if users.is_some_and(|users| {
        users
            .iter()
            .any(|user| crate::wire::id(&user["id"]).as_deref() == Some(&id))
    }) {
        return true;
    }
    if mentions["roles"]
        .as_array()
        .is_some_and(|roles| roles.iter().any(|role| role["name"] == "all"))
    {
        return true;
    }
    if message
        .reply_to
        .as_ref()
        .is_some_and(|reply| crate::wire::id(&reply["author"]["id"]).as_deref() == Some(&id))
        && message.author_id != id
        && !message.author.as_ref().is_some_and(|author| author.id == user)
    {
        return true;
    }
    // Code examples do not ping the reader.
    let mut visible = String::new();
    let mut rest = message.content.as_str();
    while let Some(open) = rest.find('`') {
        visible.push_str(&rest[..open]);
        rest = &rest[open..];
        let fence = if rest.starts_with("```") { "```" } else { "`" };
        let tail = &rest[fence.len()..];
        if let Some(close) = tail.find(fence) {
            rest = &tail[close + fence.len()..];
        } else {
            visible.push_str(rest);
            rest = "";
        }
    }
    visible.push_str(rest);
    visible.contains(&format!("<@{id}>")) || visible.contains(&format!("<@!{id}>"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn announcement_follow_is_a_localized_system_message() {
        let message = Message {
            message_type: "channel_follow_add".into(),
            content: "TIER_UP_1 Test #duyuru".into(),
            ..Default::default()
        };
        assert!(system_message(&message));
        let text = system_text(&message.message_type, &message.content, "Ada").unwrap();
        assert!(text.contains("Ada") && text.contains(&message.content), "{text}");
        assert!(!text.contains("{{"));
        assert!(system_text("call_ended", "duration:65", "Ada").unwrap().contains("1:05"));
        assert_eq!(system_text("tier_up", "TIER_UP_1", "Ada").unwrap(), crate::i18n::tr("systemMessages.TIER_UP_1"));
        assert!(system_text("default", "channel_follow_add", "Ada").is_none());
    }

    #[test]
    fn unknown_or_denied_channel_masks_do_not_inherit_guild_access() {
        assert!(!channel_has_permission(None, SEND_MESSAGES));
        assert!(!channel_has_permission(Some(SEND_MESSAGES), SEND_MESSAGES));
        assert!(!channel_has_permission(Some(VIEW_CHANNEL), SEND_MESSAGES));
        assert!(channel_has_permission(
            Some(VIEW_CHANNEL | SEND_MESSAGES),
            SEND_MESSAGES
        ));
        assert!(!channel_has_permission(
            Some(VIEW_CHANNEL | SEND_MESSAGES),
            MANAGE_MESSAGES
        ));
        assert!(channel_has_permission(Some(ADMINISTRATOR), MANAGE_MESSAGES));
    }

    #[test]
    fn copying_keeps_component_text_order_and_excludes_button_labels() {
        let message = Message {
            content: "hello".into(),
            components: Some(vec![json!({"type":17,"components":[
                {"type":10,"content":"nested"}, {"type":1,"components":[{"type":2,"label":"not message text"},{"type":10,"content":"last"}]}
            ]})]),
            ..Default::default()
        };
        assert_eq!(message_text(&message), "hello\n\nnested\n\nlast");
    }

    #[test]
    fn mentions_handle_wire_ids_reply_and_code_examples() {
        let mut message = Message {
            content: "`<@77>` ```<@!77>```".into(),
            ..Default::default()
        };
        assert!(!mentions_user(&message, 77));
        message.content.push_str(" <@77>");
        assert!(mentions_user(&message, 77));
        message.content.clear();
        message.mentions = json!({"users":[{"id":77}]});
        assert!(mentions_user(&message, 77));
        message.mentions = json!({});
        message.reply_to = Some(json!({"author":{"id":"77"}}));
        message.author_id = "88".into();
        assert!(mentions_user(&message, 77));
        message.author_id = "77".into();
        assert!(!mentions_user(&message, 77));
    }

    #[test]
    fn developer_emoji_ids_include_static_and_animated_tokens() {
        assert_eq!(
            guild_emojis("<:one:12> text <a:two:34> <invalid>"),
            vec![("12".into(), "one".into()), ("34".into(), "two".into())]
        );
    }

    #[test]
    fn embedded_author_identifies_rest_rows_without_author_id() {
        let message: Message =
            serde_json::from_value(json!({"id":"1", "author":{"id":"77","username":"peer"}})).unwrap();
        assert_eq!(message_author_id(&message), "77");
    }

    #[test]
    fn partial_interaction_updates_keep_omitted_fields_and_clear_explicit_nulls() {
        let mut message = Message {
            content: "old".into(),
            flags: 64 | 32768,
            components: Some(vec![json!({"type":2,"custom_id":"test"})]),
            mentions: json!({"users": [{"id": "20", "username": "peer"}]}),
            deferred: true,
            ..Default::default()
        };
        patch_interaction_message(
            &mut message,
            &json!({"content":"new", "flags":4}),
            &json!({"interaction_id":"9007199254740993"}),
        );
        assert_eq!(message.content, "new");
        assert!(message.components.is_some());
        assert_eq!(message.mentions["users"][0]["username"], "peer");
        assert_eq!(message.flags, 64 | 32768 | 4);
        assert!(!message.deferred);
        patch_interaction_message(
            &mut message,
            &json!({"components":null, "mentions":null}),
            &json!({"interaction_id":"2"}),
        );
        assert!(message.components.is_none());
        assert!(message.mentions.is_null());
        assert_eq!(message.content, "new");
    }
}
