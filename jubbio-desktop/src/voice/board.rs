//! Soundboard lifecycle, account preferences, and room playback.
use super::{board_wire as wire, engine, soundboard, volume_prefs, VoiceStatus};
use crate::{app_api::AppApi, home::HomeView, i18n::tr, input::TextInput, rest::types::soundboard::GuildSound};
use gpui::{prelude::*, Context, Entity};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::{
    collections::{HashMap, HashSet},
    sync::{atomic::Ordering, Arc},
    time::{Duration, Instant},
};

const PREFS: &str = "/api/v1/voice/me/soundboard";
const LIBRARY: &str = "/api/v1/soundboard/library";

#[derive(Deserialize, Serialize, Clone)]
#[serde(default)]
pub(super) struct Preferences {
    pub volume: f32,
    pub muted: bool,
    pub favorites: Vec<String>,
    pub entrance: String,
    pub guilds: HashMap<String, String>,
}
impl Default for Preferences {
    fn default() -> Self {
        Self {
            volume: 0.8,
            muted: false,
            favorites: vec![],
            entrance: String::new(),
            guilds: HashMap::new(),
        }
    }
}
impl Preferences {
    pub fn entrance(&self, guild: &str) -> &str {
        let key = self
            .guilds
            .get(guild)
            .filter(|key| key.as_str() != "default")
            .unwrap_or(&self.entrance);
        if key.starts_with("jb:") && wire::bytes(key).is_none() {
            ""
        } else {
            key
        }
    }
}
#[derive(Deserialize)]
struct Response {
    preferences: Option<Preferences>,
}

pub(super) struct Playing {
    pub id: String,
    pub who: String,
    pub control: Arc<soundboard::Control>,
    pub nonce: u64,
    pub volume: f32,
}
pub(super) struct Reaction {
    pub who: String,
    pub nonce: u64,
    pub emoji: String,
    pub image: String,
    pub start: Instant,
}
#[derive(Default)]
pub(super) struct Board {
    pub prefs: Preferences,
    pub ready: bool,
    owner: String,
    loading: bool,
    pub failed: bool,
    pending: Value,
    writing: bool,
    pub loaded: Option<Instant>,
    pub fetching: bool,
    pub chime: Option<Instant>,
    pub query: Option<Entity<TextInput>>,
    pub menu: bool,
    pub choices: bool,
    pub management: Option<u64>,
    label_requested: Option<String>,
    pub settings_guild: String,
    pub pick_guild: bool,
    pub trigger: &'static str,
    pub selected: String,
    pub jump: Option<String>,
    pub active_rail: Option<usize>,
    pub collapsed: HashSet<String>,
    pub playing: Vec<Playing>,
    pub reactions: Vec<Reaction>,
    animating: bool,
    pub scroll: gpui::ScrollHandle,
    pub rail: gpui::ScrollHandle,
    pub hovered_tile: Option<String>,
    last_send: Option<Instant>,
    checking: bool,
    received: HashMap<String, Instant>,
    entrances: HashMap<String, String>,
    waiting: Vec<wire::Event>,
    epoch: u64,
}
impl Board {
    pub fn playing_id(&self, id: &str) -> bool {
        self.playing.iter().any(|p| p.id == id && p.control.active())
    }
    pub fn speaking(&self, id: &str) -> bool {
        !id.is_empty() && self.playing.iter().any(|p| p.who == id && p.control.active())
    }
    pub fn stop(&mut self) {
        for p in self.playing.drain(..) {
            p.control.stop();
        }
        self.reactions.clear();
        self.waiting.clear();
    }
    pub fn stop_preview(&mut self) {
        self.playing.retain(|p| {
            if p.who.is_empty() {
                p.control.stop();
                false
            } else {
                true
            }
        });
    }
    pub fn leave(&mut self) {
        self.stop();
        self.epoch = crate::navigation::next_request_epoch();
        self.received.clear();
        self.entrances.clear();
        self.chime = None;
        self.last_send = None;
        self.checking = false;
        self.fetching = false;
        self.management = None;
        self.label_requested = None;
        self.menu = false;
        self.choices = false;
        self.query = None;
        self.selected.clear();
        self.hovered_tile = None;
    }
}
impl Drop for Board {
    fn drop(&mut self) {
        self.stop();
    }
}

