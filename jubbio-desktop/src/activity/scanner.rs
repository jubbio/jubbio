//! React `ProcessScanner`: which catalogued game is being played. A scan blocks and runs off the UI thread.
//! Only process names that are in the server's catalog ever leave the machine.

use super::policy;
use crate::app_api::AppApi;
use crate::rest::game_activity::DetectedGame;
use std::collections::{BTreeSet, HashMap, HashSet};

const LOOKUP_TTL: i64 = 5 * 60 * 1000;
const MAX_NAMES: usize = 512;
const CATALOG_TTL: i64 = 60 * 60 * 1000;
const CATALOG_RETRY: i64 = 5 * 60 * 1000;

const PLATFORM: &str = if cfg!(windows) {
    "windows"
} else if cfg!(target_os = "macos") {
    "mac"
} else {
    "linux"
};

/// The game that is shown as being played.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Playing {
    pub game_id: i64,
    pub name: String,
    pub process: String,
    /// Only the settings page shows it.
    pub cover_url: Option<String>,
    /// Unix milliseconds.
    pub since: i64,
}

#[derive(Debug, PartialEq)]
pub(super) enum Change {
    Keep,
    Clear,
    Set(Playing),
}

/// A verified running game of this pass.
struct Approved {
    key: String,
    game_id: i64,
    name: String,
    process: String,
    cover_url: Option<String>,
    foreground: bool,
}

#[derive(Default)]
pub(super) struct Scanner {
    lookups: HashMap<String, (Option<DetectedGame>, i64)>,
    /// key → (passes in a row, first seen)
    confirmations: HashMap<String, (u32, i64)>,
    active: Option<String>,
    initialized: bool,
    failures: u32,
    catalog: Option<(HashSet<String>, i64)>,
    catalog_retry_at: i64,
    #[cfg(windows)]
    inspector: super::processes::Inspector,
}

impl Scanner {
    pub fn scan(&mut self, api: Option<&AppApi>, hidden: &HashSet<i64>, playing: Option<&Playing>, now: i64) -> Change {
        match api.ok_or(()).and_then(|api| self.detect(api, hidden, playing, now)) {
            Ok(approved) => self.confirm(approved, playing, now),
            Err(()) => self.failed(playing),
        }
    }

    fn refresh_catalog(&mut self, api: &AppApi, now: i64) {
        if self.catalog.as_ref().is_some_and(|(_, expires)| *expires > now) || now < self.catalog_retry_at {
            return;
        }
        match crate::rest::game_activity::get_process_catalog(api, Some(PLATFORM)) {
            Ok(result) => {
                let names = result.names.iter().map(|name| name.trim().to_lowercase()).collect();
                self.catalog = Some((names, now + CATALOG_TTL));
            }
            // the previous list stays; without any list nothing is sent
            Err(_) => self.catalog_retry_at = now + CATALOG_RETRY,
        }
    }

    fn detect(
        &mut self,
        api: &AppApi,
        hidden: &HashSet<i64>,
        playing: Option<&Playing>,
        now: i64,
    ) -> Result<Vec<Approved>, ()> {
        #[cfg(windows)]
        let processes = self.inspector.snapshot()?;
        #[cfg(windows)]
        let raw: Vec<&str> = processes.iter().map(|process| process.name.as_str()).collect();
        #[cfg(not(windows))]
        let processes = super::processes::names()?;
        #[cfg(not(windows))]
        let raw: Vec<&str> = processes.iter().map(String::as_str).collect();

        let names: BTreeSet<String> = raw
            .iter()
            .map(|name| name.trim().to_lowercase())
            .filter(|name| !name.is_empty() && !policy::excluded(PLATFORM, name))
            .collect();
        let names: Vec<String> = names.into_iter().take(MAX_NAMES).collect();
        self.lookups.retain(|name, _| names.binary_search(name).is_ok());
        self.refresh_catalog(api, now);
        let Some((catalog, _)) = self.catalog.as_ref() else { return Err(()) };
        let missing: Vec<String> = names
            .iter()
            .filter(|name| catalog.contains(*name) && self.lookups.get(*name).is_none_or(|(_, expires)| *expires <= now))
            .take(200)
            .cloned()
            .collect();
        for batch in missing.chunks(100) {
            #[cfg(windows)]
            let hints: HashMap<String, String> = batch
                .iter()
                .filter_map(|name| {
                    let running: Vec<_> = processes.iter().filter(|process| &process.name == name).collect();
                    self.inspector.hint_for(&running).map(|hint| (name.clone(), hint))
                })
                .collect();
            #[cfg(not(windows))]
            let hints: HashMap<String, String> = HashMap::new();
            let game_names = (!hints.is_empty()).then_some(&hints);
            let result =
                crate::rest::game_activity::detect_batch(api, batch, Some(PLATFORM), game_names).map_err(|_| ())?;
            let mut detected: HashMap<String, DetectedGame> = result
                .detected
                .into_iter()
                .map(|(key, game)| (key.trim().to_lowercase(), game))
                .collect();
            for name in batch {
                self.lookups.insert(name.clone(), (detected.remove(name), now + LOOKUP_TTL));
            }
        }
        let mut candidates: Vec<(&String, &DetectedGame)> = names
            .iter()
            .filter_map(|name| match self.lookups.get(name) {
                Some((Some(game), expires)) if *expires > now && !hidden.contains(&game.id) => Some((name, game)),
                _ => None,
            })
            .collect();
        let current = playing.map(|playing| playing.process.as_str());
        // the game already shown first, the rest by name
        candidates.sort_by_key(|(name, _)| (Some(name.as_str()) != current, name.as_str()));
        candidates.truncate(100);

        let mut approved = Vec::new();
        for (name, game) in candidates {
            #[cfg(windows)]
            let (instance, foreground) = {
                let running: Vec<_> = processes.iter().filter(|process| &process.name == name).collect();
                let rules = game.verification_rules.as_ref();
                match self.inspector.verify(&running, |facts| policy::approved(facts, name, &game.name, rules)) {
                    Some(verified) => (verified.instance_key, verified.foreground),
                    None => continue,
                }
            };
            // executable verification is Windows only
            #[cfg(not(windows))]
            let (instance, foreground) = (format!("{PLATFORM}:{name}"), false);
            approved.push(Approved {
                key: format!("{name}:{}:{instance}", game.id),
                game_id: game.id,
                name: game.name.clone(),
                process: name.clone(),
                cover_url: game.cover_url.clone(),
                foreground,
            });
        }
        Ok(approved)
    }

