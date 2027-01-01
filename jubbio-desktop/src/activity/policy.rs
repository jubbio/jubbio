//! Local evidence for a catalog candidate. Neither paths nor file metadata leave the scanner.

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

/// Only the category is retained. A game may also have a secondary web view.
#[derive(Clone, Copy, Debug, Default, Eq, Ord, PartialEq, PartialOrd)]
pub(super) enum WindowKind {
    #[default]
    Unknown,
    Web,
    Engine,
}

#[cfg(windows)]
impl WindowKind {
    pub fn from_class(class: &str) -> Self {
        match class {
            "UnityWndClass" | "UnrealWindow" | "YYGameMakerYY" | "Valve001" | "Godot" => Self::Engine,
            s if s.starts_with("Chrome_WidgetWin_") => Self::Web,
            _ => Self::Unknown,
        }
    }
}

/// File and window evidence for one process instance.
#[derive(Clone, Debug, Default)]
pub(super) struct Facts {
    pub path: String,
    pub product: String,
    pub description: String,
    pub company: String,
    pub window: WindowKind,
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
    let room = unsafe {
        NormalizeString(
            NormalizationKD,
            input.as_ptr(),
            input.len() as i32,
            std::ptr::null_mut(),
            0,
        )
    };
    let mut out = vec![0u16; room.max(0) as usize];
    let length = unsafe {
        NormalizeString(
            NormalizationKD,
            input.as_ptr(),
            input.len() as i32,
            out.as_mut_ptr(),
            room,
        )
    };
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

// Keep catalog rules exact. Only the fallback title comparison ignores trademark marks
// before Windows NFKD turns e.g. "™" into the two letters "TM".
pub(super) fn game_name(value: &str) -> String {
    normalize(&value.replace(['™', '®', '©'], ""))
}

/// Package locations are useful even for executables with no version resource.
/// Match directory components, never a username, a title substring or a basename alone.
fn tool_path(path: &str) -> bool {
    [
        "/openai/codex/",
        "/.codex/packages/",
        "/node_modules/@openai/codex/",
        "/.vscode/extensions/",
        "/.vscode-insiders/extensions/",
        "/.cargo/bin/",
        "/.rustup/toolchains/",
    ]
    .iter()
    .any(|dir| path.contains(dir))
        || path.contains("/windowsapps/openai.codex_")
        || path.contains("/node_modules/@openai/codex-")
}

/// Check the image name before touching the file or sending a lookup. Recheck it in
/// the policy too, so an explicit rule cannot override a system or tool exclusion.
pub(super) fn windows_candidate(path: &str, name: &str) -> bool {
    let path = slashed(path);
    let Some((_, exe)) = path.rsplit_once('/') else {
        return false;
    };
    if exe.is_empty()
        || exe != name.to_lowercase()
        || excluded("windows", exe)
        || path.starts_with("//")
        || tool_path(&path)
    {
        return false;
    }
    !["windows", "winnt"].iter().any(|root| {
        ["system32", "syswow64", "winsxs", "servicing"]
            .iter()
            .any(|folder| path.contains(&format!("/{root}/{folder}/")))
    })
}

struct Rules<'a> {
    products: Option<Vec<&'a str>>,
    publishers: Option<Vec<&'a str>>,
    suffixes: Option<Vec<&'a str>>,
}

/// The catalog's `verification_rules`; anything unexpected in them refuses the game.
fn rules(value: &Value) -> Option<Rules<'_>> {
    let object = value.as_object()?;
    if object
        .keys()
        .any(|key| !matches!(key.as_str(), "product_names" | "publishers" | "path_suffixes"))
    {
        return None;
    }
    let list = |key: &str| -> Option<Option<Vec<&str>>> {
        let Some(value) = object.get(key) else {
            return Some(None);
        };
        let items = value.as_array().filter(|items| (1..=16).contains(&items.len()))?;
        items
            .iter()
            .map(|item| {
                item.as_str()
                    .filter(|text| !text.trim().is_empty() && text.encode_utf16().count() <= 200)
            })
            .collect::<Option<Vec<_>>>()
            .map(Some)
    };
    let rules = Rules {
        products: list("product_names")?,
        publishers: list("publishers")?,
        suffixes: list("path_suffixes")?,
    };
    if rules
        .products
        .iter()
        .chain(&rules.publishers)
        .flatten()
        .any(|value| normalize(value).is_empty())
    {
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
    let present = [&rules.products, &rules.publishers, &rules.suffixes]
        .iter()
        .filter(|list| list.is_some())
        .count();
    (present >= 2).then_some(rules)
}