fn merge(pending: &mut Value, patch: Value) {
    if let Value::Object(fields) = patch {
        for (key, value) in fields {
            if key == "guilds" && pending["guilds"].is_object() {
                merge(&mut pending["guilds"], value);
            } else {
                pending[key] = value;
            }
        }
    }
}

enum Lookup {
    Publish,
    Receive(String),
    Label,
}

impl HomeView {
    pub(crate) fn open_board_from(&mut self, trigger: &'static str, window: &mut gpui::Window, cx: &mut Context<Self>) {
        self.voice.board.trigger = trigger;
        self.toggle_voice_soundboard(cx);
        if let Some(input) = self.voice.board.query.as_ref() {
            input.update(cx, |i, _| i.focus(window));
        }
    }

    pub(crate) fn toggle_voice_soundboard(&mut self, cx: &mut Context<Self>) {
        if !self.voice.has_soundboard() {
            return;
        }
        self.voice.soundboard_open = !self.voice.soundboard_open;
        self.voice.board.menu = false;
        self.voice.board.choices = false;
        self.voice.board.pick_guild = false;
        self.voice.board.selected.clear();
        self.voice.board.jump = None;
        self.voice.board.active_rail = None;
        self.voice.board.hovered_tile = None;
        self.voice.board.collapsed.clear();
        if self.voice.soundboard_open {
            self.voice.board.scroll = gpui::ScrollHandle::new();
            self.voice.board.rail = gpui::ScrollHandle::new();
            self.ensure_board_prefs(true, cx);
            self.load_voice_sounds(cx);
            let field =
                cx.new(|cx| crate::chat::emoji_picker::picker_input(tr("soundboard.search"), cx).with_max_len(64));
            cx.subscribe(&field, |this, _, _: &crate::input::Edited, cx| {
                this.voice.board.selected.clear();
                this.voice.board.jump = None;
                this.voice.board.hovered_tile = None;
                this.voice
                    .board
                    .scroll
                    .set_offset(gpui::point(gpui::px(0.), gpui::px(0.)));
                cx.notify()
            })
            .detach();
            self.voice.board.query = Some(field);
        } else {
            self.voice.board.stop_preview();
            self.voice.board.query = None;
        }
        cx.notify();
    }

    pub(crate) fn ensure_board_prefs(&mut self, retry: bool, cx: &mut Context<Self>) {
        let Some(owner) = self.me_id() else { return };
        let Some(session) = self.data().map(|d| d.session.clone()) else {
            return;
        };
        let b = &mut self.voice.board;
        if b.owner != owner {
            if !b.owner.is_empty() {
                *b = Board::default();
                self.voice.sounds.clear();
            }
            b.owner = owner.clone();
        }
        if b.loading || (b.ready && !b.failed) || (b.failed && !retry) {
            return;
        }
        if b.ready {
            self.flush_board(cx);
            return;
        }
        b.loading = true;
        let work = cx.background_spawn(async move {
            AppApi::for_session(session, 0)?.silent_json::<Response>(reqwest::Method::GET, PREFS, None)
        });
        cx.spawn(async move |this, cx| {
            let result = work.await;
            let _ = this.update(cx, |this, cx| {
                if this.me_id().as_ref() != Some(&owner) {
                    return;
                }
                let b = &mut this.voice.board;
                b.loading = false;
                b.failed = result.is_err();
                if let Ok(saved) = result {
                    b.prefs = saved.preferences.unwrap_or_default();
                    b.ready = true;
                    this.receive_board_events(cx);
                }
                cx.notify()
            });
        })
        .detach();
    }

    pub(super) fn edit_board(&mut self, patch: Value, cx: &mut Context<Self>) {
        if !self.voice.board.ready {
            return;
        }
        merge(&mut self.voice.board.pending, patch);
        self.refresh_board_levels();
        self.flush_board(cx);
        cx.notify()
    }

