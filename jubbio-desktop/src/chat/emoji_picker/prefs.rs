//! What the web keeps in `localStorage` for the emoji picker: the skin tone (`emoji_skin_tone`),
//! the collapsed categories (`emoji_collapsed_categories`) and the recently used emojis
//! (`recent_emojis`, `recent_guild_emojis`). Stored in `Jubbio/emoji-picker.json`.
use serde_json::{json, Value};
use std::collections::HashSet;

const MAX_RECENT_EMOJIS: usize = 24;
const MAX_RECENT_GUILD_EMOJIS: usize = 16;

fn path() -> Option<std::path::PathBuf> {
    Some(crate::platform::prefs_dir()?.join("emoji-picker.json"))
}

fn read() -> Value {
    path()
        .and_then(|path| std::fs::read_to_string(path).ok())
        .and_then(|text| serde_json::from_str::<Value>(&text).ok())
        .filter(Value::is_object)
        .unwrap_or_else(|| json!({}))
}

fn write(doc: &Value) {
    let Some(path) = path() else { return };
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    if let Ok(text) = serde_json::to_string(doc) {
        let _ = std::fs::write(path, text);
    }
}

fn strings(doc: &Value, key: &str) -> Vec<String> {
    doc[key].as_array().map(|list| list.iter().filter_map(|v| v.as_str().map(str::to_owned)).collect()).unwrap_or_default()
}

pub struct Prefs {
    pub skin_tone: String,
    pub collapsed: HashSet<String>,
    pub recent: Vec<String>,
    pub recent_guild: Vec<String>,
}

pub fn load() -> Prefs {
    let doc = read();
    let tone = doc["skin_tone"].as_str().unwrap_or("").to_owned();
    Prefs {
        skin_tone: if tone.is_empty() || super::sprites::SKIN_TONE_MODIFIERS.contains(&tone.as_str()) { tone } else { String::new() },
        collapsed: strings(&doc, "collapsed").into_iter().collect(),
        recent: strings(&doc, "recent").into_iter().take(MAX_RECENT_EMOJIS).collect(),
        recent_guild: strings(&doc, "recent_guild").into_iter().take(MAX_RECENT_GUILD_EMOJIS).collect(),
    }
}

fn update(edit: impl FnOnce(&mut Value)) {
    let mut doc = read();
    edit(&mut doc);
    write(&doc);
}

pub fn save_skin_tone(tone: &str) {
    update(|doc| doc["skin_tone"] = json!(tone));
}

pub fn save_collapsed(collapsed: &HashSet<String>) {
    update(|doc| doc["collapsed"] = json!(collapsed.iter().collect::<Vec<_>>()));
}

/// Web `addRecentEmoji`: newest first, no duplicates, capped at 24.
pub fn add_recent(native: &str) {
    update(|doc| {
        let mut list: Vec<String> = strings(doc, "recent").into_iter().filter(|e| e != native).collect();
        list.insert(0, native.to_owned());
        list.truncate(MAX_RECENT_EMOJIS);
        doc["recent"] = json!(list);
    });
}

/// Web `addRecentGuildEmoji`, capped at 16.
pub fn add_recent_guild(id: &str) {
    update(|doc| {
        let mut list: Vec<String> = strings(doc, "recent_guild").into_iter().filter(|e| e != id).collect();
        list.insert(0, id.to_owned());
        list.truncate(MAX_RECENT_GUILD_EMOJIS);
        doc["recent_guild"] = json!(list);
    });
}

pub(crate) fn sticker_preferences(user: i64) -> (Vec<String>, HashSet<String>) {
    let doc = read();
    let recent = strings(&doc, &format!("recent_stickers_{user}")).into_iter().take(12).collect();
    let collapsed = strings(&doc, &format!("collapsed_stickers_{user}")).into_iter().take(256).collect();
    (recent, collapsed)
}

pub(crate) fn save_collapsed_stickers(user: i64, keys: &HashSet<String>) {
    update(|doc| doc[format!("collapsed_stickers_{user}")] = json!(keys.iter().take(256).collect::<Vec<_>>()));
}

pub(crate) fn remember_stickers(user: i64, ids: Vec<String>) {
    update(|doc| {
        let key = format!("recent_stickers_{user}");
        let mut list = strings(doc, &key);
        list.retain(|id| !ids.contains(id));
        doc[key] = json!(ids.into_iter().chain(list).take(12).collect::<Vec<_>>());
    });
}
