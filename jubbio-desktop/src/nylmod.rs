//! NylMod: mods loaded from `.nmd` files (a small JSON document, see `assets/mods/README.md`).
//!
//! A mod switches on features of this client and can carry a theme. Installed mods are copied to
//! `<prefs>/mods/<id>.nmd`; which of them are on is kept in `<prefs>/mods/state.json`. The built-in
//! "show deleted messages" mod ships with the app and is on until it is switched off.
mod page;

use crate::app_api::Message;
use serde_json::Value;
use std::collections::{BTreeMap, HashMap, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, RwLock};

/// The current `.nmd` format.
const FORMAT: i64 = 1;
const MAX_FILE: u64 = 256 * 1024;
pub(crate) const EXTENSION: &str = "nmd";
const BUILTIN: &str = include_str!("../assets/mods/show-deleted-messages.nmd");

/// The features a mod can switch on: (key, Turkish label, English label).
pub(crate) const FEATURES: &[(&str, &str, &str)] = &[(
    "show_deleted_messages",
    "Silinen mesajları göster",
    "Show deleted messages",
)];

/// A theme carried by a mod (the arguments of `theme::apply`).
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct ModTheme {
    pub base: String,
    pub hue: Option<f64>,
    pub mode: String,
    pub intensity: String,
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct NylMod {
    pub id: String,
    pub name: String,
    pub version: String,
    pub author: String,
    pub description: String,
    /// Known features and whether the mod switches them on, in the file's order.
    pub features: Vec<(String, bool)>,
    /// Feature keys this client does not know.
    pub unknown: Vec<String>,
    pub theme: Option<ModTheme>,
    pub builtin: bool,
    pub enabled: bool,
}

impl NylMod {
    fn has(&self, feature: &str) -> bool {
        self.enabled && self.features.iter().any(|(key, on)| key == feature && *on)
    }
}

/// Reads a `.nmd` document. The message of an error is shown to the user as it is.
pub(crate) fn parse(text: &str) -> Result<NylMod, String> {
    let text = text.trim_start_matches('\u{feff}');
    let value: Value = serde_json::from_str(text).map_err(|error| format!("{} ({error})", t("invalidJson")))?;
    let object = value.as_object().ok_or_else(|| t("invalidJson").to_owned())?;
    if object.get("nylmod").and_then(Value::as_i64) != Some(FORMAT) {
        return Err(t("unsupportedFormat").to_owned());
    }
    let text_field = |key: &str, max: usize| -> String {
        object
            .get(key)
            .and_then(Value::as_str)
            .map(str::trim)
            .unwrap_or_default()
            .chars()
            .take(max)
            .collect()
    };
    let id = text_field("id", 64);
    if id.is_empty()
        || !id
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || matches!(c, '.' | '-' | '_'))
        || id.starts_with('.')
    {
        return Err(t("invalidId").to_owned());
    }
    let name = text_field("name", 64);
    if name.is_empty() {
        return Err(t("missingName").to_owned());
    }
    let mut features = Vec::new();
    let mut unknown = Vec::new();
    if let Some(list) = object.get("features") {
        let list = list.as_object().ok_or_else(|| t("invalidFeatures").to_owned())?;
        for (key, on) in list {
            let on = on.as_bool().ok_or_else(|| t("invalidFeatures").to_owned())?;
            if FEATURES.iter().any(|(known, _, _)| known == key) {
                features.push((key.clone(), on));
            } else {
                unknown.push(key.clone());
            }
        }
    }
    let theme = match object.get("theme") {
        None | Some(Value::Null) => None,
        Some(theme) => Some(parse_theme(theme)?),
    };
    Ok(NylMod {
        id,
        name,
        version: text_field("version", 32),
        author: text_field("author", 64),
        description: text_field("description", 600),
        features,
        unknown,
        theme,
        builtin: false,
        enabled: true,
    })
}

fn parse_theme(value: &Value) -> Result<ModTheme, String> {
    let invalid = || t("invalidTheme").to_owned();
    let object = value.as_object().ok_or_else(invalid)?;
    let pick = |key: &str, allowed: &[&str], default: &str| -> Result<String, String> {
        match object.get(key) {
            None | Some(Value::Null) => Ok(default.to_owned()),
            Some(Value::String(text)) if allowed.contains(&text.as_str()) => Ok(text.clone()),
            _ => Err(invalid()),
        }
    };
    let base = pick("base", &["custom", "dark", "dark_v2", "light", "system"], "custom")?;
    let hue = match object.get("accent_hue") {
        None | Some(Value::Null) => None,
        Some(hue) => {
            let hue = hue
                .as_f64()
                .filter(|hue| *hue == -1.0 || (0.0..=360.0).contains(hue))
                .ok_or_else(invalid)?;
            Some(hue)
        }
    };
    if base == "custom" && hue.is_none() {
        return Err(invalid());
    }
    Ok(ModTheme {
        base,
        hue,
        mode: pick("mode", &["dark", "light"], "dark")?,
        intensity: pick("intensity", &["vivid", "pastel"], "vivid")?,
    })
}