    // One writer per account. Slider drags coalesce and responses never roll back a newer change.
    fn flush_board(&mut self, cx: &mut Context<Self>) {
        let Some(session) = self.data().map(|d| d.session.clone()) else {
            return;
        };
        let b = &mut self.voice.board;
        if b.writing || b.pending.is_null() {
            return;
        }
        b.writing = true;
        let owner = b.owner.clone();
        let delay = b.pending.get("volume").is_some();
        cx.spawn(async move |this, cx| {
            if delay {
                cx.background_executor().timer(Duration::from_millis(300)).await;
            }
            let Some(changes) = this
                .update(cx, |this, _| {
                    (this.me_id().as_ref() == Some(&owner)).then(|| this.voice.board.pending.take())
                })
                .ok()
                .flatten()
            else {
                return;
            };
            let body = changes.clone();
            let result = cx
                .background_spawn(async move {
                    AppApi::for_session(session, 0)?.silent_json::<Response>(reqwest::Method::PATCH, PREFS, Some(&body))
                })
                .await;
            let _ = this.update(cx, |this, cx| {
                if this.me_id().as_ref() != Some(&owner) {
                    return;
                }
                let b = &mut this.voice.board;
                b.writing = false;
                b.failed = result.is_err();
                if b.failed {
                    let later = std::mem::replace(&mut b.pending, changes);
                    merge(&mut b.pending, later);
                    this.toast(crate::auth::ToastKind::Error, tr("soundboard.saveFailed"), "", cx);
                } else {
                    this.flush_board(cx);
                }
                cx.notify()
            });
        })
        .detach();
    }

    pub(super) fn load_voice_sounds(&mut self, cx: &mut Context<Self>) {
        let b = &self.voice.board;
        if b.fetching || b.loaded.is_some_and(|time| time.elapsed() < Duration::from_secs(60)) {
            return;
        }
        let Some(session) = self.data().map(|d| d.session.clone()) else {
            return;
        };
        let epoch = b.epoch;
        let owner = self.me_id();
        self.voice.board.fetching = true;
        self.voice.sound_load_error = false;
        let work = cx.background_spawn(async move {
            AppApi::for_session(session, 0)?.silent_json::<Vec<GuildSound>>(reqwest::Method::GET, LIBRARY, None)
        });
        cx.spawn(async move |this, cx| {
            let result = work.await;
            let _ = this.update(cx, |this, cx| {
                if this.me_id() != owner || epoch != this.voice.board.epoch {
                    return;
                }
                this.voice.board.fetching = false;
                this.voice.sound_load_error = result.is_err();
                if let Ok(mut sounds) = result {
                    sounds.retain(|s| {
                        s.available && wire::numeric(&s.guild_id) && wire::encode(&s.guild_id, s).is_some()
                    });
                    this.voice.sounds = sounds;
                    this.voice.board.loaded = Some(Instant::now());
                }
                cx.notify()
            });
        })
        .detach();
    }

    pub(super) fn board_can_send(&self) -> bool {
        self.voice.status == VoiceStatus::Joined
            && !self.voice.self_deaf
            && !self.voice.snapshot.server_muted
            && !self.voice.snapshot.board_blocked
            && self.voice.snapshot.can_speak
            && self.voice.engine.is_some()
    }

    pub(super) fn board_send(&mut self, sound: GuildSound, cx: &mut Context<Self>) {
        if !self.board_can_send() {
            self.toast(crate::auth::ToastKind::Info, tr("soundboard.cannotPlay"), "", cx);
            return;
        }
        if self.voice.board.checking {
            return;
        }
        if self
            .voice
            .board
            .last_send
            .is_some_and(|t| t.elapsed() < Duration::from_millis(700))
        {
            self.toast(crate::auth::ToastKind::Info, tr("soundboard.wait"), "", cx);
            return;
        }
        if !sound.guild_id.is_empty() && self.voice.guild_id.as_ref() != Some(&sound.guild_id) {
            self.voice.board.checking = true;
            self.board_lookup(sound.guild_id, sound.id, Lookup::Publish, cx);
        } else {
            self.board_publish(sound, cx);
        }
    }