/// The folder a game library keeps this executable's game in.
struct Library<'a> {
    folder: &'a str,
    store: bool,
}

fn library(path: &str) -> Option<Library<'_>> {
    // Prefer the actual store root over an outer "Games" directory (or a nested
    // "Games" folder belonging to the game itself).
    const LIBRARIES: &[&str] = &[
        "/steamapps/common/",
        "/epic games/",
        "/riot games/",
        "/ea games/",
        "/gog games/",
        "/ubisoft game launcher/games/",
        "/xboxgames/",
        "/battle.net/",
        "/rockstar games/",
        "/games/",
    ];
    LIBRARIES.iter().find_map(|library| {
        let (_, inside) = path.rsplit_once(library)?;
        let (folder, _) = inside.split_once('/')?;
        (!folder.is_empty()).then_some(Library {
            folder,
            store: *library != "/games/",
        })
    })
}

fn shared_name(name: &str) -> bool {
    let stem = name
        .strip_suffix(".exe")
        .or_else(|| name.strip_suffix(".app"))
        .unwrap_or(name);
    // A standard build suffix doesn't make "Client" unique to one game.
    let project = stem
        .strip_suffix("-win64-shipping")
        .or_else(|| stem.strip_suffix("-win32-shipping"))
        .unwrap_or(stem);
    matches!(project, "codex" | "game" | "client" | "main" | "app" | "shipping")
}

#[cfg(any(not(windows), test))]
fn unix_shared(name: &str) -> bool {
    // The policy lists use Windows spelling even for cross-platform runtimes.
    let exe = format!("{}.exe", name.strip_suffix(".exe").unwrap_or(name));
    shared_name(name) || lists().runtime_names.contains(&exe) || lists().helper_names.contains(&exe)
}

#[cfg(any(not(windows), test))]
pub(super) fn unix_candidate(path: &str, name: &str) -> bool {
    let path = slashed(path);
    if path.is_empty() || tool_path(&path) || path.starts_with("/system/library/") {
        return false;
    }
    // Check the image even inside a real game library. Linux comm can differ
    // from the actual executable. A macOS bundle alias must be its main binary.
    let file = path.rsplit('/').next().unwrap_or_default();
    if let Some(stem) = name.strip_suffix(".app") {
        if !path.ends_with(&format!("/{name}/contents/macos/{file}")) || game_name(stem) != game_name(file) {
            return false;
        }
    } else if file != name {
        return false;
    }
    true
}

#[cfg(any(not(windows), test))]
pub(super) fn unix_engine_hint(path: &str, name: &str, probe: impl FnOnce() -> bool) -> Option<bool> {
    if !unix_shared(name) {
        return Some(false);
    }
    let path = slashed(path);
    let stem = name
        .strip_suffix(".app")
        .or_else(|| name.strip_suffix(".exe"))
        .unwrap_or(name);
    let independent_bundle = path
        .split_once(".app/contents/")
        .is_some_and(|(bundle, _)| bundle.rsplit('/').next() != Some(stem));
    let install = library(&path);
    if independent_bundle
        || install
            .as_ref()
            .is_some_and(|lib| game_name(lib.folder) == game_name(stem))
    {
        return Some(false);
    }
    let engine = shared_name(name) && probe();
    // An unmatched library folder may still match the full catalog title.
    (engine || install.is_some()).then_some(engine)
}

#[cfg(any(not(windows), test))]
pub(super) fn unix_matches_game(path: &str, name: &str, title: &str, engine_data: bool) -> bool {
    if !unix_candidate(path, name) {
        return false;
    }
    let path = slashed(path);
    let title = game_name(title);
    // A command inside an unrelated .app can have the game's exact name. Preserve
    // both a verified bundle alias (e.g. gw2.app) and an exact full game title.
    if let Some((bundle, _)) = path.split_once(".app/contents/") {
        let app = bundle.rsplit('/').next().unwrap_or_default();
        if app != name.strip_suffix(".app").unwrap_or(name) {
            return !title.is_empty() && game_name(app) == title;
        }
    }
    let stem = name
        .strip_suffix(".app")
        .or_else(|| name.strip_suffix(".exe"))
        .unwrap_or(name);
    !unix_shared(name)
        || (engine_data && !title.is_empty() && game_name(stem) == title)
        || (!title.is_empty() && library(&path).is_some_and(|install| game_name(install.folder) == title))
}

