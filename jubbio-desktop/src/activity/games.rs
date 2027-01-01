//! React `gameActivityStore`: the switch, the hidden games, the game being played and the presence that says so.

use super::scanner::{Change, Playing, Scanner};
use crate::home::HomeView;
use crate::rest::game_activity::GameSetting;
use gpui::{AppContext as _, Context};
use serde_json::{json, Value};
use std::collections::HashSet;
use std::path::PathBuf;
use std::time::Duration;

#[derive(Default)]
pub(crate) struct GameActivityState {
    user: i64,
    pub show: bool,
    /// Known once the settings page has loaded them.
    settings: Vec<GameSetting>,
    playing: Option<Playing>,
    pub scanning: bool,
    task: Option<gpui::Task<()>>,
    stale_check: Option<gpui::Task<()>>,
    /// The account's `/auth/me` activity has been looked at.
    me_checked: bool,
    /// The list last sent, so an unchanged poll never causes a presence broadcast.
    last_sent: Option<String>,
}

impl GameActivityState {
    /// The gateway is going away: the scanning ends with it.
    pub fn stop(&mut self) {
        self.task = None;
        self.last_sent = None;
        self.stale_check = None;
        self.scanning = false;
        self.playing = None;
    }

    /// Name, cover and start of the game being played.
    pub fn now_playing(&self) -> Option<(String, Option<String>, i64)> {
        self.playing.as_ref().map(|playing| (playing.name.clone(), playing.cover_url.clone(), playing.since))
    }

    fn shows(&self, game_id: i64) -> bool {
        self.show && !self.settings.iter().any(|setting| setting.game_id == game_id && !setting.show_in_status)
    }
}

fn path() -> Option<PathBuf> {
    Some(crate::platform::prefs_dir()?.join("game-activity.json"))
}

fn stored_show() -> bool {
    path()
        .and_then(|path| std::fs::read(path).ok())
        .and_then(|bytes| serde_json::from_slice::<Value>(&bytes).ok())
        .and_then(|value| value["showActivity"].as_bool())
        .unwrap_or(true)
}

fn store_show(show: bool) {
    let Some(path) = path() else { return };
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let _ = std::fs::write(path, json!({ "showActivity": show }).to_string());
}

pub(super) fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|duration| duration.as_millis() as i64)
        .unwrap_or_default()
}

pub(crate) fn window_hidden() -> bool {
    #[cfg(windows)]
    {
        crate::os::tray::main_window_hidden()
    }
    #[cfg(not(windows))]
    {
        false
    }
}

impl HomeView {
    /// Starts looking for games for the signed-in account (called with every new gateway).
    pub(crate) fn start_game_activity(&mut self, cx: &mut Context<Self>) {
        let Some((user, listed)) = self.data().map(|data| {
            (data.me.id, data.me.activities.as_array().is_some_and(|list| !list.is_empty()))
        }) else {
            return;
        };
        let games = &mut self.realtime.games;
        if games.user != user {
            games.user = user;
            games.settings.clear();
            games.me_checked = false;
        }
        if !std::mem::replace(&mut games.me_checked, true) && listed {
            self.clear_stale_activity_after(3, cx);
        }
        let games = &mut self.realtime.games;
        games.show = stored_show();
        games.playing = None;
        self.restart_game_scanner(cx);
    }

    fn restart_game_scanner(&mut self, cx: &mut Context<Self>) {
        self.realtime.games.scanning = false;
        self.realtime.games.task = self.realtime.games.show.then(|| {
            cx.spawn(async move |this, cx| {
                let mut scanner = Scanner::default();
                loop {
                    let job = this.update(cx, |this, cx| {
                        let session = this.data().map(|data| data.session.clone())?;
                        let games = &mut this.realtime.games;
                        games.scanning = true;
                        let hidden: HashSet<i64> =
                            games.settings.iter().filter(|game| !game.show_in_status).map(|game| game.game_id).collect();
                        let playing = games.playing.clone();
                        if this.settings.is_some() {
                            cx.notify();
                        }
                        Some((session, hidden, playing))
                    });
                    let Ok(Some((session, hidden, playing))) = job else { break };
                    let requested = playing.as_ref().filter(|p| p.process.is_empty()).map(|p| (p.game_id, p.since));
                    let work = cx.background_spawn(async move {
                        let api = crate::app_api::AppApi::for_session(session, 0).ok();
                        let change = scanner.scan(api.as_ref(), &hidden, playing.as_ref(), now_ms());
                        (scanner, change)
                    });
                    let (returned, change) = work.await;
                    scanner = returned;
                    let wait = this.update(cx, |this, cx| {
                        this.realtime.games.scanning = false;
                        // A search selection made during the lookup belongs to the next pass.
                        let manual = this.realtime.games.playing.as_ref()
                            .filter(|p| p.process.is_empty()).map(|p| (p.game_id, p.since));
                        if manual == requested {
                            this.apply_game_change(change);
                        }
                        if this.settings.is_some() {
                            cx.notify();
                        }
                        if window_hidden() {
                            30
                        } else if this.realtime.games.playing.is_some() {
                            20
                        } else {
                            10
                        }
                    });
                    let Ok(wait) = wait else { break };
                    cx.background_executor().timer(Duration::from_secs(wait)).await;
                }
            })
        });
    }

