//! Whether a running executable really is the catalogued game (the old desktop app's `game-detection-policy`).
//! Windows only decides anything with this; names alone never count there.

use serde_json::Value;
use std::collections::HashSet;
use std::sync::OnceLock;

#[derive(serde::Deserialize)]
struct Lists {
    blocked_names: HashSet<String>,
    runtime_names: HashSet<String>,
    helper_names: HashSet<String>,
    legacy_non_windows_names: HashSet<String>,
}

fn lists() -> &'static Lists {
    static LISTS: OnceLock<Lists> = OnceLock::new();
    LISTS.get_or_init(|| {
        serde_json::from_str(include_str!("../../assets/game-process-policy.json")).expect("game process policy")
    })
}

/// Process names that are never games and never looked up.
pub(super) fn excluded(platform: &str, name: &str) -> bool {
    if platform == "windows" {
        lists().blocked_names.contains(name)
    } else {
        lists().legacy_non_windows_names.contains(name)
    }
}

/// What the file of a process says about it.
#[derive(Clone, Debug, Default)]
pub(super) struct Facts {
    pub path: String,
    pub product: String,
    pub description: String,
    pub company: String,
}

/// NFKD without diacritics, lower case, letters and digits only.
fn normalize(value: &str) -> String {
    decompose(value)
        .chars()
        .filter(|c| !('\u{300}'..='\u{36f}').contains(c))
        .flat_map(char::to_lowercase)
        .filter(|c| c.is_alphanumeric() && !('\u{300}'..='\u{36f}').contains(c))
        .collect()
}

#[cfg(windows)]
fn decompose(value: &str) -> String {
    use windows_sys::Win32::Globalization::{NormalizationKD, NormalizeString};
    let input: Vec<u16> = value.encode_utf16().collect();
    if input.is_empty() {
        return String::new();
    }
    let room = unsafe { NormalizeString(NormalizationKD, input.as_ptr(), input.len() as i32, std::ptr::null_mut(), 0) };
    let mut out = vec![0u16; room.max(0) as usize];
    let length = unsafe { NormalizeString(NormalizationKD, input.as_ptr(), input.len() as i32, out.as_mut_ptr(), room) };
    if length <= 0 {
        return value.to_owned();
    }
    String::from_utf16_lossy(&out[..length as usize])
}

#[cfg(not(windows))]
fn decompose(value: &str) -> String {
    value.to_owned()
}

fn slashed(value: &str) -> String {
    value.replace('\\', "/").to_lowercase()
}

struct Rules<'a> {
    products: Option<Vec<&'a str>>,
    publishers: Option<Vec<&'a str>>,
    suffixes: Option<Vec<&'a str>>,
}

/// The catalog's `verification_rules`; anything unexpected in them refuses the game.
fn rules(value: &Value) -> Option<Rules<'_>> {
    let object = value.as_object()?;
    if object.keys().any(|key| !matches!(key.as_str(), "product_names" | "publishers" | "path_suffixes")) {
        return None;
    }
    let list = |key: &str| -> Option<Option<Vec<&str>>> {
        let Some(value) = object.get(key) else { return Some(None) };
        let items = value.as_array().filter(|items| (1..=16).contains(&items.len()))?;
        items
            .iter()
            .map(|item| item.as_str().filter(|text| !text.trim().is_empty() && text.encode_utf16().count() <= 200))
            .collect::<Option<Vec<_>>>()
            .map(Some)
    };
    let rules = Rules { products: list("product_names")?, publishers: list("publishers")?, suffixes: list("path_suffixes")? };
    if rules.products.iter().chain(&rules.publishers).flatten().any(|value| normalize(value).is_empty()) {
        return None;
    }
    let unsafe_suffix = |value: &&str| {
        let bytes = value.as_bytes();
        (bytes.len() > 1 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':')
            || value.starts_with(['/', '\\'])
            || value.contains("..")
            || value.contains(['*', '?'])
            || slashed(value).split('/').filter(|part| !part.is_empty()).count() < 2
    };
    if rules.suffixes.iter().flatten().any(unsafe_suffix) {
        return None;
    }
    let present = [&rules.products, &rules.publishers, &rules.suffixes].iter().filter(|list| list.is_some()).count();
    (present >= 2).then_some(rules)
}

