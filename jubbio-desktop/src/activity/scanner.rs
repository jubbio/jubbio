//! React `ProcessScanner`: which catalogued game is being played. A scan blocks and runs off the UI thread.
//! Only process names that are in the server's catalog ever leave the machine.

use super::policy;
use super::processes::Process;
use crate::app_api::AppApi;
use crate::rest::game_activity::DetectedGame;
use std::collections::{BTreeMap, HashMap, HashSet};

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

impl Approved {
    fn instance(process: &Process, game_id: i64) -> String {
        #[cfg(windows)]
        let instance = format!("{}:{}", process.pid, process.started);
        #[cfg(not(windows))]
        let instance = process.pid.to_string();
        format!("{}:{game_id}:{instance}", process.name)
    }

    fn new(process: &Process, game: &DetectedGame) -> Self {
        Self {
            key: Self::instance(process, game.id),
            game_id: game.id,
            name: game.name.clone(),
            process: process.name.clone(),
            cover_url: game.cover_url.clone(),
        }
    }
}

#[derive(Default)]
pub(super) struct Scanner {
    lookups: HashMap<String, (Option<DetectedGame>, i64)>,
    /// key → (passes in a row, first seen)
    confirmations: HashMap<String, (u32, i64)>,
    active: Option<String>,
    /// A settings selection only applies to a single live instance. Never persisted.
    #[cfg(windows)]
    selection: Option<(i64, String)>,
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
        // A Flatpak sandbox can only see itself. Don't download a catalog or
        // interpret the partial process list as evidence that the game exited.
        #[cfg(not(windows))]
        if crate::platform::flatpak() {
            return Err(());
        }
        self.refresh_catalog(api, now);
        let Some((catalog, _)) = self.catalog.as_ref() else {
            return Err(());
        };
        #[cfg(windows)]
        let processes = self.inspector.snapshot(catalog)?;
        #[cfg(not(windows))]
        let processes = super::processes::snapshot(catalog)?;

        // Apply all limits *after* catalog and local exclusions. Only deduplicate
        // the lookup, never the individual instances that need verification.
        let current = playing.map(|playing| playing.process.as_str());
        let mut running = BTreeMap::new();
        for process in &processes {
            let name = process.name.as_str();
            running
                .entry((Some(name) != current, name))
                .or_insert_with(Vec::new)
                .push(process);
        }
        while running.len() > MAX_NAMES {
            running.pop_last();
        }
        self.lookups
            .retain(|name, _| running.contains_key(&(Some(name.as_str()) != current, name.as_str())));
        let missing: Vec<String> = running
            .keys()
            .filter(|(_, name)| self.lookups.get(*name).is_none_or(|(_, expires)| *expires <= now))
            .take(200)
            .map(|(_, name)| (*name).to_owned())
            .collect();
        for batch in missing.chunks(100) {
            let mut result =
                crate::rest::game_activity::detect_batch(api, batch, Some(PLATFORM), None).map_err(|_| ())?;
            for name in batch {
                self.lookups
                    .insert(name.clone(), (result.detected.remove(name), now + LOOKUP_TTL));
            }
        }

