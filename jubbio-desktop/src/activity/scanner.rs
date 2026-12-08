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
        #[cfg(all(unix, not(target_os = "macos")))]
        let processes = super::processes::snapshot()?;
        #[cfg(all(unix, not(target_os = "macos")))]
        let raw: Vec<&str> = processes.iter().map(|process| process.name.as_str()).collect();
        #[cfg(target_os = "macos")]
        let processes = super::processes::names()?;
        #[cfg(target_os = "macos")]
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
            let mut result =
                crate::rest::game_activity::detect_batch(api, batch, Some(PLATFORM), None).map_err(|_| ())?;
            for name in batch {
                self.lookups.insert(name.clone(), (result.detected.remove(name), now + LOOKUP_TTL));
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
            let instance = {
                let running: Vec<_> = processes.iter().filter(|process| &process.name == name).collect();
                let rules = game.verification_rules.as_ref();
                match self.inspector.verify(&running, |facts| policy::approved(facts, name, &game.name, rules)) {
                    Some(verified) => verified.instance_key,
                    None => continue,
                }
            };
            // Linux checks the program's path and name (`policy::approved_on_linux`) and keeps the game to one run of it
            #[cfg(all(unix, not(target_os = "macos")))]
            let instance = {
                let rules = game.verification_rules.as_ref();
                let running = processes.iter().filter(|process| &process.name == name).find(|process| {
                    policy::approved_on_linux(&process.name, process.path.as_deref(), process.windows, rules)
                });
                match running {
                    Some(process) => format!("{PLATFORM}:{}", process.pid),
                    None => continue,
                }
            };
            #[cfg(target_os = "macos")]
            let instance = format!("{PLATFORM}:{name}");
            approved.push(Approved {
                key: format!("{name}:{}:{instance}", game.id),
                game_id: game.id,
                name: game.name.clone(),
                process: name.clone(),
                cover_url: game.cover_url.clone(),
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
        let current = eligible.iter().position(|(_, item)| Some(&item.key) == self.active.as_ref());
        if let Some(at) = current {
            let item = &eligible[at].1;
            if playing.is_some_and(|playing| playing.game_id == item.game_id && playing.process == item.process) {
                return Change::Keep;
            }
        }
        if eligible.is_empty() {
            self.active = None;
            return if first_pass || playing.is_some() { Change::Clear } else { Change::Keep };
        }
        let (since, next) = eligible.swap_remove(current.unwrap_or(0));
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
        let key = format!("{process}:{id}:1");
        Approved { key, game_id: id, name: process.into(), process: process.into(), cover_url: None }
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
}
