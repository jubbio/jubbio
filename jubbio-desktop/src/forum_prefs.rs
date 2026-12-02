//! What the web keeps in `localStorage` under `forum_prefs_<channelId>` (`forumStore.ts`
//! `loadPrefs` / `savePrefs`): the sort order, layout, status filter and tag filter chosen in the
//! forum toolbar. Stored per channel in `Jubbio/forum-prefs.json`.
use serde_json::{json, Value};

#[derive(Default, Clone)]
pub struct Prefs {
    pub sort: Option<String>,
    pub layout: Option<String>,
    pub status: Option<String>,
    pub tag_ids: Vec<String>,
}

fn path() -> Option<std::path::PathBuf> {
    Some(crate::platform::prefs_dir()?.join("forum-prefs.json"))
}

fn read() -> Value {
    path()
        .and_then(|path| std::fs::read_to_string(path).ok())
        .and_then(|text| serde_json::from_str::<Value>(&text).ok())
        .filter(Value::is_object)
        .unwrap_or_else(|| json!({}))
}

pub fn load(channel: &str) -> Prefs {
    let doc = read();
    let entry = &doc[channel];
    let text = |key: &str| entry[key].as_str().filter(|value| !value.is_empty()).map(str::to_owned);
    Prefs {
        sort: text("sort"),
        layout: text("layout"),
        status: text("status"),
        tag_ids: entry["tag_ids"]
            .as_array()
            .map(|list| list.iter().filter_map(|v| v.as_str().map(str::to_owned)).collect())
            .unwrap_or_default(),
    }
}

/// Web `savePrefs`: merges `changes` into the channel's stored preferences.
pub fn save(channel: &str, changes: Value) {
    let Some(path) = path() else { return };
    let mut doc = read();
    if !doc[channel].is_object() {
        doc[channel] = json!({});
    }
    if let (Some(entry), Some(changes)) = (doc[channel].as_object_mut(), changes.as_object()) {
        for (key, value) in changes {
            entry.insert(key.clone(), value.clone());
        }
    }
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    if let Ok(text) = serde_json::to_string(&doc) {
        let _ = std::fs::write(path, text);
    }
}
