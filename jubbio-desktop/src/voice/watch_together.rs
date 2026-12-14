use crate::{
    home::HomeView,
    input::{Edited, Submit, TextInput},
    rest::voice::{self, WatchActionVariant, WatchSnapshot},
    theme::Theme,
    ui::{Btn, BtnKind, Dialog},
};
use gpui::{div, prelude::*, px, AnyElement, Context, Entity};
use std::{sync::Mutex, time::Instant};

pub(super) const ENABLED: bool = false;
pub(super) fn enabled_in(guild: &str, social: bool) -> bool {
    !guild.starts_with("dm-call-")
        && ((ENABLED && (cfg!(debug_assertions) || guild == PILOT_GUILD)) || (social && guild == PILOT_GUILD))
}
pub(super) const TOPIC: &str = "jubbio.watch.v1";
const PILOT_GUILD: &str = "568556917736087552";
const MAX_POSITION: i64 = 172_799;

#[derive(Clone)]
pub(super) struct Tick {
    pub seq: u64,
    pub sender: String,
    pub playing: bool,
    pub pos: i64,
}

// The WebView only reads the data required for playback from its local protocol.
// Account credentials and room identifiers never enter the player document.
static PLAYER: Mutex<Option<(u64, serde_json::Value)>> = Mutex::new(None);

pub(crate) fn player_state(key: u64) -> serde_json::Value {
    PLAYER
        .lock()
        .unwrap_or_else(|lock| lock.into_inner())
        .as_ref()
        .filter(|(id, _)| *id == key)
        .map_or(serde_json::Value::Null, |(_, state)| state.clone())
}

#[derive(Default)]
pub(super) struct WatchTogether {
    input: Option<Entity<TextInput>>,
    current: Option<(WatchSnapshot, Instant)>,
    departed_owner: Option<String>,
    hidden: bool,
    expanded: bool,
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
        let key = self.player.take();
        let mut player = PLAYER.lock().unwrap_or_else(|lock| lock.into_inner());
        if player.as_ref().is_some_and(|(id, _)| Some(*id) == key) {
            *player = None;
        }
    }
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
            query("t").or_else(|| query("start")).as_deref().map_or(0, parse_time),
        )
    })
}

