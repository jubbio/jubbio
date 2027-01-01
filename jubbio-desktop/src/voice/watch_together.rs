//! Seyir. Syncing a server snapshot never opts the listener into playback.
mod controls;
mod launcher;
mod playback;
#[cfg(test)]
mod wire_tests;
use crate::{
    home::HomeView,
    input::{Cancel, Edited, Submit, TextInput},
    rest::voice::{self, WatchActionVariant, WatchSnapshot},
};
use gpui::{prelude::*, Context, Entity};
use playback::{Control, MAX_POSITION};
use std::{
    collections::VecDeque,
    sync::Mutex,
    time::{Duration, Instant},
};

pub(super) fn enabled_in(guild: &str, _social: bool) -> bool {
    !guild.is_empty() && !guild.starts_with("dm-call-") && (cfg!(debug_assertions) || guild == PILOT_GUILD)
}
pub(super) const TOPIC: &str = "jubbio.watch.v1";
const PILOT_GUILD: &str = "568556917736087552";

#[derive(Clone)]
pub(super) struct Tick {
    pub nonce: Option<i64>,
    pub seq: u64,
    pub sender: String,
    pub playing: bool,
    pub pos: i64,
}

// This per-player protocol contains playback information only. A retired view
// cannot report a late seek or request the next video, even in the same room.
struct Player {
    key: u64,
    desired: serde_json::Value,
    progress: Option<Progress>,
}

#[derive(Clone, Copy, serde::Deserialize)]
struct Progress {
    epoch: u64,
    time: i64,
    duration: i64,
    #[serde(default)]
    change: Option<bool>,
    #[serde(default)]
    seek: bool,
}

static PLAYER: Mutex<Option<Player>> = Mutex::new(None);

// A projection can be switched and then dismissed before the next paint.
// Revoke the old view immediately, while preserving an unrelated newer one.
fn retire_player(key: Option<u64>) {
    let Some(key) = key else { return };
    let mut lock = PLAYER.lock().unwrap_or_else(|lock| lock.into_inner());
    if lock.as_ref().is_some_and(|p| p.key == key) {
        *lock = None;
    }
}

pub(crate) fn player_state(key: u64, body: &[u8]) -> serde_json::Value {
    let mut lock = PLAYER.lock().unwrap_or_else(|lock| lock.into_inner());
    let Some(view) = lock.as_mut().filter(|p| p.key == key) else {
        return serde_json::Value::Null;
    };
    if !body.is_empty() && body.len() <= 512 {
        if let Ok(progress) = serde_json::from_slice::<Progress>(body) {
            if view.desired["epoch"] == progress.epoch
                && (0..=MAX_POSITION).contains(&progress.time)
                && (0..=MAX_POSITION).contains(&progress.duration)
            {
                // Keep a local iframe gesture until the GPUI event loop consumes it.
                if progress.change.is_some() && view.desired["controls"] != true {
                    return view.desired.clone();
                }
                if progress.change.is_some()
                    || view
                        .progress
                        .is_none_or(|prev| prev.change.is_none() || prev.epoch != progress.epoch)
                {
                    view.progress = Some(progress);
                }
            }
        }
    }
    view.desired.clone()
}

#[derive(Default)]
pub(super) struct WatchTogether {
    wayland: bool,
    input: Option<Entity<TextInput>>,
    current: Option<(WatchSnapshot, Instant)>,
    departed_owner: Option<String>,
    participating: bool,
    changing: bool,
    expanded: bool,
    on_screen: bool,
    captions: bool,
    duration: i64,
    scrub: Option<i64>,
    last_tick: Option<Instant>,
    queued: VecDeque<Control>,
    next_command: Option<Instant>,
    command_timer: Option<u64>,
    syncing: bool,
    refresh_pending: bool,
    busy: bool,
    request: u64,
    revision: u64,
    player: Option<u64>,
    error: Option<String>,
}

impl Drop for WatchTogether {
    fn drop(&mut self) {
        self.clear_player();
    }
}

impl WatchTogether {
    fn clear_player(&mut self) {
        self.queued.clear();
        self.command_timer = None;
        self.last_tick = None;
        self.scrub = None;
        self.duration = 0;
        retire_player(self.player.take());
    }

    fn leave(&mut self) {
        self.participating = false;
        self.changing = false;
        self.expanded = false;
        self.on_screen = false;
        self.input = None;
        self.captions = false;
        self.error = None;
        self.clear_player();
    }