    /// Resolve the saved selection in voice settings without fetching every server's catalog.
    pub(super) fn ensure_board_label(&mut self, guild: &str, cx: &mut Context<Self>) {
        let b = &self.voice.board;
        if !b.ready || b.loaded.is_some() || b.fetching {
            return;
        }
        let key = b.prefs.entrance(guild);
        let (source, id) = key.split_once(':').unwrap_or((guild, key));
        if !wire::numeric(source)
            || !wire::numeric(id)
            || self.voice.sounds.iter().any(|s| s.id == id && s.guild_id == source)
        {
            return;
        }
        let label = format!("{source}:{id}");
        if b.label_requested.as_ref() == Some(&label) {
            return;
        }
        let (source, id) = (source.to_owned(), id.to_owned());
        self.voice.board.label_requested = Some(label);
        self.board_lookup(source, id, Lookup::Label, cx);
    }

    fn board_lookup(&mut self, source: String, id: String, purpose: Lookup, cx: &mut Context<Self>) {
        let publishing = matches!(purpose, Lookup::Publish);
        let Some(session) = self.data().map(|d| d.session.clone()) else {
            self.voice.board.checking = false;
            return;
        };
        if !wire::numeric(&source) || !wire::numeric(&id) {
            self.voice.board.checking = false;
            return;
        }
        let epoch = self.voice.board.epoch;
        let at = Instant::now();
        let path = format!("/api/v1/guilds/{source}/soundboard-sounds/{id}");
        let work = cx.background_spawn(async move {
            AppApi::for_session(session, 0)?.silent_json::<GuildSound>(reqwest::Method::GET, &path, None)
        });
        cx.spawn(async move |this, cx| {
            let result = work.await;
            let _ = this.update(cx, |this, cx| {
                if this.voice.board.epoch != epoch {
                    return;
                }
                if publishing {
                    this.voice.board.checking = false;
                }
                if let Ok(s) = result {
                    if s.id == id && s.guild_id == source && s.available && at.elapsed() < Duration::from_secs(6) {
                        if matches!(purpose, Lookup::Label) {
                            if this.voice.board.loaded.is_none() && !this.voice.sounds.iter().any(|old| old.id == id) {
                                this.voice.sounds.push(s);
                                cx.notify();
                            }
                        } else if let Lookup::Receive(who) = purpose {
                            if this.voice.snapshot.remote_members.contains_key(&who)
                                && !this.voice.snapshot.sound_blocked.contains(&who)
                            {
                                this.start_board_sound(s, who, None, None, cx);
                            }
                        } else {
                            this.board_publish(s, cx);
                        }
                        return;
                    }
                }
                if publishing {
                    this.toast(crate::auth::ToastKind::Error, tr("soundboard.cannotPlay"), "", cx);
                }
            });
        })
        .detach();
    }