/// The folder a game library keeps this executable's game in.
fn library_folder(path: &str) -> Option<&str> {
    const LIBRARIES: [&str; 7] = [
        "steamapps/common",
        "epic games",
        "riot games",
        "ea games",
        "gog games",
        "ubisoft game launcher/games",
        "games",
    ];
    path.match_indices('/').find_map(|(at, _)| {
        let rest = &path[at + 1..];
        LIBRARIES.iter().find_map(|library| {
            let inside = rest.strip_prefix(library)?.strip_prefix('/')?;
            let (folder, _) = inside.split_once('/')?;
            (!folder.is_empty()).then_some(folder)
        })
    })
}

/// Linux: whether a running program may stand for the catalogued game. There is no version resource to read, so the
/// names that many programs share (launchers, runtimes, crash handlers, Wine's own services) only count where the
/// catalog's path rules find the game's folder, and a Wine program whose folder is known must sit where the rules say.
#[cfg_attr(not(all(unix, not(target_os = "macos"))), allow(dead_code))]
pub(super) fn approved_on_linux(name: &str, path: Option<&str>, windows: bool, verification: Option<&Value>) -> bool {
    let lists = lists();
    let name = name.to_lowercase();
    let stem = name.strip_suffix(".exe").unwrap_or(&name);
    let exe = format!("{stem}.exe");
    if windows && (lists.blocked_names.contains(&name) || WINE_SERVICES.contains(&name.as_str())) {
        return false;
    }
    let path = path.map(slashed).filter(|path| path.contains('/'));
    let suffixes = verification
        .filter(|value| !value.is_null())
        .and_then(rules)
        .and_then(|rules| rules.suffixes.map(|list| list.into_iter().map(slashed).collect::<Vec<_>>()));
    let suffix_matches = match (&path, &suffixes) {
        (Some(path), Some(list)) => list.iter().any(|suffix| path.ends_with(&format!("/{suffix}"))),
        _ => false,
    };
    let ambiguous = lists.runtime_names.contains(&exe)
        || lists.helper_names.contains(&exe)
        || LINUX_RUNTIMES.contains(&stem)
        || ["easyanticheat", "unitycrashhandler", "crashreportclient", "crashpad", "battleye"].iter().any(|helper| stem.contains(helper));
    if ambiguous {
        return suffix_matches;
    }
    // a Wine game keeps the Windows layout the rules were written for
    if windows && path.is_some() && suffixes.is_some() {
        return suffix_matches;
    }
    true
}

/// Programs Wine and Proton run for every game.
const WINE_SERVICES: [&str; 16] = [
    "winedevice.exe",
    "plugplay.exe",
    "rpcss.exe",
    "start.exe",
    "wineboot.exe",
    "winemenubuilder.exe",
    "rundll32.exe",
    "iexplore.exe",
    "mscorsvw.exe",
    "steam.exe",
    "steamwebhelper.exe",
    "steamerrorreporter.exe",
    "steamerrorreporter64.exe",
    "wineconsole.exe",
    "cmd.exe",
    "regsvr32.exe",
];

/// Interpreters and toolkits that run many programs on Linux under one name.
const LINUX_RUNTIMES: [&str; 18] = [
    "java", "javaw", "python", "python2", "python3", "node", "electron", "dotnet", "mono", "mono-sgen", "bash", "sh",
    "lua", "luajit", "ruby", "perl", "love", "jubbio",
];