    fn position(&self) -> i64 {
        self.current.as_ref().map_or(0, |(session, at)| {
            playback::position(session.pos, at.elapsed().as_secs(), session.playing, self.duration)
        })
    }
}

fn wayland(_window: &gpui::Window) -> bool {
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        use wry::raw_window_handle::{HasWindowHandle, RawWindowHandle};
        return HasWindowHandle::window_handle(_window)
            .is_ok_and(|handle| matches!(handle.as_raw(), RawWindowHandle::Wayland(_)));
    }
    #[cfg(any(windows, target_os = "macos", not(unix)))]
    false
}

fn valid_id(id: &str) -> bool {
    id.len() == 11
        && id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-'))
}

fn parse_time(text: &str) -> i64 {
    if let Ok(seconds) = text.parse::<u64>() {
        return seconds.min(86_400) as i64;
    }
    let mut total = 0u64;
    let mut number = None::<u64>;
    let mut previous = 3;
    for byte in text.bytes() {
        if byte.is_ascii_digit() {
            number = Some(
                number
                    .unwrap_or(0)
                    .saturating_mul(10)
                    .saturating_add(u64::from(byte - b'0')),
            );
        } else {
            let (order, scale) = match byte {
                b'h' => (2, 3600),
                b'm' => (1, 60),
                b's' => (0, 1),
                _ => return 0,
            };
            let Some(value) = number.take() else { return 0 };
            if order >= previous {
                return 0;
            }
            previous = order;
            total = total.saturating_add(value.saturating_mul(scale));
        }
    }
    if number.is_some() {
        return 0;
    }
    total.min(86_400) as i64
}

fn parse_youtube(text: &str) -> Option<(String, i64)> {
    let text = text.trim();
    if valid_id(text) {
        return Some((text.to_owned(), 0));
    }
    let url = if text.contains("://") {
        reqwest::Url::parse(text)
    } else {
        reqwest::Url::parse(&format!("https://{text}"))
    }
    .ok()?;
    if !matches!(url.scheme(), "http" | "https") || !url.username().is_empty() || url.password().is_some() {
        return None;
    }
    let host = url.host_str()?;
    let host = ["www.", "m.", "music."]
        .iter()
        .find_map(|prefix| host.strip_prefix(prefix))
        .unwrap_or(host);
    let query = |key: &str| {
        url.query_pairs()
            .find(|(name, _)| name == key)
            .map(|(_, value)| value.into_owned())
    };
    let mut path = url.path_segments()?;
    let first = path.next()?;
    let id = match host {
        "youtu.be" => Some(first.to_owned()),
        "youtube.com" | "youtube-nocookie.com" if url.path() == "/watch" => query("v"),
        "youtube.com" | "youtube-nocookie.com" if matches!(first, "embed" | "shorts" | "live" | "v") => {
            path.next().map(str::to_owned)
        }
        _ => None,
    }?;
    valid_id(&id).then(|| {
        (
            id,
            query("t")
                .filter(|v| !v.is_empty())
                .or_else(|| query("start"))
                .as_deref()
                .map_or(0, parse_time),
        )
    })
}

impl HomeView {
    pub(super) fn close_watch_if_owner_left(
        &mut self,
        participants: &std::collections::BTreeMap<String, super::engine::Quality>,
        cx: &mut Context<Self>,
    ) {
        let state = &self.voice.watch_together;
        let departed = state
            .current
            .as_ref()
            .and_then(|(session, _)| session.by.as_ref())
            .filter(|owner| self.voice.snapshot.quality.contains_key(*owner) && !participants.contains_key(*owner))
            .cloned();
        if let Some(owner) = departed {
            let state = &mut self.voice.watch_together;
            state.departed_owner = Some(owner);
            state.leave();
            state.current = None;
            crate::video::hide_watch_media();
            state.request = crate::navigation::next_request_epoch();
            state.busy = false;
            state.syncing = false;
            state.refresh_pending = false;
            cx.notify();
        }
    }

    pub(super) fn apply_watch_tick(&mut self, tick: &Tick, cx: &mut Context<Self>) {
        let state = &mut self.voice.watch_together;
        let Some((current, at)) = state.current.as_mut() else {
            return;
        };
        if state.busy
            || current.by.as_deref() != Some(tick.sender.as_str())
            || (tick.nonce.is_some() && tick.nonce != current.nonce)
        {
            return;
        }
        current.playing = tick.playing;
        current.pos = tick.pos;
        *at = Instant::now();
        state.revision = crate::navigation::next_request_epoch();
        cx.notify();
    }