        #[cfg(windows)]
        self.bind_selection(playing, &processes, now);
        let mut approved = Vec::new();
        for ((_, name), instances) in running {
            let Some((Some(game), expires)) = self.lookups.get(name) else {
                continue;
            };
            if *expires <= now || hidden.contains(&game.id) || game.id <= 0 || game.name.trim().is_empty() {
                continue;
            }
            for process in instances {
                #[cfg(windows)]
                let selected = self
                    .selection
                    .as_ref()
                    .is_some_and(|(id, key)| *id == game.id && *key == Approved::instance(process, game.id));
                #[cfg(windows)]
                let verified = self.inspector.verify(process, |facts, engine_data| {
                    policy::matches_game(
                        facts,
                        name,
                        &game.name,
                        game.verification_rules.as_ref(),
                        selected,
                        engine_data,
                    )
                });
                #[cfg(not(windows))]
                let verified = policy::unix_matches_game(&process.path, name, &game.name, process.engine_data);
                if verified {
                    approved.push(Approved::new(process, game));
                }
            }
        }
        Ok(approved)
    }

    #[cfg(windows)]
    fn bind_selection(&mut self, playing: Option<&Playing>, processes: &[Process], now: i64) {
        let Some(picked) = playing.filter(|playing| playing.process.is_empty()) else {
            self.selection = None;
            return;
        };
        if self.selection.as_ref().is_some_and(|(id, _)| *id == picked.game_id) {
            return; // Do not transfer the choice on PID reuse or a process restart.
        }
        self.selection = None;
        let mut matches = processes.iter().filter(|process| {
            matches!(self.lookups.get(&process.name), Some((Some(game), expires))
                if *expires > now && game.id == picked.game_id)
        });
        if let (Some(process), None) = (matches.next(), matches.next()) {
            self.selection = Some((picked.game_id, Approved::instance(process, picked.game_id)));
        }
    }

    /// Automatic detection requires two passes. A manual status is already visible.
    fn confirm(&mut self, approved: Vec<Approved>, playing: Option<&Playing>, now: i64) -> Change {
        let mut seen = HashMap::new();
        let mut eligible = Vec::new();
        for item in approved {
            let (count, first) = self
                .confirmations
                .get(&item.key)
                .map_or((1, now), |(count, first)| (count + 1, *first));
            seen.insert(item.key.clone(), (count, first));
            if count >= 2 {
                eligible.push((first, item));
            }
        }
        self.confirmations = seen;
        self.failures = 0;
        let first_pass = !std::mem::replace(&mut self.initialized, true);
        #[cfg(windows)]
        if let Some((_, key)) = &self.selection {
            if self.confirmations.contains_key(key) {
                return Change::Keep;
            }
            self.selection = None;
        }
        // whatever was shown before this scanner started is stale
        let playing = if first_pass { None } else { playing };
        eligible.sort_by(|a, b| (a.0, &a.1.process, &a.1.key).cmp(&(b.0, &b.1.process, &b.1.key)));
        let current = eligible
            .iter()
            .position(|(_, item)| Some(&item.key) == self.active.as_ref());
        if let Some(at) = current {
            let item = &eligible[at].1;
            if playing.is_some_and(|playing| playing.game_id == item.game_id && playing.process == item.process) {
                return Change::Keep;
            }
        }
        if eligible.is_empty() {
            self.active = None;
            return if first_pass || playing.is_some() {
                Change::Clear
            } else {
                Change::Keep
            };
        }
        let (since, next) = eligible.swap_remove(current.unwrap_or(0));
        self.active = Some(next.key);
        let Approved {
            game_id,
            name,
            process,
            cover_url,
            ..
        } = next;
        Change::Set(Playing {
            game_id,
            name,
            process,
            cover_url,
            since,
        })
    }

    fn failed(&mut self, playing: Option<&Playing>) -> Change {
        self.failures += 1;
        if self.failures < 2 {
            return Change::Keep;
        }
        self.confirmations.clear();
        self.active = None;
        #[cfg(windows)]
        {
            self.selection = None;
        }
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
        Approved {
            key,
            game_id: id,
            name: process.into(),
            process: process.into(),
            cover_url: None,
        }
    }

    #[cfg(windows)]
    #[test]
    fn manual_choice_only_binds_one_catalogued_instance_until_it_exits() {
        let mut scanner = Scanner::default();
        let game = DetectedGame {
            id: 7,
            name: "Example".into(),
            ..Default::default()
        };
        scanner.lookups.insert("example.exe".into(), (Some(game.clone()), 500));
        let picked = Playing {
            game_id: 7,
            name: game.name.clone(),
            process: String::new(),
            since: 10,
            cover_url: None,
        };
        let process = |pid, started| Process {
            name: "example.exe".into(),
            path: r"D:\Example.exe".into(),
            pid,
            started,
            window: Default::default(),
        };
        scanner.bind_selection(Some(&picked), &[process(4, 1), process(5, 1)], 20);
        assert!(scanner.selection.is_none());
        scanner.bind_selection(Some(&picked), &[process(4, 1)], 30);
        let selected = Approved::new(&process(4, 1), &game);
        assert_eq!(scanner.selection.as_ref().unwrap().1, selected.key);
        assert_eq!(scanner.confirm(vec![selected], Some(&picked), 30), Change::Keep);
        scanner.bind_selection(Some(&picked), &[process(4, 2)], 40);
        assert_ne!(
            scanner.selection.as_ref().unwrap().1,
            Approved::instance(&process(4, 2), 7)
        );
        assert_eq!(scanner.confirm(vec![], Some(&picked), 40), Change::Clear);
        assert!(scanner.selection.is_none());
    }

    #[test]
    fn same_name_instances_cannot_share_confirmations_or_steal_the_active_game() {
        let mut scanner = Scanner::default();
        let game = DetectedGame {
            id: 1,
            name: "Codex".into(),
            ..Default::default()
        };
        let instance = |pid| {
            Approved::new(
                &Process {
                    name: "codex.exe".into(),
                    pid,
                    path: String::new(),
                    #[cfg(not(windows))]
                    engine_data: false,
                    #[cfg(windows)]
                    started: 10,
                    #[cfg(windows)]
                    window: Default::default(),
                },
                &game,
            )
        };
        assert_eq!(scanner.confirm(vec![instance(1)], None, 10), Change::Clear);
        assert_eq!(scanner.confirm(vec![instance(2)], None, 20), Change::Keep);
        let Change::Set(playing) = scanner.confirm(vec![instance(2), instance(1)], None, 30) else {
            panic!("not shown")
        };
        assert_eq!(playing.since, 20);
        assert_eq!(
            scanner.confirm(vec![instance(1), instance(2)], Some(&playing), 40),
            Change::Keep
        );
        assert_eq!(scanner.confirm(vec![], Some(&playing), 50), Change::Clear);
    }

    #[test]
    fn a_game_needs_two_passes_stays_while_it_runs_and_survives_one_failure() {
        let mut scanner = Scanner::default();
        assert_eq!(scanner.confirm(vec![seen("b", 2)], None, 10), Change::Clear);
        let Change::Set(playing) = scanner.confirm(vec![seen("b", 2)], None, 20) else {
            panic!("not shown")
        };
        assert_eq!((playing.game_id, playing.since), (2, 10));
        // an earlier name that starts later does not take over
        scanner.confirm(vec![seen("a", 1), seen("b", 2)], Some(&playing), 30);
        assert_eq!(
            scanner.confirm(vec![seen("a", 1), seen("b", 2)], Some(&playing), 40),
            Change::Keep
        );
        assert_eq!(scanner.failed(Some(&playing)), Change::Keep);
        assert_eq!(scanner.failed(Some(&playing)), Change::Clear);
        assert_eq!(scanner.confirm(vec![], Some(&playing), 50), Change::Clear);
    }
}
