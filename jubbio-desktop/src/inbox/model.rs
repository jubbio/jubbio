use serde_json::Value;
// Deserialization resolves the wire string to one of the known literals.
type ItemKind = &'static str;
#[derive(Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub(crate) struct Item {
    pub id: String,
    #[serde(deserialize_with = "item_kind")]
    pub kind: ItemKind,
    pub title: String,
    pub body: String,
    pub avatar: Option<String>,
    pub channel: Option<String>,
    pub guild: Option<String>,
    pub message: Option<String>,
    pub created: i64,
    pub read: bool,
    pub raw: Value,
}
fn item_kind<'de, D: serde::Deserializer<'de>>(de: D) -> Result<ItemKind, D::Error> {
    let kind: String = serde::Deserialize::deserialize(de)?;
    ["mention", "message", "friend", "invite", "app", "bookmark"]
        .into_iter().find(|name| *name == kind)
        .ok_or_else(|| serde::de::Error::custom("unknown inbox item"))
}
fn string(value: &Value) -> Option<String> {
    match value {
        Value::String(s) if !s.is_empty() => Some(s.clone()),
        Value::Number(n) => Some(n.to_string()),
        _ => None,
    }
}
fn time(value: &Value) -> i64 {
    value
        .as_i64()
        .map(|n| if n < 10_000_000_000 { n * 1000 } else { n })
        .or_else(|| {
            value
                .as_str()
                .and_then(|s| chrono::DateTime::parse_from_rfc3339(s).ok())
                .map(|t| t.timestamp_millis())
        })
        .unwrap_or(0)
}
pub(super) fn normalize(mut kind: &'static str, raw: Value) -> Item {
    let mut raw = raw;
    let original = kind;
    let guild = string(&raw["guild_id"]).filter(|id| id != "0");
    let invite = if kind == "message" && guild.is_none() {
        invite_code(raw["content"].as_str().unwrap_or(""), raw["type"].as_str())
    } else {
        None
    };
    if let Some(code) = &invite {
        kind = "invite";
        raw["invite_code"] = Value::String(code.clone());
    } else if kind == "message" && !raw["application_id"].is_null() {
        kind = "app";
    }
    if kind == "friend" && raw.get("author").is_none() && raw["username"].is_string() {
        raw["author"] = raw.clone();
    }
    let author = raw
        .get("author")
        .or_else(|| raw.get("from_user_metadata"))
        .or_else(|| raw.get("from_user"))
        .unwrap_or(&Value::Null);
    let id = (kind == "friend")
        .then(|| string(&raw["request_id"]))
        .flatten()
        .or_else(|| string(&raw["id"]))
        .unwrap_or_default();
    let message = string(&raw["message_id"])
        .or_else(|| (original == "message" && !id.is_empty()).then(|| id.clone()));
    let key = if matches!(original, "message" | "bookmark" | "mention") {
        message.as_deref().unwrap_or(&id)
    } else {
        &id
    };
    Item {
        id: format!(
            "{}:{key}",
            if invite.is_some() {
                "invite:message"
            } else if original == "message" {
                "message"
            } else {
                kind
            }
        ),
        kind,
        title: string(&author["display_name"])
            .or_else(|| string(&author["username"]))
            .or_else(|| string(&raw["title"]))
            .or_else(|| string(&raw["guild_name"]))
            .unwrap_or_else(|| crate::i18n::tr("inbox.user").to_string()),
        body: if invite.is_some() {
            None
        } else {
            string(&raw["content"])
        }
        .or_else(|| string(&raw["body"]))
        .or_else(|| string(&raw["message"]))
        .unwrap_or_default(),
        avatar: string(&author["avatar_url"]),
        channel: string(&raw["channel_id"]),
        guild,
        message,
        created: time(if kind == "bookmark" && !raw["message_created_at"].is_null() {
            &raw["message_created_at"]
        } else {
            &raw["created_at"]
        }),
        read: raw["read"] == true || !raw["read_at"].is_null(),
        raw,
    }
}
pub(super) fn apply_markers(rows: &mut Vec<Item>, markers: &Value) {
    apply_inbox_markers(rows, markers, false)
}