    pub(crate) fn voice_watch_available(&self) -> bool {
        let (Some(guild), Some(channel)) = (self.voice.guild_id.as_deref(), self.voice.channel_id.as_deref()) else {
            return false;
        };
        self.voice.status == super::VoiceStatus::Joined
            && enabled_in(guild, self.voice.social.is_some())
            && ((cfg!(debug_assertions) && guild == "preview")
                || self
                    .current_room(guild, channel)
                    .is_some_and(|room| self.room_mask(guild, &room, crate::permissions::CONNECT)))
    }

    pub(super) fn watch_participating(&self) -> bool {
        self.voice.watch_together.participating
    }

    pub(super) fn watch_presence(&self) -> bool {
        self.watch_participating() && !self.voice.watch_together.wayland
    }

    pub(super) fn watch_expanded(&self) -> bool {
        let state = &self.voice.watch_together;
        state.participating && ((state.expanded && !self.watch_projected()) || state.input.is_some())
    }

    fn watch_can_project(&self) -> bool {
        self.voice.social.as_ref().is_some_and(|room| room.scene_screen)
            && self
                .voice
                .guild_id
                .as_deref()
                .is_some_and(|guild| enabled_in(guild, true))
    }

    fn watch_projected(&self) -> bool {
        self.watch_can_project()
            && self.voice.watch_together.on_screen
            && self.voice.watch_together.input.is_none()
            && self.watch_participating()
    }

    pub(super) fn watch_screen_state(&self) -> Option<serde_json::Value> {
        if !self.watch_projected() || !self.voice_watch_available() || !self.native_surface_clear() {
            return None;
        }
        let state = &self.voice.watch_together;
        let (session, _) = state.current.as_ref()?;
        let id = session.video_id.as_deref().filter(|id| valid_id(id))?;
        Some(serde_json::json!({
            "id": id, "key": state.player?, "epoch": state.revision,
            "pos": state.position(), "playing": session.playing, "captions": state.captions,
        }))
    }

    pub(super) fn watch_screen_progress(&mut self, value: &serde_json::Value) {
        if !self.watch_projected() {
            return;
        }
        let state = &self.voice.watch_together;
        let Some(key) = state.player else { return };
        if value["key"] != key || value["epoch"] != state.revision {
            return;
        }
        let (Some(time), Some(duration)) = (value["time"].as_i64(), value["duration"].as_i64()) else {
            return;
        };
        if !(0..=MAX_POSITION).contains(&time) || !(0..=MAX_POSITION).contains(&duration) {
            return;
        }
        if let Some(view) = PLAYER
            .lock()
            .unwrap_or_else(|lock| lock.into_inner())
            .as_mut()
            .filter(|view| view.key == key)
        {
            view.progress = Some(Progress {
                epoch: state.revision,
                time,
                duration,
                change: None,
                seek: false,
            });
        }
    }

    pub(super) fn watch_screen_error(&mut self, key: Option<u64>, cx: &mut Context<Self>) {
        if self.watch_projected() && key.is_some() && self.voice.watch_together.player == key {
            self.switch_watch_projection(cx);
            self.toast(
                crate::auth::ToastKind::Error,
                crate::i18n::tr("watchSources.failed"),
                "",
                cx,
            );
        }
    }

    fn switch_watch_projection(&mut self, cx: &mut Context<Self>) {
        if !self.watch_can_project() {
            return;
        }
        let state = &mut self.voice.watch_together;
        // Retire the previous key before attaching the other WebView.
        state.on_screen = !state.on_screen;
        retire_player(state.player.replace(crate::navigation::next_request_epoch()));
        crate::video::hide_watch_media();
        cx.notify();
    }

    pub(super) fn leave_watch(&mut self, cx: &mut Context<Self>) {
        self.voice.panel.apps.roster = None;
        self.voice.watch_together.leave();
        crate::video::hide_watch_media();
        cx.notify();
    }

    pub(super) fn dismiss_watch(&mut self, cx: &mut Context<Self>) {
        let state = &mut self.voice.watch_together;
        if state.changing && state.current.is_some() {
            state.changing = false;
            state.input = None;
            state.error = None;
            cx.notify();
        } else {
            self.leave_watch(cx);
        }
    }