// ---------------------------------------------------------------------------
// The installed mods
// ---------------------------------------------------------------------------

struct Registry {
    mods: Vec<NylMod>,
    /// id → on, for every mod that was ever switched.
    state: BTreeMap<String, bool>,
}

static REGISTRY: RwLock<Option<Registry>> = RwLock::new(None);

fn mods_dir() -> Option<PathBuf> {
    Some(crate::platform::prefs_dir()?.join("mods"))
}

fn builtin() -> NylMod {
    let mut builtin = parse(BUILTIN).expect("built-in NylMod");
    builtin.builtin = true;
    builtin
}

fn load() -> Registry {
    let dir = mods_dir();
    let state: BTreeMap<String, bool> = dir
        .as_ref()
        .and_then(|dir| std::fs::read(dir.join("state.json")).ok())
        .and_then(|bytes| serde_json::from_slice(&bytes).ok())
        .unwrap_or_default();
    let mut mods = vec![builtin()];
    let mut files: Vec<PathBuf> = dir
        .and_then(|dir| std::fs::read_dir(dir).ok())
        .into_iter()
        .flatten()
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| path.extension().and_then(|ext| ext.to_str()) == Some(EXTENSION))
        .collect();
    files.sort();
    for path in files {
        let Ok(found) = read_file(&path) else { continue };
        if mods.iter().any(|known| known.id == found.id) {
            continue;
        }
        mods.push(found);
    }
    for entry in &mut mods {
        entry.enabled = state.get(&entry.id).copied().unwrap_or(true);
    }
    Registry { mods, state }
}

fn read_file(path: &Path) -> Result<NylMod, String> {
    let size = std::fs::metadata(path).map_err(|error| error.to_string())?.len();
    if size > MAX_FILE {
        return Err(t("tooLarge").to_owned());
    }
    let bytes = std::fs::read(path).map_err(|error| error.to_string())?;
    let text = String::from_utf8(bytes).map_err(|_| t("invalidJson").to_owned())?;
    parse(&text)
}

fn with_registry<T>(read: impl FnOnce(&Registry) -> T) -> T {
    {
        let guard = REGISTRY.read().unwrap();
        if let Some(registry) = guard.as_ref() {
            return read(registry);
        }
    }
    let mut guard = REGISTRY.write().unwrap();
    read(guard.get_or_insert_with(load))
}

fn with_registry_mut<T>(change: impl FnOnce(&mut Registry) -> T) -> T {
    let mut guard = REGISTRY.write().unwrap();
    change(guard.get_or_insert_with(load))
}

fn save_state(state: &BTreeMap<String, bool>) {
    let Some(dir) = mods_dir() else { return };
    let _ = std::fs::create_dir_all(&dir);
    let _ = std::fs::write(
        dir.join("state.json"),
        serde_json::to_string_pretty(state).unwrap_or_default(),
    );
}

/// The installed mods, the built-in one first.
pub(crate) fn mods() -> Vec<NylMod> {
    with_registry(|registry| registry.mods.clone())
}

pub(crate) fn feature_on(feature: &str) -> bool {
    with_registry(|registry| registry.mods.iter().any(|entry| entry.has(feature)))
}

pub(crate) fn show_deleted_messages() -> bool {
    feature_on("show_deleted_messages")
}

/// The theme of the first enabled mod that has one.
pub(crate) fn theme() -> Option<ModTheme> {
    with_registry(|registry| {
        registry
            .mods
            .iter()
            .filter(|entry| entry.enabled)
            .find_map(|entry| entry.theme.clone())
    })
}

pub(crate) fn set_enabled(id: &str, enabled: bool) {
    with_registry_mut(|registry| {
        for entry in registry.mods.iter_mut().filter(|entry| entry.id == id) {
            entry.enabled = enabled;
        }
        registry.state.insert(id.to_owned(), enabled);
        save_state(&registry.state);
    });
    if !show_deleted_messages() {
        DELETED.lock().unwrap().take();
        REMEMBERED.lock().unwrap().take();
    }
}