    fn board_publish(&mut self, sound: GuildSound, cx: &mut Context<Self>) {
        if !self.board_can_send() {
            return;
        }
        let Some(guild) = self.voice.guild_id.as_deref() else {
            return;
        };
        let Some(data) = wire::encode(guild, &sound) else {
            return;
        };
        self.voice.board.last_send = Some(Instant::now());
        if let Some(engine) = &self.voice.engine {
            engine.send(engine::Command::Sound(data));
        }
        self.start_board_sound(sound, self.voice.snapshot.identity.clone(), None, None, cx);
    }
    pub(super) fn receive_board_events(&mut self, cx: &mut Context<Self>) {
        if self.voice.snapshot.phase != engine::Phase::Connected || !self.voice.has_soundboard() {
            self.voice.board.stop();
            return;
        }
        if !self.voice.board.ready && !self.voice.board.loading && !self.voice.board.failed {
            self.ensure_board_prefs(false, cx);
        }
        let snap = &self.voice.snapshot;
        let b = &mut self.voice.board;
        for packet in &snap.sound_events {
            if packet.nonce <= self.voice.sound_seen {
                continue;
            }
            self.voice.sound_seen = packet.nonce;
            if self.voice.self_deaf || snap.server_deaf {
                continue;
            }
            if b.waiting.len() >= 32 {
                b.waiting.remove(0);
            }
            b.waiting.push(packet.clone());
        }
        if self.voice.self_deaf || snap.server_deaf {
            b.stop();
            return;
        }
        let present = |who: &str| {
            who.is_empty()
                || who == snap.identity
                || (snap.remote_members.contains_key(who) && !snap.sound_blocked.contains(who))
        };
        b.playing.retain(|p| {
            if present(&p.who) {
                true
            } else {
                p.control.stop();
                false
            }
        });
        b.reactions.retain(|r| present(&r.who));
        b.received.retain(|who, _| present(who));
        b.entrances.retain(|who, _| present(who));
        if !b.ready {
            return;
        }
        for packet in std::mem::take(&mut b.waiting) {
            if packet.at.elapsed() > Duration::from_secs(6) {
                continue;
            }
            let snap = &self.voice.snapshot;
            let local = packet.who == snap.identity;
            if !local && !snap.remote_members.contains_key(&packet.who) {
                self.voice.board.waiting.push(packet);
                continue;
            }
            if snap.sound_blocked.contains(&packet.who) || (local && (!self.board_can_send() || packet.sid.is_none())) {
                continue;
            }
            let mut after = None;
            if let Some(sid) = packet.sid {
                let current = if local {
                    &snap.local_sid
                } else {
                    &snap.remote_members[&packet.who].sid
                };
                if current != &sid || self.voice.board.entrances.get(&packet.who) == Some(&sid) {
                    continue;
                }
                self.voice.board.entrances.insert(packet.who.clone(), sid);
                after = self.voice.board.chime;
            } else {
                if self
                    .voice
                    .board
                    .received
                    .get(&packet.who)
                    .is_some_and(|t| packet.at.saturating_duration_since(*t) < Duration::from_millis(600))
                {
                    continue;
                }
                self.voice.board.received.insert(packet.who.clone(), packet.at);
            }
            if let Some(sound) = packet.clip {
                self.start_board_sound(sound, packet.who, after, None, cx)
            } else if let Some(guild) = self.voice.guild_id.clone() {
                self.board_lookup(guild, packet.id, Lookup::Receive(packet.who), cx)
            }
        }
    }

    pub(super) fn board_gain(&self, who: &str) -> f32 {
        let prefs = &self.voice.board.prefs;
        if self.voice.self_deaf || self.voice.snapshot.server_deaf || prefs.muted {
            return 0.;
        }
        let personal = if who.is_empty() || who == self.voice.snapshot.identity {
            1.
        } else {
            volume_prefs::get(who, false)
        };
        personal * prefs.volume * self.voice.prefs.output_volume / 100.
    }

    pub(super) fn refresh_board_levels(&mut self) {
        if self.board_gain("") <= 0. {
            self.voice.board.stop();
            return;
        }
        for p in &self.voice.board.playing {
            p.control.set_gain(self.board_gain(&p.who) * p.volume);
        }
    }

    pub(super) fn preview_board(&mut self, sound: GuildSound, cx: &mut Context<Self>) {
        self.start_board_sound(sound, String::new(), None, None, cx)
    }

    fn board_react(&mut self, who: String, s: &GuildSound, nonce: u64, cx: &mut Context<Self>) {
        let list = &mut self.voice.board.reactions;
        if list.len() >= 12 {
            list.remove(0);
        }
        list.push(Reaction {
            who,
            nonce,
            emoji: if s.emoji.is_empty() {
                "🔊".into()
            } else {
                s.emoji.clone()
            },
            image: s.image_url.clone(),
            start: Instant::now(),
        });
        if self.voice.board.animating {
            return;
        }
        self.voice.board.animating = true;
        cx.spawn(async move |this, cx| loop {
            cx.background_executor().timer(Duration::from_millis(32)).await;
            let alive = this
                .update(cx, |this, cx| {
                    let list = &mut this.voice.board.reactions;
                    list.retain(|r| r.start.elapsed() < Duration::from_millis(1400));
                    cx.notify();
                    this.voice.board.animating = !list.is_empty();
                    this.voice.board.animating
                })
                .unwrap_or(false);
            if !alive {
                break;
            }
        })
        .detach();
    }