    pub(crate) fn open_watch_together(&mut self, window: &mut gpui::Window, cx: &mut Context<Self>) {
        if !self.voice_watch_available() {
            return;
        }
        if self.guild_shared.is_some() {
            self.close_shared(cx);
        }
        let state = &mut self.voice.watch_together;
        state.wayland = wayland(window);
        state.participating = true;
        state.changing = false;
        if state.on_screen {
            retire_player(state.player.take());
        }
        state.on_screen = false;
        state.expanded = true;
        state.error = None;
        if state.current.is_none() || state.wayland {
            self.watch_input(window, cx);
        } else {
            state.input = None;
            state.player.get_or_insert_with(crate::navigation::next_request_epoch);
        }
        self.sync_watch_together(cx);
        cx.notify();
    }

    fn watch_input(&mut self, window: &mut gpui::Window, cx: &mut Context<Self>) {
        let input = cx.new(|cx| {
            TextInput::new("https://www.youtube.com/watch?v=…", false, cx)
                .with_text_size(15.)
                .with_max_len(4096)
                .with_placeholder_alpha(1.)
        });
        input.read(cx).focus(window);
        cx.subscribe(&input, |this, _, _: &Edited, cx| {
            this.voice.watch_together.error = None;
            cx.notify();
        })
        .detach();
        cx.subscribe(&input, |this, _, _: &Submit, cx| this.watch_start(cx))
            .detach();
        cx.subscribe(&input, |this, _, _: &Cancel, cx| this.dismiss_watch(cx))
            .detach();
        self.voice.watch_together.input = Some(input);
    }

    fn change_watch(&mut self, window: &mut gpui::Window, cx: &mut Context<Self>) {
        if !self.watch_can_start() {
            return;
        }
        self.voice.watch_together.changing = true;
        self.voice.watch_together.error = None;
        self.watch_input(window, cx);
        crate::video::hide_watch_media();
        cx.notify();
    }

    pub(super) fn sync_watch_together(&mut self, cx: &mut Context<Self>) {
        self.watch_request(None, cx);
    }