    /// A game counts once two passes in a row saw it.
    fn confirm(&mut self, approved: Vec<Approved>, playing: Option<&Playing>, now: i64) -> Change {
        let mut seen = HashMap::new();
        let mut eligible = Vec::new();
        for item in approved {
            let (count, first) = self.confirmations.get(&item.key).map_or((1, now), |(count, first)| (count + 1, *first));
            seen.insert(item.key.clone(), (count, first));
            if count >= 2 {
                eligible.push((first, item));
            }
        }
        self.confirmations = seen;
        self.failures = 0;
        let first_pass = !std::mem::replace(&mut self.initialized, true);
        // whatever was shown before this scanner started is stale
        let playing = if first_pass { None } else { playing };
        eligible.sort_by(|a, b| (a.0, &a.1.process).cmp(&(b.0, &b.1.process)));
        let foreground = eligible.iter().position(|(_, item)| item.foreground);
        let current = eligible.iter().position(|(_, item)| Some(&item.key) == self.active.as_ref());
        let chosen = foreground.or(current);
        if let Some(at) = chosen {
            let item = &eligible[at].1;
            if Some(&item.key) == self.active.as_ref()
                && playing.is_some_and(|playing| playing.game_id == item.game_id && playing.process == item.process)
            {
                return Change::Keep;
            }
        }
        if eligible.is_empty() {
            self.active = None;
            return if first_pass || playing.is_some() { Change::Clear } else { Change::Keep };
        }
        let (since, next) = eligible.swap_remove(chosen.unwrap_or(0));
        self.active = Some(next.key);
        let Approved { game_id, name, process, cover_url, .. } = next;
        Change::Set(Playing { game_id, name, process, cover_url, since })
    }

    fn failed(&mut self, playing: Option<&Playing>) -> Change {
        self.failures += 1;
        if self.failures < 2 {
            return Change::Keep;
        }
        self.confirmations.clear();
        self.active = None;
        if playing.is_some() {
            Change::Clear
        } else {
            Change::Keep
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn seen(process: &str, id: i64) -> Approved {
        seen_with_focus(process, id, false)
    }

    fn seen_with_focus(process: &str, id: i64, foreground: bool) -> Approved {
        let key = format!("{process}:{id}:1");
        Approved { key, game_id: id, name: process.into(), process: process.into(), cover_url: None, foreground }
    }

    #[test]
    fn a_game_needs_two_passes_stays_while_it_runs_and_survives_one_failure() {
        let mut scanner = Scanner::default();
        assert_eq!(scanner.confirm(vec![seen("b", 2)], None, 10), Change::Clear);
        let Change::Set(playing) = scanner.confirm(vec![seen("b", 2)], None, 20) else { panic!("not shown") };
        assert_eq!((playing.game_id, playing.since), (2, 10));
        // an earlier name that starts later does not take over
        scanner.confirm(vec![seen("a", 1), seen("b", 2)], Some(&playing), 30);
        assert_eq!(scanner.confirm(vec![seen("a", 1), seen("b", 2)], Some(&playing), 40), Change::Keep);
        assert_eq!(scanner.failed(Some(&playing)), Change::Keep);
        assert_eq!(scanner.failed(Some(&playing)), Change::Clear);
        assert_eq!(scanner.confirm(vec![], Some(&playing), 50), Change::Clear);
    }

    #[test]
    fn foreground_game_takes_over_from_background_game() {
        let mut scanner = Scanner::default();
        scanner.confirm(vec![seen("bg.exe", 1)], None, 10);
        let Change::Set(bg) = scanner.confirm(vec![seen("bg.exe", 1)], None, 20) else { panic!("bg not shown") };
        assert_eq!(bg.game_id, 1);

        // fg.exe needs two passes to be confirmed
        assert_eq!(
            scanner.confirm(vec![seen("bg.exe", 1), seen_with_focus("fg.exe", 2, true)], Some(&bg), 30),
            Change::Keep
        );
        let Change::Set(fg) =
            scanner.confirm(vec![seen("bg.exe", 1), seen_with_focus("fg.exe", 2, true)], Some(&bg), 40)
        else {
            panic!("fg did not take over")
        };
        assert_eq!((fg.game_id, fg.since), (2, 30));
    }
}