/// Checks a `.nmd` file and copies it to the mods folder (a mod with the same id is replaced). Blocking.
pub(crate) fn install(path: &Path) -> Result<NylMod, String> {
    let mut found = read_file(path)?;
    if found.id == builtin().id {
        return Err(t("builtinId").to_owned());
    }
    let dir = mods_dir().ok_or_else(|| t("noFolder").to_owned())?;
    std::fs::create_dir_all(&dir).map_err(|error| error.to_string())?;
    std::fs::copy(path, dir.join(format!("{}.{EXTENSION}", found.id))).map_err(|error| error.to_string())?;
    found.enabled = true;
    let installed = found.clone();
    with_registry_mut(|registry| {
        registry.state.insert(found.id.clone(), true);
        save_state(&registry.state);
        match registry.mods.iter_mut().find(|entry| entry.id == found.id) {
            Some(entry) => *entry = found,
            None => registry.mods.push(found),
        }
    });
    Ok(installed)
}

/// Deletes an installed mod (the built-in one stays; it can only be switched off).
pub(crate) fn remove(id: &str) -> Result<(), String> {
    if id == builtin().id {
        return Err(t("builtinRemove").to_owned());
    }
    if let Some(dir) = mods_dir() {
        let file = dir.join(format!("{id}.{EXTENSION}"));
        if file.exists() {
            std::fs::remove_file(file).map_err(|error| error.to_string())?;
        }
    }
    with_registry_mut(|registry| {
        registry.mods.retain(|entry| entry.id != id);
        registry.state.remove(id);
        save_state(&registry.state);
    });
    Ok(())
}

pub(crate) fn folder() -> Option<PathBuf> {
    mods_dir()
}

// ---------------------------------------------------------------------------
// Deleted messages
// ---------------------------------------------------------------------------

const KEPT_PER_CHANNEL: usize = 200;

/// Messages others deleted while they were on screen, by channel, so a reloaded channel still shows them.
static DELETED: Mutex<Option<HashMap<String, VecDeque<Message>>>> = Mutex::new(None);

/// Marks the message deleted (instead of taking it away) when the feature is on. Returns whether it was kept.
pub(crate) fn keep_deleted(message: &mut Message, me: Option<&str>) -> bool {
    if !show_deleted_messages() {
        return false;
    }
    let own = me.is_some_and(|me| {
        message.author_id == me
            || message
                .author
                .as_ref()
                .is_some_and(|author| author.id.to_string() == me)
    });
    // the user's own deletions, ephemeral and pending rows go as before
    if own || message.ephemeral || message.deferred || message.id.is_empty() {
        return false;
    }
    if message.deleted_at.is_none() {
        message.deleted_at = Some(chrono::Utc::now().to_rfc3339());
    }
    let mut guard = DELETED.lock().unwrap();
    let kept = guard
        .get_or_insert_with(HashMap::new)
        .entry(message.channel_id.clone())
        .or_default();
    kept.retain(|row| row.id != message.id);
    kept.push_back(message.clone());
    while kept.len() > KEPT_PER_CHANNEL {
        kept.pop_front();
    }
    true
}

const REMEMBERED_PER_CHANNEL: usize = 50;
const REMEMBERED_CHANNELS: usize = 256;

/// The latest messages of channels that are not open (from the gateway), so one deleted there is still known.
static REMEMBERED: Mutex<Option<(HashMap<String, VecDeque<Message>>, VecDeque<String>)>> = Mutex::new(None);

/// Keeps a newly created message for a while (only while the feature is on).
pub(crate) fn remember_created(raw: &Value) {
    if !show_deleted_messages() {
        return;
    }
    let Ok(message) = serde_json::from_value::<Message>(raw.clone()) else {
        return;
    };
    if message.id.is_empty() || message.channel_id.is_empty() {
        return;
    }
    let mut guard = REMEMBERED.lock().unwrap();
    let (channels, order) = guard.get_or_insert_with(Default::default);
    if !channels.contains_key(&message.channel_id) {
        order.push_back(message.channel_id.clone());
        while order.len() > REMEMBERED_CHANNELS {
            if let Some(oldest) = order.pop_front() {
                channels.remove(&oldest);
            }
        }
    }
    let rows = channels.entry(message.channel_id.clone()).or_default();
    rows.push_back(message);
    while rows.len() > REMEMBERED_PER_CHANNEL {
        rows.pop_front();
    }
}