pub(super) fn apply_inbox_markers(rows: &mut Vec<Item>, markers: &Value, mention_history: bool) {
    let markers = markers.get("data").unwrap_or(markers);
    let viewed = time(&markers["viewed_before"]);
    let dismissed = time(&markers["dismissed_before"]);
    let mentioned = rows
        .iter()
        .filter(|row| row.kind == "mention")
        .filter_map(|row| row.message.clone())
        .collect::<std::collections::HashSet<_>>();
    let invite_codes = rows
        .iter()
        .filter(|row| row.kind == "invite" && row.message.is_none())
        .filter_map(|row| row.raw["invite_code"].as_str().map(str::to_owned))
        .collect::<std::collections::HashSet<_>>();
    let cutoff = chrono::Utc::now().timestamp_millis() - 90 * 86400000;
    rows.retain(|row| {
        // Only the explicit All mentions view may read older items. Keep
        // the main inbox, unread counts and dismissal markers independent.
        let archived = mention_history && row.kind == "mention" && row.created > 0;
        if row.kind != "friend" && !archived && row.created <= cutoff {
            return false;
        }
        if row.kind == "invite"
            && row.message.is_some()
            && row.raw["invite_code"]
                .as_str()
                .is_some_and(|code| invite_codes.contains(code))
        {
            return false;
        }
        if row.kind != "mention" && row.message.as_ref().is_some_and(|id| mentioned.contains(id)) {
            return false;
        }
        let explicit = markers["entries"]
            .as_array()
            .and_then(|entries| entries.iter().find(|e| e["id"].as_str() == Some(&row.id)));
        !explicit.is_some_and(|e| e["dismissed"] == true) && !(row.created > 0 && row.created <= dismissed)
    });
    for row in rows.iter_mut() {
        let explicit = markers["entries"]
            .as_array()
            .and_then(|entries| entries.iter().find(|e| e["id"].as_str() == Some(&row.id)));
        row.read |= explicit.is_some_and(|e| e["viewed"] == true) || (row.created > 0 && row.created <= viewed);
    }
    rows.sort_by(|a, b| b.created.cmp(&a.created).then_with(|| b.id.cmp(&a.id)));
    let mut seen = std::collections::HashSet::new();
    rows.retain(|row| seen.insert(row.id.clone()));
}

#[test]
fn mention_history_keeps_older_reads_but_respects_dismissals_and_normal_inbox_cutoff() {
    let at = chrono::Utc::now().timestamp_millis() - 120 * 86_400_000_i64;
    let row = serde_json::json!({"message_id":"42","created_at":at,"read":true});
    let old = normalize("mention", row.clone());
    let markers = serde_json::json!({"entries":[{"id":"mention:43","dismissed":true}]});
    let mut ordinary = vec![old.clone()];
    apply_markers(&mut ordinary, &markers);
    assert!(ordinary.is_empty());
    let mut history = vec![old.clone(), old, normalize("message", row),
        normalize("mention", serde_json::json!({"message_id":"43","created_at":at})),
        normalize("mention", serde_json::json!({"message_id":"44"}))];
    apply_inbox_markers(&mut history, &markers, true);
    assert_eq!(history.len(), 1);
    assert!(history[0].read && history[0].id == "mention:42");
    apply_inbox_markers(&mut history, &serde_json::json!({"dismissed_before":at}), true);
    assert!(history.is_empty());
}

fn invite_code(content: &str, kind: Option<&str>) -> Option<String> {
    let valid = |code: &str| {
        code.split(':').count() <= 2
            && code.split(':').all(|part| {
                !part.is_empty()
                    && part.len() <= 64
                    && part.chars().all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
            })
    };
    if kind == Some("invite") {
        if let Ok(raw) = serde_json::from_str::<Value>(content) {
            if let Some(code) = raw["invite_code"].as_str().filter(|code| valid(code)) {
                return Some(code.into());
            }
        }
    }
    for part in content.split_whitespace() {
        let Ok(url) = reqwest::Url::parse(part) else { continue };
        if !["http", "https"].contains(&url.scheme()) || !url.username().is_empty() || url.password().is_some() {
            continue;
        }
        let host = url.host_str().unwrap_or("");
        let short = ["jubbio.net", "www.jubbio.net"].contains(&host);
        if !short
            && !["jubbio.com", "www.jubbio.com"].contains(&host)
            && !(cfg!(debug_assertions) && ["localhost", "127.0.0.1"].contains(&host))
        {
            continue;
        }
        let path = url.path().trim_matches('/');
        let code = if let Some(code) = path.strip_prefix("invite/") {
            code
        } else if short {
            path
        } else {
            continue;
        };
        if valid(code) {
            return Some(code.into());
        }
    }
    None
}

pub(super) fn list_height(viewport: f32, count: usize, bookmarks: bool, mentions: bool) -> f32 {
    let chrome = if bookmarks { 124. } else if mentions { 246. } else { 202. };
    let cap = if bookmarks { 400. } else { 520. };
    let room = (viewport - chrome).max(1.).min(viewport * 0.65);
    (count as f32 * 148. + 16.).clamp(160., cap).min(room)
}

#[test]
fn inbox_list_reserves_room_for_the_filter_footer_and_read_tabs() {
    assert_eq!(list_height(900., 50, false, true), 520.);
    assert_eq!(list_height(900., 50, true, false), 400.);
    for height in [280., 360., 540., 700., 1080.] {
        let panel = list_height(height, 30, false, true);
        assert!(panel > 0. && panel + 246. <= height);
        assert!(panel <= 0.65 * height);
    }
}

pub(super) fn relative_time(created: i64) -> String {
    crate::dates::relative_time_ms(created)
}
