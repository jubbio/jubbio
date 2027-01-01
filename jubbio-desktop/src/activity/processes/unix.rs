use super::super::policy;
use super::Process;
use std::collections::HashSet;

#[cfg(not(windows))]
pub(in super::super) fn snapshot(catalog: &HashSet<String>) -> Result<Vec<Process>, ()> {
    let output = std::process::Command::new("ps")
        .args(["-ww", "-eo", "pid=,comm="])
        .output()
        .map_err(|_| ())?;
    if !output.status.success() {
        return Err(());
    }
    let lines = String::from_utf8_lossy(&output.stdout);
    let linux_path = |pid: u32| {
        std::fs::read_link(format!("/proc/{pid}/exe"))
            .map(|path| path.to_string_lossy().into_owned())
            .unwrap_or_default()
    };
    Ok(candidates(
        &lines,
        cfg!(target_os = "macos"),
        catalog,
        linux_path,
        super::engine_data,
    ))
}

// macOS comm already includes the path. Some catalog entries name the main .app bundle.
fn bundle_name(directory: &str) -> Option<String> {
    let bundle = directory.strip_suffix("/Contents/MacOS")?;
    let name = bundle.rsplit('/').next()?.to_lowercase();
    (name.ends_with(".app") && !bundle.contains(".app/Contents/")).then_some(name)
}

fn candidates(
    lines: &str,
    macos: bool,
    catalog: &HashSet<String>,
    mut linux_path: impl FnMut(u32) -> String,
    engine_data: impl Fn(&str) -> bool,
) -> Vec<Process> {
    let platform = if macos { "mac" } else { "linux" };
    lines
        .lines()
        .filter_map(|line| {
            let (pid, command) = line.trim().split_once(char::is_whitespace)?;
            let pid = pid.parse::<u32>().ok().filter(|pid| *pid != 0)?;
            let command = command.trim_start();
            let (directory, file) = command.rsplit_once('/').unwrap_or(("", command));
            let bundle = if macos { bundle_name(directory) } else { None };
            let name = bundle
                .filter(|name| {
                    catalog.contains(name)
                        && policy::game_name(name.trim_end_matches(".app")) == policy::game_name(file)
                })
                .unwrap_or_else(|| file.to_lowercase());
            if name.is_empty() || !catalog.contains(&name) || policy::excluded(platform, &name) {
                return None;
            }
            let path = if macos { command.to_owned() } else { linux_path(pid) };
            if !policy::unix_candidate(&path, &name) {
                return None;
            }
            let _has_engine_data = policy::unix_engine_hint(&path, &name, || engine_data(&path))?;
            Some(Process {
                name,
                pid,
                path,
                #[cfg(windows)]
                started: 0,
                #[cfg(not(windows))]
                engine_data: _has_engine_data,
                #[cfg(windows)]
                window: Default::default(),
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn macos_distinguishes_icloud_bird_from_the_game_bundle() {
        let lines = "10 /System/Library/PrivateFrameworks/iCloudDriveCore.framework/Versions/A/Support/bird\n\
                     11 /Applications/Avenger Bird.app/Contents/MacOS/Bird\n";
        let catalog = HashSet::from(["bird".into()]);
        let games = candidates(lines, true, &catalog, |_| unreachable!(), |_| unreachable!());
        assert_eq!(games.len(), 1);
        assert_eq!((games[0].pid, games[0].name.as_str()), (11, "bird"));
    }

    #[test]
    fn macos_distinct_bundle_identifies_a_generic_executable_in_a_custom_folder() {
        let lines = "17 /Users/Test/Custom/Avenger Bird.app/Contents/MacOS/Game\n";
        let catalog = HashSet::from(["game".into()]);
        let games = candidates(lines, true, &catalog, |_| unreachable!(), |_| unreachable!());
        assert_eq!(games.len(), 1);
        assert_eq!(games[0].name, "game");
    }

    #[test]
    fn macos_matches_the_main_bundle_without_its_helpers() {
        let lines = "12 /Applications/Diablo III.app/Contents/MacOS/Diablo III\n\
                     13 /Applications/Diablo III.app/Contents/Frameworks/Helper.app/Contents/MacOS/Helper\n\
                     14 /Applications/Diablo III.app/Contents/MacOS/Updater\n";
        let catalog = HashSet::from(["diablo iii.app".into(), "helper.app".into()]);
        let games = candidates(lines, true, &catalog, |_| unreachable!(), |_| unreachable!());
        assert_eq!(games.len(), 1);
        assert_eq!(games[0].name, "diablo iii.app");
    }

    #[test]
    fn linux_only_resolves_catalog_hits_and_keeps_each_instance() {
        let catalog = HashSet::from(["bird.x86_64".into()]);
        let lines = "  14 Other\n  15 Bird.x86_64\n16 Bird.x86_64\n";
        let linux_path = |pid| {
            assert_ne!(pid, 14);
            "/home/Test/Custom/Avenger Bird/Bird.x86_64".into()
        };
        let games = candidates(lines, false, &catalog, linux_path, |_| unreachable!());
        assert_eq!(games.len(), 2);
        assert_eq!((games[0].pid, games[1].pid), (15, 16));
        assert_eq!(games[0].name, "bird.x86_64");
    }

    #[test]
    fn linux_generic_name_needs_engine_data_from_its_own_install() {
        let catalog = HashSet::from(["game".into()]);
        let lines = "18 game\n19 game\n";
        let linux_path = |pid| format!("/home/Test/Custom/{pid}/game");
        let games = candidates(lines, false, &catalog, linux_path, |path| path.ends_with("/19/game"));
        assert_eq!(games.len(), 1);
        assert_eq!(games[0].pid, 19);
    }
}