pub(super) fn matches_game(
    facts: &Facts,
    process_name: &str,
    title: &str,
    verification: Option<&Value>,
    selected: bool,
    engine_data: impl FnOnce() -> bool,
) -> bool {
    if !windows_candidate(&facts.path, process_name) {
        return false;
    }
    let path = slashed(&facts.path);
    let exe = path.rsplit('/').next().unwrap_or_default();
    let lists = lists();
    let (company, product, description) = (
        normalize(&facts.company),
        normalize(&facts.product),
        normalize(&facts.description),
    );
    // "Open Air Games" is not OpenAI. A missing company is common for CLI builds.
    let openai = company == "openai"
        || facts
            .company
            .split(|c: char| !c.is_alphanumeric())
            .any(|s| s.eq_ignore_ascii_case("OpenAI"));
    if (openai && (exe == "codex.exe" || product.contains("codex")))
        || [product.as_str(), description.as_str()]
            .iter()
            .any(|s| s.starts_with("openaicodex") || matches!(*s, "codexcli" | "codexbyopenai"))
        || product == "microsoftwindowsoperatingsystem"
    {
        return false;
    }
    let ambiguous = lists.runtime_names.contains(exe) || lists.helper_names.contains(exe);
    if let Some(value) = verification.filter(|value| !value.is_null()) {
        let Some(rules) = rules(value) else { return false };
        return !(ambiguous && rules.suffixes.is_none())
            && rules
                .products
                .is_none_or(|list| list.iter().any(|value| normalize(value) == product))
            && rules
                .publishers
                .is_none_or(|list| list.iter().any(|value| normalize(value) == company))
            && rules
                .suffixes
                .is_none_or(|list| list.iter().any(|value| path.ends_with(&format!("/{}", slashed(value)))));
    }
    let title = game_name(title);
    if title.is_empty() || ambiguous || is_helper(exe, &product, &description, &title) {
        return false;
    }
    let stem = exe.strip_suffix(".exe").unwrap_or(exe);
    let same_name = game_name(stem) == title;
    let file_matches = game_name(&facts.product) == title || game_name(&facts.description) == title;
    let shared = shared_name(exe);
    // RPG Maker MV/MZ games run in NW.js, which exposes a Chromium window.
    let rpg_maker = matches!(product.as_str(), "rpgmakermv" | "rpgmakermz")
        || matches!(description.as_str(), "rpgmakermv" | "rpgmakermz");
    let desktop = lists.legacy_non_windows_names.contains(exe) || (facts.window == WindowKind::Web && !rpg_maker);
    let engine = facts.window == WindowKind::Engine;
    let neutral = neutral_label(&product) && neutral_label(&description);
    let substantial_title = title.chars().count() >= 3;

    // Neither the drive, the store nor the parent folder matters for these checks.
    // A distinctive alias such as cs2.exe plus "Counter-Strike 2" is independent
    // evidence. Three copies of "Codex" (filename, product, description) are not.
    let compatible_engine = file_matches || (neutral && (!shared || same_name) && substantial_title);
    if engine && compatible_engine {
        return true;
    }
    if !desktop
        && file_matches
        && substantial_title
        && ((!same_name && !shared) || game_publisher(&facts.company, &company) || rpg_maker)
    {
        return true;
    }
    // A packaged build may have no version resource or a project codename.
    // A bare Client-Win64-Shipping.exe is not a game identity.
    if !desktop && game_build(stem, &title, file_matches, neutral) {
        return true;
    }
    // An explicit settings choice is evidence only for this particular running
    // instance. It cannot override a conflicting file, a rule or a tool identity.
    if selected && !desktop && (file_matches || neutral) {
        return true;
    }
    if desktop && (shared || lists.legacy_non_windows_names.contains(exe)) {
        return false;
    }

    // Compatibility for existing installations without reliable version fields.
    // A library is a positive hint, never a prerequisite for the checks above.
    if let Some(install) = library(&path) {
        let folder_matches = game_name(install.folder) == title;
        let supported = if !substantial_title {
            folder_matches && file_matches
        } else if shared {
            (file_matches && (folder_matches || install.store))
                || (folder_matches && product.is_empty() && description.is_empty())
                || ((install.store || rpg_maker) && folder_matches && neutral)
        } else {
            folder_matches || (file_matches && (install.store || !same_name))
        };
        if supported {
            return true;
        }
    }
    // Lazy, cached and limited to unresolved catalog hits with compatible labels.
    !desktop && compatible_engine && engine_data()
}