    fn watch_request(&mut self, action: Option<WatchActionVariant>, cx: &mut Context<Self>) {
        #[cfg(debug_assertions)]
        if self.voice.guild_id.as_deref() == Some("preview") {
            return;
        }
        if !self.voice_watch_available() {
            return;
        }
        let (Some(guild), Some(channel)) = (self.voice.guild_id.clone(), self.voice.channel_id.clone()) else {
            return;
        };
        let Some(session) = self.data().map(|data| data.session.clone()) else {
            return;
        };
        let state = &mut self.voice.watch_together;
        let writing = action.is_some();
        let loading = action.as_ref().is_some_and(|body| body.action == "load");
        if state.busy || (!writing && state.syncing) {
            if !writing {
                state.refresh_pending = true;
            }
            return;
        }
        state.busy = writing;
        state.syncing = true;
        state.request = crate::navigation::next_request_epoch();
        let request = state.request;
        if writing {
            state.error = None;
            // voice-service throttles writes from the same user at 120 ms.
            state.next_command = Some(Instant::now() + Duration::from_millis(140));
        }
        let generation = self.realtime.generation;
        let target = (guild.clone(), channel.clone());
        let work = cx.background_spawn(async move {
            let api = crate::app_api::AppApi::for_session(session, 0)?;
            match action {
                Some(body) => voice::send_watch_action(&api, &target.0, &target.1, &body),
                None => voice::get_watch_state(&api, &target.0, &target.1),
            }
        });
        cx.spawn(async move |view, cx| {
            let result = work.await;
            let _ = view.update(cx, |this, cx| {
                if this.voice.guild_id.as_ref() != Some(&guild) || this.voice.channel_id.as_ref() != Some(&channel) {
                    return;
                }
                let state = &mut this.voice.watch_together;
                if state.request != request {
                    return;
                }
                state.busy = false;
                state.syncing = false;
                if this.realtime.generation != generation {
                    // A reconnect can invalidate a callback while preserving the
                    // same room. Release the write lock, discard old commands
                    // and request the authoritative state for the new link.
                    state.queued.clear();
                    state.refresh_pending = false;
                    this.sync_watch_together(cx);
                    cx.notify();
                    return;
                }

                match result {
                    Ok(mut next) => {
                        state.revision = request;
                        let stale_owner = next.by.as_ref().is_some_and(|owner| {
                            state.departed_owner.as_ref() == Some(owner)
                                && !this.voice.snapshot.quality.contains_key(owner)
                        });
                        let active = next.active && next.video_id.as_deref().is_some_and(valid_id) && !stale_owner;
                        if active {
                            next.pos = next.pos.clamp(0, MAX_POSITION);
                            if !next.can_control {
                                state.queued.clear();
                                state.command_timer = None;
                                state.scrub = None;
                            }
                            if state.current.as_ref().is_none_or(|(previous, _)| {
                                previous.nonce != next.nonce
                                    || previous.video_id != next.video_id
                                    || previous.by != next.by
                            }) {
                                state.clear_player();
                            }
                            if state.participating && !state.wayland {
                                state.player.get_or_insert_with(crate::navigation::next_request_epoch);
                                if loading || !state.changing || !next.can_control {
                                    state.changing = false;
                                    state.input = None;
                                }
                                if loading {
                                    state.expanded = true;
                                }
                            }
                            state.current = Some((next, Instant::now()));
                        } else {
                            state.clear_player();
                            state.current = None;
                            if state.input.is_none() || (writing && !loading) {
                                state.leave();
                            } else if loading {
                                state.error = Some(crate::i18n::tr("watchSources.failed").into());
                            }
                        }
                    }
                    Err(error) => {
                        state.queued.clear();
                        if writing && error.status == Some(409) {
                            state.refresh_pending = true;
                        } else if matches!(error.status, Some(401 | 403 | 404)) {
                            state.current = None;
                            state.clear_player();
                            if state.input.is_none() {
                                state.leave();
                            }
                            crate::video::hide_watch_media();
                        }
                        if writing || state.input.is_some() {
                            let failed = crate::i18n::tr("watchSources.failed");
                            state.error = Some(failed.into());
                            if writing && state.input.is_none() {
                                this.toast(crate::auth::ToastKind::Error, failed, "", cx);
                            }
                        }
                    }
                }
                let watch = &mut this.voice.watch_together;
                if let Some(control) = watch
                    .command_timer
                    .is_none()
                    .then(|| watch.queued.pop_front())
                    .flatten()
                {
                    this.watch_control(control, cx);
                } else if std::mem::take(&mut watch.refresh_pending) {
                    this.sync_watch_together(cx);
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    fn watch_can_start(&self) -> bool {
        self.voice.watch_together.current.as_ref().is_none_or(|(session, _)| {
            session.can_control
                || session.by.as_ref().is_none_or(|owner| {
                    !self.voice.snapshot.quality.contains_key(owner) && self.me_id().as_ref() != Some(owner)
                })
        })
    }

    fn watch_start(&mut self, cx: &mut Context<Self>) {
        if !self.watch_participating()
            || !self.watch_can_start()
            || self.voice.watch_together.wayland
            || self.voice.watch_together.busy
        {
            return;
        }
        let Some(input) = self.voice.watch_together.input.as_ref() else {
            return;
        };
        let Some((id, start)) = parse_youtube(input.read(cx).text()) else {
            return;
        };
        self.watch_request(
            Some(WatchActionVariant {
                action: "load".into(),
                video_id: Some(id),
                pos: Some(start),
                ..Default::default()
            }),
            cx,
        );
    }

    fn watch_control(&mut self, control: Control, cx: &mut Context<Self>) {
        let watch = &mut self.voice.watch_together;
        let Some((session, _)) = &watch.current else { return };
        if !watch.participating || !session.can_control || session.nonce.is_none() {
            return;
        }
        if watch.busy || watch.command_timer.is_some() {
            control.enqueue(&mut watch.queued);
            return;
        }
        if let Some(delay) = watch
            .next_command
            .and_then(|at| at.checked_duration_since(Instant::now()))
        {
            // Keep responses immediate, but wait before sending another command
            // on a low-latency connection. A new session retires this timer.
            let token = crate::navigation::next_request_epoch();
            watch.command_timer = Some(token);
            watch.queued.push_front(control);
            cx.spawn(async move |view, cx| {
                cx.background_executor().timer(delay).await;
                let _ = view.update(cx, |this, cx| {
                    let watch = &mut this.voice.watch_together;
                    if watch.command_timer != Some(token) {
                        return;
                    }
                    watch.command_timer = None;
                    if let Some(next) = watch.queued.pop_front() {
                        this.watch_control(next, cx);
                    }
                });
            })
            .detach();
            return;
        }
        let nonce = session.nonce;
        let action = match control.apply(watch.position(), session.playing, watch.duration) {
            None => WatchActionVariant {
                action: "stop".into(),
                nonce,
                ..Default::default()
            },
            Some((pos, playing, seek)) => WatchActionVariant {
                action: "state".into(),
                nonce,
                pos: Some(pos),
                playing: Some(playing),
                seek: Some(seek),
                ..Default::default()
            },
        };
        self.watch_request(Some(action), cx);
    }

    /// Called from the room's existing clock and on UI renders. Do not hold
    /// the player mutex while dispatching a network action or a LiveKit packet.
    pub(super) fn pump_watch_progress(&mut self, cx: &mut Context<Self>) {
        let state = &mut self.voice.watch_together;
        if !state.participating || state.input.is_some() || state.wayland {
            return;
        }
        let Some(key) = state.player else { return };
        let mut progress = PLAYER
            .lock()
            .unwrap_or_else(|lock| lock.into_inner())
            .as_mut()
            .filter(|view| view.key == key)
            .and_then(|view| view.progress.take())
            .filter(|progress| progress.epoch == state.revision);
        let Some((current, at)) = &mut state.current else {
            return;
        };
        if let Some(info) = &mut progress {
            if info.duration > 0 {
                state.duration = info.duration;
            }
            if let Some(playing) = info.change {
                if current.can_control {
                    self.watch_control(
                        Control::Native {
                            playing,
                            pos: info.time,
                            seek: info.seek,
                        },
                        cx,
                    );
                    return;
                }
            }
            if !state.busy && current.by.as_deref() == Some(self.voice.snapshot.identity.as_str()) {
                current.pos = info.time;
                *at = Instant::now();
            }
        }
        if current.by.as_deref() != Some(self.voice.snapshot.identity.as_str())
            || state.busy
            || state.last_tick.is_some_and(|at| at.elapsed() < Duration::from_secs(4))
        {
            return;
        }
        let (Some(engine), Some(nonce)) = (self.voice.engine.as_ref(), current.nonce) else {
            return;
        };
        let playing = current.playing;
        state.last_tick = Some(Instant::now());
        engine.send(super::engine::Command::WatchTick {
            nonce,
            playing,
            pos: state.position(),
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[gpui::test]
    fn passive_sync_does_not_opt_in_and_ticks_require_the_current_owner(cx: &mut gpui::TestAppContext) {
        let view = cx.new(|cx| HomeView::create(cx, false));
        view.update(cx, |home, cx| {
            home.voice.watch_together.current = Some((
                WatchSnapshot {
                    active: true,
                    video_id: Some("sample12345".into()),
                    by: Some("2".into()),
                    nonce: Some(42),
                    ..Default::default()
                },
                Instant::now(),
            ));
            let mut tick = Tick {
                nonce: Some(42),
                sender: "3".into(),
                seq: 1,
                playing: false,
                pos: 71,
            };
            home.apply_watch_tick(&tick, cx);
            assert_eq!(home.voice.watch_together.position(), 0);
            tick.sender = "2".into();
            tick.nonce = Some(41);
            home.apply_watch_tick(&tick, cx);
            assert_eq!(home.voice.watch_together.position(), 0);
            tick.nonce = Some(42);
            home.apply_watch_tick(&tick, cx);
            assert_eq!(home.voice.watch_together.position(), 71);
            assert!(!home.watch_participating() && !home.watch_presence());
            assert!(home.voice.watch_together.player.is_none());
            home.voice.watch_together.participating = true;
            assert!(home.watch_presence());
            home.voice.watch_together.wayland = true;
            assert!(!home.watch_presence());
        });
    }

    #[test]
    fn youtube_urls_only_accept_supported_hosts_and_ids() {
        assert_eq!(
            parse_youtube("youtu.be/dQw4w9WgXcQ?t=1m30s"),
            Some(("dQw4w9WgXcQ".into(), 90)),
        );
        assert_eq!(
            parse_youtube("https://m.youtube.com/shorts/dQw4w9WgXcQ?start=90000"),
            Some(("dQw4w9WgXcQ".into(), 86_400)),
        );
        for url in [
            "https://youtube.com.example.org/watch?v=dQw4w9WgXcQ",
            "https://other.example@youtube.com/watch?v=dQw4w9WgXcQ",
            "https://youtu.be/not-a-video-id",
            "https://www.twitch.tv/example",
            "radio:demo",
        ] {
            assert!(parse_youtube(url).is_none(), "{url}");
        }
    }
}