    pub(super) fn start_board_sound(
        &mut self,
        sound: GuildSound,
        who: String,
        after: Option<Instant>,
        raw: Option<Vec<u8>>,
        cx: &mut Context<Self>,
    ) {
        if self.voice.self_deaf {
            return;
        }
        if who.is_empty() {
            self.voice.board.stop_preview();
        }
        let nonce = crate::navigation::next_request_epoch();
        let gain = self.board_gain(&who) * sound.volume as f32;
        if gain <= 0. {
            if !who.is_empty() && (self.voice.board.prefs.muted || self.voice.board.prefs.volume == 0.) {
                self.board_react(who, &sound, nonce, cx);
            }
            return;
        }
        let device = match &self.voice.devices {
            Some(crate::home::Fetch::Ready(devices)) => devices
                .name(false, &self.voice.prefs.output_device)
                .unwrap_or_default()
                .to_owned(),
            _ => String::new(),
        };
        let control = Arc::new(soundboard::Control::default());
        control.set_gain(gain);
        let playing = &mut self.voice.board.playing;
        if playing.len() >= 4 {
            playing.remove(0).control.stop();
        }
        playing.push(Playing {
            id: sound.id.clone(),
            who: who.clone(),
            control: control.clone(),
            nonce,
            volume: sound.volume as f32,
        });
        soundboard::play(sound.clone(), raw, control.clone(), device, after);
        cx.spawn(async move |this, cx| {
            let mut shown = false;
            loop {
                cx.background_executor().timer(Duration::from_millis(16)).await;
                if control.finished.load(Ordering::Acquire) || control.stopped.load(Ordering::Acquire) {
                    break;
                }
                if !shown && control.active() {
                    shown = true;
                    if this
                        .update(cx, |this, cx| {
                            if !who.is_empty() && control.active() {
                                this.board_react(who.clone(), &sound, nonce, cx);
                            }
                            cx.notify();
                        })
                        .is_err()
                    {
                        control.stop();
                        return;
                    }
                }
            }
            let _ = this.update(cx, |this, cx| {
                this.voice.board.playing.retain(|p| p.nonce != nonce);
                if !control.started.load(Ordering::Acquire)
                    && !control.stopped.load(Ordering::Acquire)
                    && (who.is_empty() || who == this.voice.snapshot.identity)
                {
                    this.toast(crate::auth::ToastKind::Error, tr("soundboard.unreadable"), "", cx);
                }
                cx.notify();
            });
        })
        .detach();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    #[test]
    fn soundboard_border_tracks_every_voice_and_previews_never_speak() {
        let mut board = Board::default();
        let mut add = |who: &str, nonce| {
            let control = Arc::new(soundboard::Control::default());
            board.playing.push(Playing {
                id: "jb:meow".into(),
                who: who.to_string(),
                control: control.clone(),
                nonce,
                volume: 1.,
            });
            control
        };
        let preview = add("", 1);
        let first = add("42", 2);
        let second = add("42", 3);
        assert!(!board.playing_id("jb:meow"));
        preview.started.store(true, Ordering::Release);
        assert!(board.playing_id("jb:meow"));
        assert!(!board.speaking("42"));
        first.started.store(true, Ordering::Release);
        second.started.store(true, Ordering::Release);
        board.stop_preview();
        first.finished.store(true, Ordering::Release);
        assert!(board.speaking("42"));
        assert!(board.playing_id("jb:meow"));
        board.leave();
        assert!(!board.playing_id("jb:meow"));
        assert!(second.stopped.load(Ordering::Acquire));
    }
    #[test]
    fn soundboard_inheritance_and_coalescing() {
        let mut prefs = Preferences {
            entrance: "jb:meow".into(),
            ..Default::default()
        };
        assert_eq!(prefs.entrance("1"), "jb:meow");
        prefs.guilds.insert("1".into(), "".into());
        assert_eq!(prefs.entrance("1"), "");
        prefs.guilds.insert("1".into(), "2:3".into());
        assert_eq!(prefs.entrance("1"), "2:3");
        let mut patch = json!({"guilds":{"2":"jb:boing"},"volume":0.3});
        merge(&mut patch, json!({"guilds":{"1":""},"volume":0.6}));
        assert_eq!(patch, json!({"guilds":{"1":"","2":"jb:boing"},"volume":0.6}));
    }
}