fn neutral_label(label: &str) -> bool {
    matches!(
        label,
        "" | "game" | "client" | "unityplayer" | "unrealengine" | "ue4game" | "ue5game" | "rpgmakermv" | "rpgmakermz"
    )
}

fn is_helper(exe: &str, product: &str, description: &str, title: &str) -> bool {
    const HELPERS: &[&str] = &[
        "easyanticheat",
        "unitycrashhandler",
        "crashreportclient",
        "crashpadhandler",
        "battleye",
        "unityeditor",
        "unrealeditor",
        "unityhub",
    ];
    HELPERS
        .iter()
        .any(|helper| product.contains(helper) || description.contains(helper))
        || ["crashhandler.exe", "crashreporter.exe"]
            .iter()
            .any(|s| exe.ends_with(s))
        || ["launcher", "updater"].iter().any(|suffix| {
            !title.ends_with(suffix)
                && [exe.trim_end_matches(".exe"), product, description]
                    .iter()
                    .any(|s| s.ends_with(suffix))
        })
}

fn game_publisher(company: &str, normalized: &str) -> bool {
    // A company name is a supporting signal only, not a verified signature.
    matches!(
        normalized,
        "electronicarts"
            | "electronicartsinc"
            | "ubisoft"
            | "ubisoftentertainment"
            | "valvecorporation"
            | "blizzardentertainment"
            | "cdprojektred"
            | "squareenix"
            | "bethesdasoftworks"
    ) || company.split(|c: char| !c.is_alphanumeric()).any(|word| {
        word.eq_ignore_ascii_case("games") || word.eq_ignore_ascii_case("game") || word.eq_ignore_ascii_case("gaming")
    })
}

