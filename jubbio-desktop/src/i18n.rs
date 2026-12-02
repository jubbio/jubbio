//! Native access to the same keys and message catalogs as React.
use serde_json::Value;
use std::{collections::HashMap, sync::{Mutex, OnceLock, RwLock}};

macro_rules! catalog {
    ($language:literal) => {
        include_str!(concat!(env!("JUBBIO_SHARED_SRC"), "/i18n/locales/", $language, ".json"))
    };
}

const CATALOGS: &[(&str, &str)] = &[
    ("tr", catalog!("tr")),
    ("en", catalog!("en")),
    ("az", catalog!("az")),
    ("uz", catalog!("uz")),
    ("es", catalog!("es")),
    ("ru", catalog!("ru")),
    ("de", catalog!("de")),
    ("nl", catalog!("nl")),
    ("el", catalog!("el")),
    ("pl", catalog!("pl")),
    ("fr", catalog!("fr")),
    ("pt", catalog!("pt")),
    ("uk", catalog!("uk")),
];

fn supported(locale: &str) -> Option<&'static str> {
    let primary = locale.split(['-', '_', '.', '@']).next()?;
    CATALOGS
        .iter()
        .find(|(code, _)| code.eq_ignore_ascii_case(primary))
        .map(|(code, _)| *code)
}

#[cfg(windows)]
fn system_language() -> Option<&'static str> {
    let mut buffer = [0u16; 85];
    // Windows writes a null-terminated locale name into the supplied buffer.
    let len = unsafe {
        windows_sys::Win32::Globalization::GetUserDefaultLocaleName(buffer.as_mut_ptr(), buffer.len() as i32)
    };
    if len <= 1 {
        return None;
    }
    supported(&String::from_utf16_lossy(&buffer[..len as usize - 1]))
}

#[cfg(target_os = "macos")]
fn system_language() -> Option<&'static str> {
    // GUI apps do not inherit the shell's `LANG`; macOS keeps its preferred languages in defaults.
    let preferred = std::process::Command::new("defaults")
        .args(["read", "-g", "AppleLanguages"])
        .output()
        .ok()
        .and_then(|output| String::from_utf8(output.stdout).ok())
        .and_then(|text| text.split('"').nth(1).and_then(supported));
    preferred.or_else(|| {
        ["LC_ALL", "LC_MESSAGES", "LANG"]
            .into_iter()
            .find_map(|key| std::env::var(key).ok().and_then(|value| supported(&value)))
    })
}

#[cfg(all(unix, not(target_os = "macos")))]
fn system_language() -> Option<&'static str> {
    ["LC_ALL", "LC_MESSAGES", "LANG"]
        .into_iter()
        .find_map(|key| std::env::var(key).ok().and_then(|value| supported(&value)))
}

static LANGUAGE: RwLock<Option<&'static str>> = RwLock::new(None);

fn default_language() -> &'static str {
    static DEFAULT: OnceLock<&str> = OnceLock::new();
    DEFAULT.get_or_init(|| {
        std::env::var("JUBBIO_LANGUAGE")
            .ok()
            .and_then(|locale| supported(&locale))
            .or_else(system_language)
            .unwrap_or("en")
    })
}

pub(crate) fn language() -> &'static str {
    LANGUAGE.read().ok().and_then(|value| *value).unwrap_or_else(default_language)
}

/// Live language switch: `code` is a supported locale or "auto" (system language). Returns whether it changed.
pub(crate) fn set_language(code: &str) -> bool {
    let next = if code == "auto" { default_language() } else { supported(code).unwrap_or_else(default_language) };
    let changed = next != language();
    if changed {
        if let Ok(mut value) = LANGUAGE.write() {
            *value = Some(next);
        }
    }
    changed
}

fn active() -> &'static Value {
    static CACHE: Mutex<Option<HashMap<&'static str, &'static Value>>> = Mutex::new(None);
    let code = language();
    let mut guard = CACHE.lock().expect("catalog cache");
    guard.get_or_insert_with(HashMap::new).entry(code).or_insert_with(|| {
        let (_, raw) = CATALOGS.iter().find(|(c, _)| *c == code).expect("supported language");
        Box::leak(Box::new(serde_json::from_str(raw).expect("valid React locale")))
    })
}

fn get<'a>(value: &'a Value, key: &str) -> Option<&'a str> {
    key.split('.')
        .try_fold(value, |node, segment| node.get(segment))?
        .as_str()
}

pub(crate) fn lookup(key: &str) -> Option<&'static str> {
    get(active(), key).or_else(|| {
        static ENGLISH: OnceLock<Value> = OnceLock::new();
        get(
            ENGLISH.get_or_init(|| serde_json::from_str(catalog!("en")).expect("valid English locale")),
            key,
        )
    })
}

pub(crate) fn tr(key: &'static str) -> &'static str {
    lookup(key).unwrap_or(key)
}

/// A key built at run time (`format!("...{x}")`, a table entry): the catalog text, or nothing when the catalogs have no such key.
pub(crate) fn tr_dynamic(key: &str) -> &'static str {
    lookup(key).unwrap_or("")
}

pub(crate) fn format(key: &str, arguments: &[(&str, &str)]) -> String {
    // Plural keys: `key_one` / `key_other` by `count`, like i18next.
    let plural = arguments
        .iter()
        .find(|(name, _)| *name == "count")
        .and_then(|(_, value)| value.parse::<i64>().ok())
        .and_then(|count| lookup(&format!("{key}_{}", if count == 1 { "one" } else { "other" })));
    let template = plural.or_else(|| lookup(key)).unwrap_or(key);
    let mut out = String::with_capacity(template.len());
    let mut remaining = template;
    while let Some((prefix, rest)) = remaining.split_once("{{") {
        out.push_str(prefix);
        let Some((name, tail)) = rest.split_once("}}") else {
            out.push_str("{{");
            out.push_str(rest);
            return out;
        };
        if let Some((_, value)) = arguments.iter().find(|(argument, _)| *argument == name.trim()) {
            out.push_str(value);
        } else {
            out.push_str("{{");
            out.push_str(name);
            out.push_str("}}");
        }
        remaining = tail;
    }
    out.push_str(remaining);
    out
}
