//! Whether a running executable really is the catalogued game (the old desktop app's `game-detection-policy`).
//! Windows only decides anything with this; names alone never count there.

use serde_json::Value;
use std::collections::HashSet;
use std::sync::OnceLock;

#[derive(serde::Deserialize)]
struct RawLists {
    blocked_names: HashSet<String>,
    runtime_names: HashSet<String>,
    helper_names: HashSet<String>,
    legacy_non_windows_names: HashSet<String>,
    #[serde(default)]
    blocked_publishers: Vec<String>,
}

struct Lists {
    blocked_names: HashSet<String>,
    runtime_names: HashSet<String>,
    helper_names: HashSet<String>,
    legacy_non_windows_names: HashSet<String>,
    blocked_publishers: Vec<String>,
}

fn lists() -> &'static Lists {
    static LISTS: OnceLock<Lists> = OnceLock::new();
    LISTS.get_or_init(|| {
        let raw: RawLists =
            serde_json::from_str(include_str!("../../assets/game-process-policy.json")).expect("game process policy");
        let blocked_publishers = raw
            .blocked_publishers
            .iter()
            .map(|name| normalize(name))
            .filter(|name| !name.is_empty())
            .collect();
        Lists {
            blocked_names: raw.blocked_names,
            runtime_names: raw.runtime_names,
            helper_names: raw.helper_names,
            legacy_non_windows_names: raw.legacy_non_windows_names,
            blocked_publishers,
        }
    })
}