impl HomeView {
    pub(super) fn close_watch_if_owner_left(
        &mut self, participants: &std::collections::BTreeMap<String, super::engine::Quality>,
        cx: &mut Context<Self>,
    ) {
        let state = &self.voice.watch_together;
        let departed = state.current.as_ref().and_then(|(session, _)| session.by.as_ref())
            .filter(|owner| self.voice.snapshot.quality.contains_key(*owner)
                && !participants.contains_key(*owner)).cloned();
        if let Some(owner) = departed {
            let state = &mut self.voice.watch_together;
            state.departed_owner = Some(owner);
            state.clear_player();
            state.current = None;
            state.expanded = false;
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
        if state.busy || current.by.as_deref() != Some(tick.sender.as_str()) {
            return;
        }
        current.playing = tick.playing;
        current.pos = tick.pos;
        *at = Instant::now();
        state.revision = crate::navigation::next_request_epoch();
        cx.notify();
    }

    pub(crate) fn voice_watch_available(&self) -> bool {
        self.voice.status == super::VoiceStatus::Joined
            && self.voice.guild_id.as_deref().is_some_and(|guild| enabled_in(guild, self.voice.social.is_some()))
    }

    pub(super) fn watch_dialog_open(&self) -> bool {
        self.voice.watch_together.input.is_some()
    }

    pub(crate) fn open_watch_together(&mut self, window: &mut gpui::Window, cx: &mut Context<Self>) {
        if !self.voice_watch_available() {
            return;
        }
        let input = cx.new(|cx| TextInput::new("https://www.youtube.com/watch?v=…", false, cx));
        input.read(cx).focus(window);
        cx.subscribe(&input, |this, _, _: &Edited, cx| {
            this.voice.watch_together.error = None;
            cx.notify();
        })
        .detach();
        cx.subscribe(&input, |this, _, _: &Submit, cx| this.watch_start(cx))
            .detach();
        self.voice.watch_together.input = Some(input);
        self.sync_watch_together(cx);
        cx.notify();
    }

    pub(super) fn sync_watch_together(&mut self, cx: &mut Context<Self>) {
        self.watch_request(None, cx);
    }

    fn watch_request(&mut self, action: Option<WatchActionVariant>, cx: &mut Context<Self>) {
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
                if this.realtime.generation != generation
                    || this.voice.guild_id.as_ref() != Some(&guild)
                    || this.voice.channel_id.as_ref() != Some(&channel)
                {
                    return;
                }
                let state = &mut this.voice.watch_together;
                if state.request != request {
                    return;
                }
                state.busy = false;
                state.syncing = false;
                match result {
                    Ok(next) => {
                        state.revision = request;
                        let stale_owner = next.by.as_ref().is_some_and(|owner| {
                            state.departed_owner.as_ref() == Some(owner)
                                && !this.voice.snapshot.quality.contains_key(owner)
                        });
                        let active = next.active && next.video_id.as_deref().is_some_and(valid_id) && !stale_owner;
                        if active {
                            if state.current.as_ref().is_none_or(|(previous, _)| {
                                previous.nonce != next.nonce || previous.video_id != next.video_id
                            }) {
                                state.clear_player();
                                state.hidden = false;
                                state.player = Some(crate::navigation::next_request_epoch());
                            }
                            state.current = Some((next, Instant::now()));
                        } else {
                            state.clear_player();
                            state.current = None;
                            state.expanded = false;
                        }
                        if writing {
                            state.input = None;
                        }
                    }
                    Err(error) if writing => {
                        state.error = Some(error.message.clone());
                        this.toast(crate::auth::ToastKind::Error, &error.message, "", cx);
                    }
                    Err(_) => {}
                }
                if std::mem::take(&mut this.voice.watch_together.refresh_pending) {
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
        if !self.watch_can_start() {
            return;
        }
        let Some(input) = self.voice.watch_together.input.as_ref() else {
            return;
        };
        let Some((id, pos)) = parse_youtube(input.read(cx).text()) else {
            return;
        };
        self.watch_request(
            Some(WatchActionVariant {
                action: "load".into(),
                video_id: Some(id),
                pos: Some(pos),
                ..Default::default()
            }),
            cx,
        );
    }

    fn watch_control(&mut self, seek: Option<i64>, stop: bool, cx: &mut Context<Self>) {
        let Some((session, at)) = &self.voice.watch_together.current else {
            return;
        };
        if !session.can_control {
            return;
        }
        let position = session.pos.saturating_add(if session.playing {
            at.elapsed().as_secs() as i64
        } else {
            0
        });
        let action = if stop {
            WatchActionVariant {
                action: "stop".into(),
                ..Default::default()
            }
        } else {
            WatchActionVariant {
                action: "state".into(),
                pos: Some(position.saturating_add(seek.unwrap_or_default()).clamp(0, MAX_POSITION)),
                playing: Some(if seek.is_some() {
                    session.playing
                } else {
                    !session.playing
                }),
                seek: Some(seek.is_some()),
                ..Default::default()
            }
        };
        self.watch_request(Some(action), cx);
    }

    pub(super) fn watch_together_dialog(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        if !self.voice_watch_available() {
            return None;
        }
        let state = &self.voice.watch_together;
        let input = state.input.as_ref()?;
        let can_start = self.watch_can_start();
        let valid = can_start && parse_youtube(input.read(cx).text()).is_some();
        let controller = state.current.as_ref().and_then(|(session, _)| session.by_name.as_deref())
            .filter(|name| !name.is_empty()).unwrap_or(crate::i18n::tr("watchTogether.someoneElse"));
        let can_control = state.current.as_ref().is_some_and(|(session, _)| session.can_control);
        let view = cx.entity();
        Some(Dialog::new("watch-together").max_width(448.0)
            .on_dismiss(move |_, cx| view.update(cx, |this, cx| {
                if !this.voice.watch_together.busy {
                    this.voice.watch_together.input = None;
                    cx.notify();
                }
            }))
            .child(div().p(px(16.0)).flex().flex_col().gap(px(12.0))
                .child(div().text_size(px(18.0)).child(crate::i18n::tr("watchTogether.title")))
                .child(div().text_size(px(13.0)).text_color(Theme::text_secondary())
                    .child(crate::i18n::tr("watchTogether.pasteHint")))
                .children((!can_start).then(|| div().text_size(px(13.0)).text_color(Theme::text_secondary())
                    .child(crate::i18n::format("watchTogether.busy", &[("name", controller)]))))
                .children(can_start.then(|| input.clone()))
                .children(state.error.clone().map(|error| div().text_color(Theme::danger()).child(error)))
                .child(div().flex().flex_wrap().justify_end().gap(px(8.0))
                    .children((state.hidden && state.current.is_some()).then(|| {
                        Btn::new("watch-restore", crate::i18n::tr("watchTogether.restore")).kind(BtnKind::Secondary)
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.voice.watch_together.hidden = false;
                                this.voice.watch_together.input = None;
                                cx.notify();
                            }))
                    }))
                    .children(can_control.then(|| {
                        Btn::new("watch-dialog-stop", crate::i18n::tr("watchTogether.stopForAll")).kind(BtnKind::Secondary)
                            .disabled(state.busy)
                            .on_click(cx.listener(|this, _, _, cx| this.watch_control(None, true, cx)))
                    }))
                    .child(Btn::new("watch-start", if state.current.is_some() { crate::i18n::tr("watchTogether.changeVideo") } else { crate::i18n::tr("dashboard.focus.start") })
                        .disabled(!valid || state.busy).loading(state.busy)
                        .on_click(cx.listener(|this, _, _, cx| this.watch_start(cx))))))
            .into_any_element())
    }

    pub(crate) fn watch_together_visible(&self) -> bool {
        let state = &self.voice.watch_together;
        self.voice_watch_available()
            && !state.hidden
            && state.input.is_none()
            && state.current.is_some()
            && self.native_surface_clear()
    }

    pub(crate) fn watch_together_player(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let state = &self.voice.watch_together;
        if !self.watch_together_visible() {
            return None;
        }
        let (session, at) = state.current.as_ref()?;
        let id = session.video_id.as_deref()?;
        let key = state.player?;
        let position = session.pos.saturating_add(if session.playing {
            at.elapsed().as_secs() as i64
        } else {
            0
        });
        *PLAYER.lock().unwrap_or_else(|lock| lock.into_inner()) = Some((
            key,
            serde_json::json!({
                "id": id, "pos": position.clamp(0, MAX_POSITION), "playing": session.playing,
                "epoch": state.revision,
            }),
        ));
        let source = format!("chat-watch:{key}");
        let button = |id, label| Btn::new(id, label).kind(BtnKind::Secondary).disabled(state.busy);
        let height = if state.expanded { 300.0 } else { 180.0 };
        Some(
            div()
                .id("watch-player")
                .absolute()
                .top(px(56.0))
                .right(px(16.0))
                .w(px(if state.expanded { 550.0 } else { 344.0 }))
                .max_w(gpui::relative(0.9))
                .rounded(px(12.0))
                .overflow_hidden()
                .bg(Theme::surface_raised())
                .shadow_lg()
                .child(crate::video::watch_media_overlay())
                .child(
                    div().relative().w_full().h(px(height)).child(
                        gpui::canvas(
                            |_, _, _| (),
                            move |bounds, _, window, cx| {
                        crate::video::place_watch_media(window, cx, &source, bounds);
                            },
                        )
                        .absolute()
                        .inset_0(),
                    ),
                )
                .child(
                    div()
                        .p(px(8.0))
                        .flex()
                        .flex_wrap()
                        .gap(px(4.0))
                        .when(session.can_control, |row| {
                            row.child(
                                button("watch-back", "−10 sn")
                                    .on_click(cx.listener(|this, _, _, cx| this.watch_control(Some(-10), false, cx))),
                            )
                            .child(
                                button("watch-toggle", if session.playing { "Duraklat" } else { "Oynat" })
                                    .on_click(cx.listener(|this, _, _, cx| this.watch_control(None, false, cx))),
                            )
                            .child(
                                button("watch-forward", "+10 sn")
                                    .on_click(cx.listener(|this, _, _, cx| this.watch_control(Some(10), false, cx))),
                            )
                            .child(
                                button("watch-stop", crate::i18n::tr("watchTogether.stopForAll"))
                                    .on_click(cx.listener(|this, _, _, cx| this.watch_control(None, true, cx))),
                            )
                        })
                        .child(
                            button("watch-expand", if state.expanded { crate::i18n::tr("dm.shrink") } else { crate::i18n::tr("dm.expand") }).on_click(
                                cx.listener(|this, _, _, cx| {
                                    this.voice.watch_together.expanded = !this.voice.watch_together.expanded;
                                    cx.notify();
                                }),
                            ),
                        )
                        .child(button("watch-hide", "Gizle").on_click(cx.listener(|this, _, _, cx| {
                            this.voice.watch_together.hidden = true;
                            cx.notify();
                        }))),
                )
                .into_any_element(),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
        ] {
            assert!(parse_youtube(url).is_none(), "{url}");
        }
    }
}