fn game_build(stem: &str, title: &str, file_matches: bool, neutral: bool) -> bool {
    if let Some(project) = stem
        .strip_suffix("-win64-shipping")
        .or_else(|| stem.strip_suffix("-win32-shipping"))
    {
        let project = project.strip_suffix("client").unwrap_or(project);
        return file_matches || (neutral && title.chars().count() >= 4 && game_name(project) == title);
    }
    // Rendering backends/distribution suffixes are meaningful only after a
    // complete title match. Never strip a sequel number or accept a substring.
    (neutral || file_matches)
        && title.chars().count() >= 4
        && ["_dx11", "_dx12", "-dx11", "-dx12", "_vulkan", "_steam", "_client_game"]
            .iter()
            .filter_map(|suffix| stem.strip_suffix(suffix))
            .any(|project| game_name(project) == title)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn approved(facts: &Facts, name: &str, title: &str, rules: Option<&Value>) -> bool {
        matches_game(facts, name, title, rules, false, || false)
    }

    fn unix_approved(path: &str, name: &str, title: &str) -> bool {
        unix_matches_game(path, name, title, false)
    }

    fn facts(path: &str) -> Facts {
        Facts {
            path: path.into(),
            ..Default::default()
        }
    }

    #[test]
    fn portable_installs_use_independent_evidence_regardless_of_parent() {
        for root in [
            r"D:\Deneme\123",
            r"E:\Oyunlarım",
            r"C:\Program Files\Vendor",
            r"F:\EpicGames",
            r"D:\Games\Tools",
        ] {
            let mut hades = facts(&format!(r"{root}\Hades.exe"));
            hades.product = "Hades".into();
            hades.company = "Supergiant Games".into();
            assert!(approved(&hades, "hades.exe", "Hades", None), "{root}");
            let mut alias = facts(&format!(r"{root}\cs2.exe"));
            alias.description = "Counter-Strike 2".into();
            assert!(approved(&alias, "cs2.exe", "Counter-Strike 2", None));
            alias.description = "Counter-Strike 3".into();
            assert!(!approved(&alias, "cs2.exe", "Counter-Strike 2", None));
        }
    }

    #[test]
    fn engine_windows_distinguish_metadata_free_games_from_desktop_namesakes() {
        let mut game = facts(r"D:\123\codex.exe");
        assert!(!approved(&game, "codex.exe", "Codex", None));
        game.window = WindowKind::Engine;
        assert!(approved(&game, "codex.exe", "Codex", None));
        game.company = "OpenAI".into();
        assert!(!approved(&game, "codex.exe", "Codex", None));
        game.company = "Game Studio".into();
        game.product = "Codex".into();
        game.window = WindowKind::Web;
        assert!(!approved(&game, "codex.exe", "Codex", None));
        let mut unrelated = facts(r"D:\123\game.exe");
        unrelated.window = WindowKind::Engine;
        assert!(!approved(&unrelated, "game.exe", "Different Game", None));
        unrelated.product = "Different Game".into();
        assert!(approved(&unrelated, "game.exe", "Different Game", None));
    }

    #[test]
    fn ports_without_version_resources_need_a_precise_game_build_or_engine_evidence() {
        for (exe, title) in [
            ("VALORANT-Win64-Shipping.exe", "VALORANT"),
            ("FortniteClient-Win64-Shipping.exe", "Fortnite"),
            ("Example2_DX12.exe", "Example 2"),
        ] {
            let file = facts(&format!(r"F:\123\{exe}"));
            assert!(approved(&file, exe, title, None));
            assert!(!approved(&file, exe, &format!("{title} 3"), None));
        }
        let file = facts(r"D:\123\hades.exe");
        assert!(matches_game(&file, "hades.exe", "Hades", None, false, || true));
        assert!(matches_game(&file, "hades.exe", "Hades", None, true, || panic!(
            "already selected"
        )));
        assert!(!matches_game(
            &file,
            "hades.exe",
            "Hades",
            Some(&json!({"unknown":true})),
            true,
            || panic!("rules failed")
        ));
    }

    #[test]
    fn a_generic_shipping_client_still_needs_the_game_identity() {
        let name = "client-win64-shipping.exe";
        let mut client = facts(r"D:\123\Client-Win64-Shipping.exe");
        client.window = WindowKind::Engine;
        assert!(!approved(&client, name, "Wuthering Waves", None));
        client.product = "Wuthering Waves".into();
        assert!(approved(&client, name, "Wuthering Waves", None));
        let mut game = facts(r"D:\123\RocketLauncher.exe");
        game.window = WindowKind::Engine;
        assert!(approved(&game, "rocketlauncher.exe", "Rocket Launcher", None));
    }

    #[test]
    fn explicit_rules_or_a_tool_exclusion_cannot_be_overridden_by_a_manual_pick_or_engine() {
        let rules = json!({"product_names":["Example"],"publishers":["Required Publisher"]});
        for exe in ["example.exe", "examplelauncher.exe", "exampleupdater.exe", "javaw.exe"] {
            let mut file = facts(&format!(r"C:\Custom\{exe}"));
            file.window = WindowKind::Engine;
            file.product = "Example".into();
            let verification = (exe == "example.exe").then_some(&rules);
            assert!(!matches_game(&file, exe, "Example", verification, true, || panic!(
                "unexpected probe"
            )));
        }
    }

    #[test]
    fn unix_can_resolve_shared_names_without_a_store() {
        assert!(unix_matches_game("/opt/portable/codex", "codex", "Codex", true));
        assert!(!unix_matches_game("/opt/portable/codex", "codex", "Codex", false));
        let mac = "/Applications/Avenger Bird.app/Contents/MacOS/Game";
        assert!(unix_matches_game(mac, "game", "Avenger Bird", false));
        assert!(!unix_matches_game(mac, "game", "Other", false));
    }

    #[test]
    fn unix_engine_evidence_survives_a_move_into_an_arbitrarily_named_library_subfolder() {
        for path in ["/tmp/123/codex", "/games/123/codex", "/steamapps/common/old/codex"] {
            let hint = unix_engine_hint(path, "codex", || true).unwrap();
            assert!(unix_matches_game(path, "codex", "Codex", hint));
        }
        assert_eq!(unix_engine_hint("/usr/bin/codex", "codex", || false), None);
    }

    #[test]
    fn a_browser_window_is_not_a_game_but_rpg_maker_uses_one_too() {
        let mut game = facts(r"D:\Steam\steamapps\common\Adventure\Game.exe");
        game.window = WindowKind::Web;
        game.product = "RPG Maker MV".into();
        assert!(approved(&game, "game.exe", "Adventure", None));
        game.path = r"F:\Custom\123\Game.exe".into();
        game.description = "Adventure".into();
        assert!(approved(&game, "game.exe", "Adventure", None));
        game.product = "Web Editor".into();
        assert!(!approved(&game, "game.exe", "Adventure", None));
    }

    #[test]
    fn matching_game_publishers_support_non_store_installs_without_treating_every_company_as_a_game() {
        let mut game = facts(r"E:\123\Example.exe");
        game.product = "Example".into();
        for company in ["Ubisoft Entertainment", "Electronic Arts, Inc."] {
            game.company = company.into();
            assert!(approved(&game, "example.exe", "Example", None));
        }
        game.company = "Example Software".into();
        assert!(!approved(&game, "example.exe", "Example", None));
    }

    #[test]
    fn skip_tools_without_version_info_before_any_lookup_or_file_access() {
        for path in [
            r"C:\Program Files\WindowsApps\OpenAI.Codex_1.0_x64__abc\app\Codex.exe",
            r"C:\Games\Codex\AppData\Local\OpenAI\Codex\bin\build\codex.exe",
            r"C:\Games\Codex\.codex\packages\app-server-daemon\releases\1\bin\codex.exe",
            r"C:\Games\Codex\node_modules\@openai\codex-win32-x64\vendor\codex.exe",
            r"C:\Games\Codex\.vscode\extensions\openai.chatgpt\bin\codex.exe",
            r"\\server\games\codex\codex.exe",
            r"C:\Games\Codex\other.exe",
        ] {
            assert!(!windows_candidate(path, "codex.exe"), "{path}");
        }
    }

    #[test]
    fn same_name_different_software_including_custom_installs_and_explicit_rules() {
        let mut game = facts(r"D:\Games\Steam\steamapps\common\Codex\bin\Codex.exe");
        assert!(approved(&game, "codex.exe", "Codex", None));
        game.product = "Codex™".into();
        game.company = "Open Air Games".into();
        assert!(approved(&game, "codex.exe", "Codex", None));
        game.product = "Codex".into();
        game.company = "OpenAI OpCo, LLC".into();
        let bad_rule = json!({"product_names":["Codex"], "publishers":["OpenAI OpCo, LLC"]});
        assert!(!approved(&game, "codex.exe", "Codex", Some(&bad_rule)));
        game.company.clear();
        game.description = "OpenAI Codex".into();
        assert!(!approved(&game, "codex.exe", "Codex", None));
        game.description.clear();
        game.product = "Text editor".into();
        assert!(!approved(&game, "codex.exe", "Codex", None));
        game.path = r"D:\Custom\Codex\codex.exe".into();
        game.product = "Codex".into();
        game.company = "Game Studio".into();
        let rule = json!({"product_names":["Codex"], "publishers":["Game Studio"]});
        assert!(approved(&game, "codex.exe", "Codex", None));
        assert!(approved(&game, "codex.exe", "Codex", Some(&rule)));
    }

    #[test]
    fn library_titles_and_engine_layouts_need_independent_identity() {
        let mut game = facts(r"D:\Games\Steam\steamapps\common\Half-Life™ 2\hl2.exe");
        assert!(approved(&game, "hl2.exe", "Half-Life 2", None));
        game.path = r"C:\XboxGames\Fe\Content\Fe.exe".into();
        assert!(!approved(&game, "fe.exe", "Fe", None));
        game.product = "Fe".into();
        assert!(approved(&game, "fe.exe", "Fe", None));
        game.path = r"D:\Custom\Foo\Binaries\Win64\Foo-Win64-Shipping.exe".into();
        assert!(!approved(&game, "foo-win64-shipping.exe", "Other", None));
        game.description = "Foo".into();
        assert!(approved(&game, "foo-win64-shipping.exe", "Foo", None));
        assert!(!approved(
            &game,
            "foo-win64-shipping.exe",
            "Foo",
            Some(&json!({"invalid":true}))
        ));
    }

    #[test]
    fn common_names_do_not_override_helper_or_location_checks() {
        let mut game = facts(r"D:\Games\Utilities\game.exe");
        game.product = "Example".into();
        assert!(!approved(&game, "game.exe", "Example", None));
        game.path = r"D:\Games\Example\game.exe".into();
        assert!(approved(&game, "game.exe", "Example", None));
        for name in ["javaw.exe", "launcher.exe", "updater.exe"] {
            game.path = format!("D:/Games/Example/{name}");
            assert!(!approved(&game, name, "Example", None));
        }
    }

    #[test]
    fn identical_labels_are_not_independent_evidence_for_an_unknown_name_collision() {
        let mut game = facts(r"C:\Games\Utilities\Nova.exe");
        game.product = "Nova".into();
        game.description = "NOVA".into();
        assert!(!approved(&game, "nova.exe", "Nova", None));
        game.path = r"C:\Games\Nova\Nova.exe".into();
        assert!(approved(&game, "nova.exe", "Nova", None));
        game.path = r"C:\Steam\steamapps\common\Old Nova Folder\Nova.exe".into();
        assert!(approved(&game, "nova.exe", "Nova", None));
        game.path = r"C:\Games\NVA\Nova.exe".into();
        let rule = json!({"product_names":["Nova"], "path_suffixes":["NVA/Nova.exe"]});
        assert!(approved(&game, "nova.exe", "Nova", Some(&rule)));
    }

    #[test]
    fn store_rename_can_keep_matching_product_but_an_unrelated_tool_cannot() {
        let mut game = facts(r"C:\Games\Steam\steamapps\common\Old Project\game.exe");
        game.product = "New Title".into();
        assert!(approved(&game, "game.exe", "New Title", None));
        game.path = r"C:\Games\Utilities\game.exe".into();
        assert!(!approved(&game, "game.exe", "New Title", None));
        game.path = r"C:\Steam\steamapps\common\New Title\Game.exe".into();
        game.product = "RPG Maker MV".into();
        game.description = "Game".into();
        assert!(approved(&game, "game.exe", "New Title", None));
    }

    #[test]
    fn unix_rejects_a_different_bundle_or_a_renamed_runtime() {
        assert!(unix_approved(
            "/Applications/Avenger Bird.app/Contents/MacOS/Bird",
            "bird",
            "Avenger Bird"
        ));
        assert!(!unix_approved(
            "/Applications/Tools.app/Contents/MacOS/Bird",
            "bird",
            "Avenger Bird"
        ));
        assert!(!unix_approved("/usr/bin/python3", "bird", "Avenger Bird"));
        assert!(!unix_approved("/games/Other/python3", "bird", "Avenger Bird"));
        assert!(!unix_approved(
            "/games/Other/Tools.app/Contents/MacOS/Bird",
            "bird",
            "Avenger Bird"
        ));
        assert!(!unix_approved("/usr/bin/python3", "python3", "Python"));
        assert!(unix_approved("/usr/games/bird", "bird", "Avenger Bird"));
    }

    #[test]
    fn unix_codex_needs_game_evidence_even_when_the_name_matches() {
        for path in [
            "",
            "/usr/bin/codex",
            "/Applications/Codex.app/Contents/MacOS/Codex",
            "/games/Other/codex",
        ] {
            assert!(!unix_approved(path, "codex", "Codex"), "{path}");
        }
        assert!(unix_approved(
            "/steamapps/common/Codex/Codex.app/Contents/MacOS/Codex",
            "codex.app",
            "Codex"
        ));
        assert!(unix_approved("/home/player/Games/Codex/bin/codex", "codex", "Codex"));
    }

    #[test]
    fn without_rules_a_name_alone_is_not_enough() {
        let steam = facts(r"D:\SteamLibrary\steamapps\common\Hades\hades.exe");
        assert!(approved(&steam, "hades.exe", "Hades", None));
        assert!(!approved(&steam, "hades.exe", "Other Game", None));
        assert!(!approved(&facts(r"C:\Tools\hades.exe"), "hades.exe", "Hades", None));
        assert!(!approved(
            &facts(r"C:\Windows\System32\hades.exe"),
            "hades.exe",
            "Hades",
            None
        ));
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
}