/// A message of a channel that is not open was deleted: if it was remembered, it is kept as deleted.
pub(crate) fn keep_remembered(channel: &str, message_id: &str, me: Option<&str>) {
    let found = {
        let mut guard = REMEMBERED.lock().unwrap();
        guard.as_mut().and_then(|(channels, _)| {
            let rows = channels.get_mut(channel)?;
            let at = rows.iter().position(|row| row.id == message_id)?;
            rows.remove(at)
        })
    };
    if let Some(mut message) = found {
        keep_deleted(&mut message, me);
    }
}

pub(crate) fn has_deleted(channel: &str) -> bool {
    show_deleted_messages()
        && DELETED
            .lock()
            .unwrap()
            .as_ref()
            .is_some_and(|map| map.get(channel).is_some_and(|rows| !rows.is_empty()))
}

/// The deleted messages kept for a channel.
pub(crate) fn deleted_in(channel: &str) -> Vec<Message> {
    if !show_deleted_messages() {
        return Vec::new();
    }
    DELETED
        .lock()
        .unwrap()
        .as_ref()
        .and_then(|map| map.get(channel))
        .map(|rows| rows.iter().cloned().collect())
        .unwrap_or_default()
}

/// Puts the kept deleted messages of a channel back into a freshly loaded history, in time order. Only messages
/// within the loaded time range go back, so an older page does not get them out of place.
pub(crate) fn restore_deleted(rows: &mut Vec<Message>, channel: &str) -> bool {
    let kept = deleted_in(channel);
    if kept.is_empty() || rows.is_empty() {
        return false;
    }
    let time = |row: &Message| chrono::DateTime::parse_from_rfc3339(&row.created_at).ok();
    let oldest = rows.iter().filter_map(time).min();
    let mut changed = false;
    for message in kept {
        if rows.iter().any(|row| row.id == message.id) {
            continue;
        }
        let Some(created) = time(&message) else { continue };
        if oldest.is_none_or(|oldest| created < oldest) {
            continue;
        }
        let at = rows
            .iter()
            .position(|row| time(row).is_some_and(|row| row > created))
            .unwrap_or(rows.len());
        rows.insert(at, message);
        changed = true;
    }
    changed
}

#[cfg(test)]
fn forget_deleted() {
    DELETED.lock().unwrap().take();
}

// ---------------------------------------------------------------------------
// Strings (Turkish and English; the shared catalogs belong to the web app)
// ---------------------------------------------------------------------------

pub(crate) fn t(key: &str) -> &'static str {
    let turkish = crate::i18n::language() == "tr";
    let pick = |tr: &'static str, en: &'static str| if turkish { tr } else { en };
    match key {
        "tab" => pick("Mod Menü", "Mod Menu"),
        "title" => pick("NylMod Mod Menü", "NylMod Mod Menu"),
        "subtitle" => pick(
            ".nmd uzantılı NylMod dosyalarıyla uygulamaya yeni özellikler ve temalar ekle.",
            "Add features and themes to the app with NylMod (.nmd) files.",
        ),
        "load" => pick("NylMod yükle (.nmd)", "Load NylMod (.nmd)"),
        "openFolder" => pick("Mod klasörü", "Mods folder"),
        "installed" => pick("Yüklü modlar", "Installed mods"),
        "installedDesc" => pick(
            "Bir modu kapatmak, dosyasını silmeden etkisini kaldırır.",
            "Switching a mod off removes its effect without deleting its file.",
        ),
        "builtin" => pick("Yerleşik", "Built-in"),
        "remove" => pick("Kaldır", "Remove"),
        "by" => pick("Yapımcı", "By"),
        "features" => pick("Özellikler", "Features"),
        "theme" => pick("Tema", "Theme"),
        "unsupported" => pick("desteklenmiyor", "not supported"),
        "loaded" => pick("Mod yüklendi", "Mod loaded"),
        "removed" => pick("Mod kaldırıldı", "Mod removed"),
        "loadFailed" => pick("Mod yüklenemedi", "The mod could not be loaded"),
        "fileFilter" => pick("NylMod dosyası", "NylMod file"),
        "invalidJson" => pick(
            "Dosya geçerli bir NylMod (JSON) belgesi değil",
            "The file is not a valid NylMod (JSON) document",
        ),
        "unsupportedFormat" => pick(
            "Desteklenmeyen NylMod sürümü (\"nylmod\": 1 olmalı)",
            "Unsupported NylMod version (\"nylmod\" must be 1)",
        ),
        "invalidId" => pick(
            "Geçersiz mod kimliği (küçük harf, rakam, . - _)",
            "Invalid mod id (lower case letters, digits, . - _)",
        ),
        "missingName" => pick("Modun adı yok", "The mod has no name"),
        "invalidFeatures" => pick("\"features\" alanı geçersiz", "The \"features\" field is invalid"),
        "invalidTheme" => pick("\"theme\" alanı geçersiz", "The \"theme\" field is invalid"),
        "tooLarge" => pick(
            "Dosya çok büyük (en fazla 256 KB)",
            "The file is too large (256 KB at most)",
        ),
        "builtinId" => pick("Bu kimlik yerleşik moda ait", "This id belongs to the built-in mod"),
        "builtinRemove" => pick(
            "Yerleşik mod kaldırılamaz, yalnızca kapatılabilir",
            "The built-in mod can only be switched off",
        ),
        "noFolder" => pick("Mod klasörü bulunamadı", "The mods folder could not be found"),
        "formatHint" => pick(
            "Biçim: assets/mods/README.md. Yeni modlar yüklendikleri anda açılır.",
            "Format: assets/mods/README.md. New mods are switched on as soon as they are loaded.",
        ),
        "deletedLabel" => pick("Silindi", "Deleted"),
        _ => "",
    }
}