    fn apply_game_change(&mut self, change: Change) {
        match change {
            Change::Keep => {}
            Change::Clear => {
                self.realtime.games.playing = None;
                self.publish_presence(true);
            }
            Change::Set(playing) => {
                if self.realtime.games.shows(playing.game_id) {
                    self.realtime.games.playing = Some(playing);
                    self.broadcast_game();
                }
            }
        }
    }

    fn broadcast_game(&mut self) {
        let games = &self.realtime.games;
        if !games.playing.as_ref().is_some_and(|playing| games.shows(playing.game_id)) {
            return;
        }
        self.publish_presence(false);
    }

    /// The games this client reports (type 0). The Spotify track is set by the server, not here.
    /// `force` also resends an identical list.
    fn publish_presence(&mut self, force: bool) {
        let games = &self.realtime.games;
        let mut activities = Vec::new();
        if games.show {
            if let Some(playing) = games.playing.as_ref().filter(|playing| games.shows(playing.game_id)) {
                activities.push(json!({ "type": 0, "name": playing.name, "timestamps": { "start": playing.since } }));
            }
        }
        let list = Value::Array(activities);
        let signature = list.to_string();
        let games = &mut self.realtime.games;
        if !force && games.last_sent.as_deref() == Some(signature.as_str()) {
            return;
        }
        games.last_sent = Some(signature);
        self.send_game_presence(list);
    }

    fn send_game_presence(&self, activities: Value) {
        let state = match self.status {
            3 => "idle",
            2 => "dnd",
            4 => "invisible",
            _ => "online",
        };
        if let Some(gateway) = &self.gateway {
            gateway.set_presence(state, Some(activities));
        }
    }

    /// Our own presence says we are playing, but nothing here is: cleared unless a game turns up within two seconds.
    pub(crate) fn check_stale_activity(&mut self, user_id: &str, raw: &Value, cx: &mut Context<Self>) {
        let own = self.data().is_some_and(|data| data.me.id.to_string() == user_id);
        let listed = raw["activities"].as_array().is_some_and(|list| list.iter().any(|row| !super::model::is_listening(row)));
        if !own || !listed || self.realtime.games.playing.is_some() {
            return;
        }
        self.clear_stale_activity_after(2, cx);
    }

    fn clear_stale_activity_after(&mut self, seconds: u64, cx: &mut Context<Self>) {
        self.realtime.games.stale_check = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(Duration::from_secs(seconds)).await;
            let _ = this.update(cx, |this, _| {
                if this.realtime.games.playing.is_none() {
                    this.publish_presence(true);
                }
            });
        }));
    }

    /// A game picked in the settings search; the next scan takes it away again unless it is really running.
    pub(crate) fn set_manual_game(&mut self, game_id: i64, name: String, cover_url: Option<String>) {
        let since = now_ms();
        self.realtime.games.playing = Some(Playing { game_id, name, process: String::new(), cover_url, since });
        self.broadcast_game();
    }

    /// The server's answer on the settings page wins over what is stored here.
    pub(crate) fn game_settings_loaded(&mut self, show: bool, settings: Vec<GameSetting>, cx: &mut Context<Self>) {
        self.realtime.games.settings = settings;
        if self.realtime.games.show != show {
            self.set_show_activity(show, cx);
        }
    }

    pub(crate) fn set_show_activity(&mut self, show: bool, cx: &mut Context<Self>) {
        self.realtime.games.show = show;
        store_show(show);
        self.restart_game_scanner(cx);
    }

    /// The switch was saved: off takes the activity away, on shows the game again.
    pub(crate) fn show_activity_saved(&mut self, show: bool) {
        self.realtime.games.show = show;
        self.publish_presence(true);
    }

    pub(crate) fn set_game_visibility(&mut self, game_id: i64, show: bool) {
        if let Some(game) = self.realtime.games.settings.iter_mut().find(|game| game.game_id == game_id) {
            game.show_in_status = show;
        }
    }

    /// Hiding was saved: if it is the game being played, its activity goes.
    pub(crate) fn game_visibility_saved(&mut self, game_id: i64, show: bool) {
        if !show && self.realtime.games.playing.as_ref().is_some_and(|playing| playing.game_id == game_id) {
            self.publish_presence(true);
        }
    }
}