pub(super) fn approved(facts: &Facts, process_name: &str, title: &str, verification: Option<&Value>) -> bool {
    if facts.path.is_empty() {
        return false;
    }
    let path = slashed(&facts.path);
    let exe = path.rsplit('/').next().unwrap_or_default();
    let lists = lists();
    if lists.blocked_names.contains(exe) || exe != process_name.to_lowercase() {
        return false;
    }
    let system = ["windows", "winnt"].iter().any(|root| {
        ["system32", "syswow64", "winsxs", "servicing"].iter().any(|folder| path.contains(&format!("/{root}/{folder}/")))
    });
    if path.starts_with("//") || system {
        return false;
    }
    let (company, product, description) = (normalize(&facts.company), normalize(&facts.product), normalize(&facts.description));
    // Codex the application and Codex the game may share the file name, never the publisher or product.
    if (company.contains("openai") && (exe == "codex.exe" || product.contains("codex")))
        || product == "microsoftwindowsoperatingsystem"
    {
        return false;
    }
    let ambiguous = lists.runtime_names.contains(exe) || lists.helper_names.contains(exe);
    if let Some(value) = verification.filter(|value| !value.is_null()) {
        let Some(rules) = rules(value) else { return false };
        return !(ambiguous && rules.suffixes.is_none())
            && rules.products.is_none_or(|list| list.iter().any(|value| normalize(value) == product))
            && rules.publishers.is_none_or(|list| list.iter().any(|value| normalize(value) == company))
            && rules.suffixes.is_none_or(|list| list.iter().any(|value| path.ends_with(&format!("/{}", slashed(value)))));
    }
    const HELPERS: [&str; 5] = ["easyanticheat", "unitycrashhandler", "crashreportclient", "crashpadhandler", "battleye"];
    if ambiguous || HELPERS.iter().any(|helper| product.contains(helper) || description.contains(helper)) {
        return false;
    }
    let title = normalize(title);
    if title.chars().count() < 3 {
        return false;
    }
    library_folder(&path).is_some_and(|folder| product == title || description == title || normalize(folder) == title)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn facts(path: &str) -> Facts {
        Facts { path: path.into(), ..Default::default() }
    }

    #[test]
    fn without_rules_the_game_must_sit_in_its_own_library_folder() {
        let steam = facts(r"D:\SteamLibrary\steamapps\common\Hades\hades.exe");
        assert!(approved(&steam, "hades.exe", "Hades", None));
        assert!(!approved(&steam, "hades.exe", "Other Game", None));
        assert!(!approved(&facts(r"C:\Tools\hades.exe"), "hades.exe", "Hades", None));
        assert!(!approved(&facts(r"C:\Windows\System32\hades.exe"), "hades.exe", "Hades", None));
        assert!(!approved(&Facts::default(), "hades.exe", "Hades", None));
    }

    #[test]
    fn linux_trusts_plain_names_but_not_shared_ones() {
        assert!(approved_on_linux("factorio", Some("/home/me/Games/factorio/bin/x64/factorio"), false, None));
        assert!(approved_on_linux("hades.exe", Some("Z:\\Games\\Hades\\hades.exe"), true, None));
        assert!(!approved_on_linux("java", Some("/usr/bin/java"), false, None));
        assert!(!approved_on_linux("launcher.exe", Some("C:\\Foo\\launcher.exe"), true, None));
        assert!(!approved_on_linux("services.exe", Some("C:\\windows\\system32\\services.exe"), true, None));
        assert!(!approved_on_linux("steam.exe", Some("C:\\Program Files (x86)\\Steam\\steam.exe"), true, None));
        let rules = json!({"publishers": ["Foo"], "path_suffixes": ["Foo/launcher.exe"]});
        assert!(approved_on_linux("launcher.exe", Some("C:\\Games\\Foo\\launcher.exe"), true, Some(&rules)));
        assert!(!approved_on_linux("launcher.exe", Some("C:\\Games\\Bar\\launcher.exe"), true, Some(&rules)));
        // the same rules cannot be checked against a native build's own layout
        let rules = json!({"publishers": ["Foo"], "path_suffixes": ["Binaries/Win64/foo.exe"]});
        assert!(approved_on_linux("foo", Some("/opt/foo/foo"), false, Some(&rules)));
        assert!(!approved_on_linux("foo.exe", Some("C:\\Other\\foo.exe"), true, Some(&rules)));
    }

    #[test]
    fn rules_need_two_known_keys_and_all_of_them_must_match() {
        let mut game = facts(r"C:\Apps\Foo\bin\foo.exe");
        game.company = "Foo Studio".into();
        let good = json!({"publishers": ["Foo Studio"], "path_suffixes": ["bin/foo.exe"]});
        assert!(approved(&game, "foo.exe", "Foo", Some(&good)));
        for bad in [
            json!({"publishers": ["Foo Studio"]}),
            json!({"publishers": ["Foo Studio"], "path_suffixes": ["foo.exe"]}),
            json!({"publishers": ["Foo Studio"], "path_suffixes": ["bin/foo.exe"], "extra": 1}),
            json!({"publishers": ["Someone Else"], "path_suffixes": ["bin/foo.exe"]}),
        ] {
            assert!(!approved(&game, "foo.exe", "Foo", Some(&bad)), "{bad}");
        }
    }
}