pub(crate) fn feature_label(key: &str) -> &'static str {
    let turkish = crate::i18n::language() == "tr";
    FEATURES
        .iter()
        .find(|(known, _, _)| *known == key)
        .map(|(_, tr, en)| if turkish { *tr } else { *en })
        .unwrap_or("")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_builtin_mod_shows_deleted_messages() {
        let builtin = builtin();
        assert!(builtin.builtin);
        assert_eq!(builtin.features, vec![("show_deleted_messages".to_owned(), true)]);
        assert!(builtin.has("show_deleted_messages"));
    }

    #[test]
    fn a_mod_needs_the_format_an_id_and_a_name() {
        assert!(parse("not json").is_err());
        assert!(parse(r#"{"id":"a","name":"A"}"#).is_err());
        assert!(parse(r#"{"nylmod":2,"id":"a","name":"A"}"#).is_err());
        assert!(parse(r#"{"nylmod":1,"id":"Bad Id","name":"A"}"#).is_err());
        assert!(parse(r#"{"nylmod":1,"id":"../x","name":"A"}"#).is_err());
        assert!(parse(r#"{"nylmod":1,"id":"a","name":" "}"#).is_err());
        let ok = parse("\u{feff}{\"nylmod\":1,\"id\":\"me.mod\",\"name\":\"Mine\",\"features\":{\"show_deleted_messages\":false,\"x\":true}}")
            .unwrap();
        assert_eq!(ok.features, vec![("show_deleted_messages".to_owned(), false)]);
        assert_eq!(ok.unknown, vec!["x".to_owned()]);
        assert!(!ok.has("show_deleted_messages"));
    }

    #[test]
    fn themes_are_checked() {
        let themed =
            parse(r#"{"nylmod":1,"id":"t","name":"T","theme":{"accent_hue":280,"intensity":"pastel"}}"#).unwrap();
        assert_eq!(
            themed.theme,
            Some(ModTheme {
                base: "custom".into(),
                hue: Some(280.0),
                mode: "dark".into(),
                intensity: "pastel".into()
            })
        );
        assert!(parse(r#"{"nylmod":1,"id":"t","name":"T","theme":{"base":"custom"}}"#).is_err());
        assert!(parse(r#"{"nylmod":1,"id":"t","name":"T","theme":{"accent_hue":400}}"#).is_err());
        assert!(parse(r#"{"nylmod":1,"id":"t","name":"T","theme":{"base":"light"}}"#)
            .unwrap()
            .theme
            .is_some());
    }

    #[test]
    fn kept_deleted_messages_go_back_in_time_order() {
        let row = |id: &str, at: &str| Message {
            id: id.into(),
            channel_id: "c".into(),
            created_at: at.into(),
            ..Default::default()
        };
        let mut rows = vec![row("1", "2026-01-01T10:00:00Z"), row("3", "2026-01-01T12:00:00Z")];
        {
            let mut guard = DELETED.lock().unwrap();
            let map = guard.get_or_insert_with(HashMap::new);
            let mut deleted = row("2", "2026-01-01T11:00:00Z");
            deleted.deleted_at = Some("2026-01-01T13:00:00Z".into());
            map.insert(
                "c".into(),
                VecDeque::from(vec![deleted, row("0", "2025-01-01T00:00:00Z")]),
            );
        }
        if show_deleted_messages() {
            assert!(restore_deleted(&mut rows, "c"));
            assert_eq!(
                rows.iter().map(|row| row.id.as_str()).collect::<Vec<_>>(),
                ["1", "2", "3"]
            );
        }
        forget_deleted();
    }
}