/// Process names that are never games and never looked up.
pub(super) fn excluded(_platform: &str, name: &str) -> bool {
    let lists = lists();
    lists.blocked_names.contains(name) || lists.legacy_non_windows_names.contains(name)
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
/// Specific store/launcher libraries take priority over generic folder names so paths like
/// `D:/Games/SteamLibrary/steamapps/common/Hades/hades.exe` resolve to `hades`, not `steamlibrary`.
fn library_folder(path: &str) -> Option<&str> {
    const SPECIFIC_LIBRARIES: [&str; 15] = [
        "steamapps/common",
        "epic games",
        "riot games",
        "ea games",
        "origin games",
        "gog games",
        "ubisoft game launcher/games",
        "rockstar games",
        "xboxgames",
        "battle.net",
        "blizzard",
        "amazon games/library",
        "itch/apps",
        "hoyoverse",
        "mihoyo",
    ];
    const GENERIC_LIBRARIES: [&str; 3] = ["games", "pc games", "oyunlar"];

    let find_in = |libraries: &[&str]| {
        path.rmatch_indices('/').find_map(|(at, _)| {
            let rest = &path[at + 1..];
            libraries.iter().find_map(|library| {
                let inside = rest.strip_prefix(library)?.strip_prefix('/')?;
                let (folder, _) = inside.split_once('/')?;
                (!folder.is_empty()).then_some(folder)
            })
        })
    };
    find_in(&SPECIFIC_LIBRARIES).or_else(|| find_in(&GENERIC_LIBRARIES))
}

fn is_non_game_path(path: &str) -> bool {
    let system = ["windows", "winnt"].iter().any(|root| {
        ["system32", "syswow64", "winsxs", "servicing"].iter().any(|folder| path.contains(&format!("/{root}/{folder}/")))
    });
    if system {
        return true;
    }
    const NON_GAME_DIRS: [&str; 22] = [
        "/program files/windows defender/",
        "/program files/common files/",
        "/program files/google/",
        "/program files (x86)/google/",
        "/program files/mozilla firefox/",
        "/program files/adobe/",
        "/program files/jetbrains/",
        "/program files/microsoft office/",
        "/program files (x86)/microsoft/edge/",
        "/program files/docker/",
        "/program files/nodejs/",
        "/program files/git/",
        "/appdata/local/programs/",
        "/appdata/local/google/",
        "/appdata/local/microsoft/",
        "/appdata/local/discord/",
        "/appdata/local/slack/",
        "/appdata/local/githubdesktop/",
        "/appdata/local/postman/",
        "/appdata/local/figma/",
        "/appdata/local/anthropicclaude/",
        "/appdata/local/openai/",
    ];
    const NON_GAME_ROAMING: [&str; 3] = [
        "/appdata/roaming/spotify/",
        "/appdata/roaming/zoom/",
        "/appdata/roaming/telegram desktop/",
    ];
    NON_GAME_DIRS.iter().chain(&NON_GAME_ROAMING).any(|dir| path.contains(dir))
}

fn is_blocked_publisher(company_norm: &str) -> bool {
    !company_norm.is_empty() && lists().blocked_publishers.iter().any(|blocked| company_norm.contains(blocked))
}

fn tokens(value: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut current = String::new();
    for ch in decompose(value).chars() {
        if ('\u{300}'..='\u{36f}').contains(&ch) {
            continue;
        }
        if ch.is_alphanumeric() {
            current.extend(ch.to_lowercase());
        } else if !current.is_empty() {
            out.push(std::mem::take(&mut current));
        }
    }
    if !current.is_empty() {
        out.push(current);
    }
    out
}

fn is_sequel_token(token: &str) -> bool {
    matches!(
        token,
        "2" | "3" | "4" | "5" | "6" | "7" | "8" | "9" | "10" | "ii" | "iii" | "iv" | "v" | "vi" | "vii" | "viii" | "ix" | "x"
    )
}

/// Matches a game title against a folder/product/description, allowing edition or subtitle suffixes
/// (e.g. `The Witcher 3` vs `The Witcher 3: Wild Hunt`) without confusing sequels (`Portal` vs `Portal 2`).
fn title_matches(candidate: &str, title: &str) -> bool {
    let cand_norm = normalize(candidate);
    let title_norm = normalize(title);
    if cand_norm.is_empty() || title_norm.is_empty() {
        return false;
    }
    if cand_norm == title_norm {
        return true;
    }
    let cand_tokens = tokens(candidate);
    let title_tokens = tokens(title);
    let (short, long) = if cand_tokens.len() <= title_tokens.len() {
        (&cand_tokens, &title_tokens)
    } else {
        (&title_tokens, &cand_tokens)
    };
    let short_chars: usize = short.iter().map(|t| t.chars().count()).sum();
    if short.len() < 2 || short_chars < 6 || long.len() == short.len() {
        return false;
    }
    long.starts_with(short) && !is_sequel_token(&long[short.len()])
}

/// Best-effort game name hint from an executable's metadata or game library folder, sent to `detect_batch`.
pub(super) fn hint_name(facts: &Facts) -> Option<String> {
    if facts.path.is_empty() {
        return None;
    }
    let path = slashed(&facts.path);
    if path.starts_with("//") || is_non_game_path(&path) {
        return None;
    }
    let company = normalize(&facts.company);
    if is_blocked_publisher(&company) {
        return None;
    }
    const GENERIC_PRODUCTS: [&str; 6] = [
        "unrealengine",
        "unityplayer",
        "godotengine",
        "microsoftwindowsoperatingsystem",
        "bootstrap",
        "launcher",
    ];
    let usable = |raw: &str| {
        let trimmed = raw.trim();
        let norm = normalize(trimmed);
        norm.chars().count() >= 3 && !GENERIC_PRODUCTS.contains(&norm.as_str())
    };
    if usable(&facts.product) {
        return Some(facts.product.trim().to_owned());
    }
    if let Some(folder) = library_folder(&path) {
        if normalize(folder).chars().count() >= 3 {
            return Some(folder.to_owned());
        }
    }
    if usable(&facts.description) {
        return Some(facts.description.trim().to_owned());
    }
    None
}

pub(super) fn approved(facts: &Facts, process_name: &str, title: &str, verification: Option<&Value>) -> bool {
    if facts.path.is_empty() {
        return false;
    }
    let path = slashed(&facts.path);
    let exe = path.rsplit('/').next().unwrap_or_default();
    let lists = lists();
    if excluded("windows", exe) || exe != process_name.to_lowercase() {
        return false;
    }
    if path.starts_with("//") || is_non_game_path(&path) {
        return false;
    }
    let (company, product, description) = (normalize(&facts.company), normalize(&facts.product), normalize(&facts.description));
    if product == "microsoftwindowsoperatingsystem" || is_blocked_publisher(&company) {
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
    let title_norm = normalize(title);
    if title_norm.chars().count() < 3 {
        return false;
    }
    library_folder(&path).is_some_and(|folder| {
        title_matches(&facts.product, title) || title_matches(&facts.description, title) || title_matches(folder, title)
    })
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

    #[test]
    fn non_game_apps_publishers_and_paths_are_rejected() {
        assert!(excluded("windows", "cursor.exe"));
        assert!(excluded("windows", "arc.exe"));
        assert!(excluded("windows", "discord.exe"));
        assert!(excluded("windows", "steam.exe"));

        let mut browser = facts(r"C:\Users\me\AppData\Local\Arc\Arc.exe");
        browser.company = "The Browser Company".into();
        browser.product = "Arc".into();
        let loose_rules = json!({"product_names": ["Arc"], "path_suffixes": ["Arc/Arc.exe"]});
        assert!(!approved(&browser, "arc.exe", "Arc", Some(&loose_rules)));

        let mut unknown_app = facts(r"C:\Users\me\AppData\Local\Programs\Nova\nova.exe");
        unknown_app.product = "Nova".into();
        let nova_rules = json!({"product_names": ["Nova"], "path_suffixes": ["Nova/nova.exe"]});
        assert!(!approved(&unknown_app, "nova.exe", "Nova", Some(&nova_rules)));

        let mut claude = facts(r"C:\Tools\Notes\notes.exe");
        claude.company = "Anthropic PBC".into();
        claude.product = "Notes".into();
        let notes_rules = json!({"product_names": ["Notes"], "path_suffixes": ["Notes/notes.exe"]});
        assert!(!approved(&claude, "notes.exe", "Notes", Some(&notes_rules)));
    }

    #[test]
    fn nested_and_additional_game_libraries_resolve_correctly() {
        let nested_steam = facts(r"D:\Games\SteamLibrary\steamapps\common\Hades\hades.exe");
        assert!(approved(&nested_steam, "hades.exe", "Hades", None));

        let xbox = facts(r"C:\XboxGames\Forza Horizon 5\Content\forzahorizon5.exe");
        assert!(approved(&xbox, "forzahorizon5.exe", "Forza Horizon 5", None));

        let turkish_dir = facts(r"D:\Oyunlar\Hades\hades.exe");
        assert!(approved(&turkish_dir, "hades.exe", "Hades", None));
    }

    #[test]
    fn subtitle_and_edition_match_without_confusing_sequels() {
        let witcher = facts(r"D:\SteamLibrary\steamapps\common\The Witcher 3\bin\x64\witcher3.exe");
        assert!(approved(&witcher, "witcher3.exe", "The Witcher 3: Wild Hunt", None));

        let gta = facts(r"D:\SteamLibrary\steamapps\common\Grand Theft Auto V Enhanced\gta5.exe");
        assert!(approved(&gta, "gta5.exe", "Grand Theft Auto V", None));

        let portal2 = facts(r"D:\SteamLibrary\steamapps\common\Portal 2\portal2.exe");
        assert!(!approved(&portal2, "portal2.exe", "Portal", None));

        let hades2 = facts(r"D:\SteamLibrary\steamapps\common\Hades II\hades2.exe");
        assert!(!approved(&hades2, "hades2.exe", "Hades", None));
    }

    #[test]
    fn hint_name_uses_folder_when_product_is_generic_and_skips_non_games() {
        let mut unreal_game = facts(r"D:\SteamLibrary\steamapps\common\Palworld\Pal\Binaries\Win64\Palworld.exe");
        unreal_game.product = "UnrealEngine".into();
        assert_eq!(hint_name(&unreal_game).as_deref(), Some("palworld"));

        let mut app = facts(r"C:\Users\me\AppData\Local\Programs\Cursor\Cursor.exe");
        app.company = "Anysphere".into();
        app.product = "Cursor".into();
        assert_eq!(hint_name(&app), None);
    }
}
