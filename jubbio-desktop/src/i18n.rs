//! Native access to the same keys and message catalogs as React.
use std::sync::{OnceLock, RwLock};

macro_rules! catalog {
    ($language:literal) => {
        include_bytes!(concat!(env!("OUT_DIR"), "/", $language, ".catalog"))
    };
}

const CATALOGS: &[(&str, &[u8])] = &[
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
    ("ar", catalog!("ar")),
];

pub(crate) fn rtl() -> bool {
    language() == "ar"
}

/// Keep URLs, Latin names and numeric codes left aligned in the Arabic UI.
/// Only change placement. The stored and copied string stays in logical order.
fn paragraph_rtl(value: &str) -> bool {
    use unicode_bidi::{bidi_class, BidiClass};
    let mut number = false;
    for ch in value.chars() {
        match bidi_class(ch) {
            BidiClass::AL | BidiClass::R => return true,
            BidiClass::L => return false,
            BidiClass::EN | BidiClass::AN => number = true,
            _ => {}
        }
    }
    !number
}

pub(crate) fn content_rtl(value: &str) -> bool {
    rtl() && paragraph_rtl(value)
}

#[test]
fn arabic_paragraphs_distinguish_mixed_text_from_links_and_codes() {
    for value in ["🎉 مرحبًا Jubbio!", "2026 · مسابقة", "شكراً @test", ""] {
        assert!(paragraph_rtl(value), "{value}");
    }
    for value in ["https://jubbio.com/عربي", "user_42", "123456", "١٢٣٤٥٦", "/help مرحبا"] {
        assert!(!paragraph_rtl(value), "{value}");
    }
}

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

pub(crate) fn default_language() -> &'static str {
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

fn get(data: &'static [u8], key: &str) -> Option<&'static str> {
    let offset = |at: usize| u32::from_le_bytes(data[at..at + 4].try_into().unwrap()) as usize;
    let (mut low, mut high) = (0, offset(0) / 8);
    while low < high {
        let mid = (low + high) / 2;
        let at = mid * 8;
        let value = offset(at + 4);
        match data[offset(at)..value].cmp(key.as_bytes()) {
            std::cmp::Ordering::Less => low = mid + 1,
            std::cmp::Ordering::Greater => high = mid,
            std::cmp::Ordering::Equal => return std::str::from_utf8(&data[value..offset(at + 8)]).ok(),
        }
    }
    None
}

pub(crate) fn lookup(key: &str) -> Option<&'static str> {
    let language = language();
    let (_, data) = CATALOGS.iter().find(|(code, _)| *code == language)?;
    get(data, key).or_else(|| if language == "en" { None } else { get(catalog!("en"), key) })
}

#[test]
fn packed_catalogs_preserve_nested_strings() {
    fn check(data: &'static [u8], prefix: &str, node: &serde_json::Value) {
        if let Some(text) = node.as_str() {
            assert_eq!(get(data, prefix), Some(text), "{prefix}");
        } else if let Some(map) = node.as_object() {
            for (key, value) in map.iter().filter(|(key, _)| !key.contains('.')) {
                let key = if prefix.is_empty() { key.clone() } else { format!("{prefix}.{key}") };
                check(data, &key, value);
            }
        }
    }
    for (code, data) in CATALOGS {
        let raw = std::fs::read(format!("{}/i18n/locales/{code}.json", env!("JUBBIO_SHARED_SRC"))).unwrap();
        check(data, "", &serde_json::from_slice(&raw).unwrap());
        assert_eq!(get(data, "___missing___"), None);
    }
}

pub(crate) fn tr(key: &'static str) -> &'static str {
    lookup(key).unwrap_or(key)
}

/// A key built at run time (`format!("...{x}")`, a table entry): the catalog text, or nothing when the catalogs have no such key.
pub(crate) fn tr_dynamic(key: &str) -> &'static str {
    lookup(key).unwrap_or("")
}

// Integer cardinal categories used by i18next (Intl.PluralRules) for the supported locales.
fn plural_suffix(language: &str, count: i64) -> &'static str {
    let n = count.unsigned_abs();
    match language {
        "ar" if n == 0 => "zero",
        "ar" if n == 2 => "two",
        "ar" if (3..=10).contains(&(n % 100)) => "few",
        "ar" if (11..=99).contains(&(n % 100)) => "many",
        _ if n == 1 => "one",
        "fr" | "pt" if n == 0 => "one",
        "es" | "fr" | "pt" if n > 0 && n % 1_000_000 == 0 => "many",
        "ru" | "uk" if n % 10 == 1 && n % 100 != 11 => "one",
        "ru" | "uk" | "pl" if (2..=4).contains(&(n % 10)) && !(12..=14).contains(&(n % 100)) => "few",
        "ru" | "uk" | "pl" => "many",
        _ => "other",
    }
}

#[test]
fn integer_plural_categories_match_web() {
    for lang in ["ru", "uk", "pl"] {
        assert_eq!(plural_suffix(lang, 1), "one");
        assert_eq!(plural_suffix(lang, 21), if lang == "pl" { "many" } else { "one" });
        for count in [2, 3, 4, 22, -24] {
            assert_eq!(plural_suffix(lang, count), "few");
        }
        for count in [0, 5, 11, 12, 13, 14, 111, 112] {
            assert_eq!(plural_suffix(lang, count), "many");
        }
    }
    for lang in ["fr", "pt", "es"] {
        assert_eq!(plural_suffix(lang, 0), if lang == "es" { "other" } else { "one" });
        assert_eq!(plural_suffix(lang, 1_000_000), "many");
    }
    assert_eq!(plural_suffix("tr", 0), "other");
    assert_eq!(plural_suffix("en", -1), "one");
}

#[test]
fn arabic_catalog_and_number_categories() {
    assert_eq!(supported("ar_EG.UTF-8"), Some("ar"));
    assert_eq!(supported("AR-SA"), Some("ar"));
    assert_eq!(get(catalog!("ar"), "common.save"), Some("حفظ"));
    for (n, suffix) in [
        (0, "zero"), (1, "one"), (2, "two"), (3, "few"), (10, "few"), (11, "many"),
        (99, "many"), (100, "other"), (102, "other"), (103, "few"), (-112, "many"),
    ] {
        assert_eq!(plural_suffix("ar", n), suffix);
    }
}

pub(crate) fn format(key: &str, arguments: &[(&str, &str)]) -> String {
    let plural = arguments
        .iter()
        .find(|(name, _)| *name == "count")
        .and_then(|(_, value)| value.parse::<i64>().ok())
        .and_then(|count| {
            let suffix = plural_suffix(language(), count);
            let localized = lookup(&format!("{key}_{suffix}"));
            if localized.is_none() && matches!(suffix, "zero" | "two" | "few" | "many") {
                lookup(&format!("{key}_other"))
            } else {
                localized
            }
        });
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
