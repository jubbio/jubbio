//! A local web renderer attached to a single native voice session. The view gets
//! presentation state and a narrow message interface, never the login or room token.
mod host;
mod i420;
#[cfg(all(test, windows))]
pub(crate) mod probe;
#[cfg(windows)]
pub(crate) mod projection;
#[cfg(windows)]
pub(crate) use host::project;
pub(crate) use host::screen_ready;
mod requests;

pub(crate) use host::builder;

use super::engine;
use crate::{home::HomeView, video::app_host};
use base64::{engine::general_purpose::STANDARD, Engine as _};
use gpui::{Context, RenderImage};
use serde_json::{json, Value};
use std::{
    sync::{
        atomic::{AtomicU64, Ordering},
        Arc, Mutex,
    },
    time::Duration,
};

static NEXT: AtomicU64 = AtomicU64::new(1 << 63);

pub(super) fn valid_packet(topic: &str, len: usize) -> bool {
    let limit = match topic {
        "jubbio.social-room.v1" => 1024,
        "jubbio.social-roomtype.v1" | "jubbio.social-tables.v1" => 128,
        "jubbio.social-pomodoro.v1" => 256,
        "jubbio.talent.v1" => 14_500,
        _ => return false,
    };
    (1..=limit).contains(&len)
}

#[derive(Clone)]
pub(super) struct PacketSink(async_channel::Sender<Value>);

impl PacketSink {
    pub(super) fn receive(&self, id: &str, topic: &str, bytes: &[u8]) {
        let _ = self
            .0
            .try_send(json!({"type":"packet","id":id,"topic":topic,"bytes":STANDARD.encode(bytes)}));
    }
}

struct Bridge {
    id: u64,
    messages: async_channel::Sender<Value>,
    screen: Mutex<Option<(String, Arc<RenderImage>)>>,
    #[cfg(unix)]
    frame_pump: Mutex<Option<std::thread::Thread>>,
    #[cfg(windows)]
    pending: std::sync::atomic::AtomicBool,
    #[cfg(windows)]
    streaming: std::sync::atomic::AtomicBool,
    state: Mutex<(Value, bool)>,
}

pub(crate) struct Session {
    bridge: Arc<Bridge>,
    sink: PacketSink,
    _tasks: [gpui::Task<()>; 2],
    startup: Option<gpui::Task<()>>,
    pub(super) hud_visible: bool,
    pub(super) room_owns_escape: bool,
    pub(super) bar_hovered: bool,
    watching: String,
    pub(super) together: bool,
    pub(super) scene_screen: bool,
    pub(super) fullscreen: bool,
}

impl Drop for Session {
    fn drop(&mut self) {
        host::unregister(self.bridge.id);
        app_host::close();
    }
}

impl Session {
    pub(super) fn loading(&self) -> bool {
        self.startup.is_some()
    }

    pub(super) fn sink(&self) -> PacketSink {
        self.sink.clone()
    }

    pub(super) fn update(&mut self, state: Value, snapshot: &engine::Snapshot) -> u64 {
        let screen = snapshot
            .videos
            .values()
            .find(|v| v.screen && v.identity == self.watching);
        let mut slot = self.bridge.screen.lock().unwrap();
        let selected = screen.map(|v| (v.identity.clone(), v.image.clone()));
        let changed = slot.as_ref().map(|(_, image)| image.id) != selected.as_ref().map(|(_, image)| image.id);
        *slot = selected;
        drop(slot);
        if changed { screen_ready(); }
        let mut current = self.bridge.state.lock().unwrap();
        if current.0 != state {
            current.0 = state;
            if current.1 {
                app_host::eval(self.bridge.id, format!("window.nativeRoom?.([{}])", current.0));
            }
        }
        self.bridge.id
    }
}

/// Use the same bundled art as the first React scene, even before WebView creation.
pub(super) fn preview_image(dm: bool) -> Option<Arc<gpui::Image>> {
    use std::sync::OnceLock;
    static LOUNGE: OnceLock<Arc<gpui::Image>> = OnceLock::new();
    static CINEMA: OnceLock<Arc<gpui::Image>> = OnceLock::new();
    let (cache, path) = if dm { (&CINEMA, "/rooms/cinema.webp") } else { (&LOUNGE, "/rooms/konak.webp") };
    let (_, bytes) = host::asset(path)?;
    Some(cache.get_or_init(|| Arc::new(gpui::Image::from_bytes(gpui::ImageFormat::Webp, bytes.to_vec()))).clone())
}

// The click belongs to GPUI, so a newly created web page has no user gesture
// to start audio. Queue the web sounds on the same worker as the other voice cues.
pub(super) fn transition_sound(entering: bool) -> Option<&'static [u8]> {
    let path = if entering { "/sounds/social_enter.wav" } else { "/sounds/social_exit.wav" };
    host::asset(path).map(|(_, bytes)| bytes)
}

impl HomeView {
    pub(super) fn voice_bar_menu_open(&self) -> bool {
        use crate::menus::Owner;
        self.open_menu.as_ref().is_some_and(|menu| matches!(menu.owner,
            Owner::VoiceQuick | Owner::VoiceView | Owner::VoiceCamera | Owner::VoiceStream | Owner::VoiceLeave
        ))
    }

    pub(crate) fn social_toggle_label(&self) -> &'static str {
        crate::i18n::tr(if self.voice.social.is_some() { "socialRoom.switchClassic" } else { "socialRoom.enterRoom" })
    }

    pub(crate) fn close_social(&mut self, cx: &mut Context<Self>) {
        if self.voice.social.take().is_some() {
            self.clear_dm_social(true, cx);
            if self.voice_bar_menu_open() {
                self.open_menu = None;
            }
            self.voice.panel.fullscreen = false;
            if let Some(engine) = &self.voice.engine {
                engine.send(engine::Command::Social(None));
            }
        }
    }

    fn exit_social_view(&mut self, cx: &mut Context<Self>) {
        self.close_social(cx);
        if let Some(bytes) = transition_sound(false) {
            super::sfx::play_voice_effect(bytes);
        }
        self.voice_panel_touch(cx);
        cx.notify();
    }

    pub(crate) fn toggle_social(&mut self, _window: &mut gpui::Window, cx: &mut Context<Self>) {
        if self.voice.social.is_some() {
            self.exit_social_view(cx);
            return;
        }
        if self.voice.status != super::VoiceStatus::Joined || self.voice.channel_id.is_none() || self.voice.guild_id.is_none() {
            return;
        }
        if !self.dm_social_authorized() {
            self.start_dm_social(cx);
            return;
        }
        // The sidebar action also works while browsing a different guild or DM.
        if !self.voice_room_on_screen() {
            self.open_voice_media(cx);
        }
        // Change only the room's content. The current chat and fullscreen
        // layout are independent choices, just like VoicePanel on the web.
        if let Some(bytes) = transition_sound(true) {
            super::sfx::play_voice_effect(bytes);
        }
        self.open_social_view(cx);
    }

    pub(super) fn open_social_view(&mut self, cx: &mut Context<Self>) {
        if !self.dm_social_authorized() {
            return;
        }
        self.voice_view_opened(cx);
        let id = NEXT.fetch_add(1, Ordering::Relaxed);
        let (messages, rx) = async_channel::bounded(128);
        let (tx, packets) = async_channel::bounded::<Value>(512);
        let bridge = Arc::new(Bridge {
            id,
            messages,
            screen: Mutex::new(None),
            #[cfg(unix)]
            frame_pump: Mutex::new(None),
            #[cfg(windows)]
            pending: std::sync::atomic::AtomicBool::new(false),
            #[cfg(windows)]
            streaming: std::sync::atomic::AtomicBool::new(false),
            state: Mutex::new((Value::Null, false)),
        });
        host::register(&bridge);
        let actions = cx.spawn(async move |this, cx| {
            while let Ok(message) = rx.recv().await {
                if this.update(cx, |this, cx| this.social_action(id, message, cx)).is_err() {
                    break;
                }
            }
        });
        // Coalesce a burst from a full room into one script evaluation. Motion
        // never invalidates the GPUI tree and the queue cannot grow indefinitely.
        let delivery = cx.spawn(async move |_, cx| {
            while let Ok(first) = packets.recv().await {
                cx.background_executor().timer(Duration::from_millis(5)).await;
                let mut batch = vec![first];
                while batch.len() < 128 {
                    let Ok(next) = packets.try_recv() else { break };
                    batch.push(next);
                }
                app_host::eval(id, format!("window.nativeRoom?.({})", Value::Array(batch)));
            }
        });
        let sink = PacketSink(tx);
        if let Some(engine) = &self.voice.engine {
            engine.send(engine::Command::Social(Some(sink.clone())));
        }
        // A missing runtime or a failed script must not strand the user behind
        // the startup cover. Dropping the session cancels this timer too.
        let startup = cx.spawn(async move |this, cx| {
            cx.background_executor().timer(Duration::from_secs(15)).await;
            let _ = this.update(cx, |this, cx| {
                if this.voice.social.as_ref().is_some_and(|session| session.bridge.id == id && session.loading()) {
                    crate::diagnostics::record("social: no room viewport presented within 15s, returning to classic voice");
                    this.close_social(cx);
                    this.voice_panel_touch(cx);
                    this.toast(crate::auth::ToastKind::Error, crate::i18n::tr("socialRoom.sceneFailed"), "", cx);
                    cx.notify();
                }
            });
        });
        self.voice.social = Some(Session {
            bridge,
            sink,
            _tasks: [actions, delivery],
            startup: Some(startup),
            hud_visible: false,
            room_owns_escape: false,
            bar_hovered: false,
            watching: String::new(),
            together: false,
            scene_screen: false,
            fullscreen: false,
        });
        if self.voice_watch_available() {
            self.sync_watch_together(cx);
        }
        cx.notify();
    }

    fn social_action(&mut self, id: u64, message: Value, cx: &mut Context<Self>) {
        let Some(view) = self.voice.social.as_mut().filter(|v| v.bridge.id == id) else {
            return;
        };
        match message["type"].as_str().unwrap_or_default() {
            "outside" => {
                if !self.voice_bar_menu_open() { return; }
                self.open_menu = None;
            }
            "controls" => {
                view.hud_visible = message["mode"] == "visible";
                view.room_owns_escape = message["mode"] == "hidden";
                if message["mode"] == "hidden" {
                    view.bar_hovered = false;
                    if self.voice_bar_menu_open() {
                        self.open_menu = None;
                    }
                }
            }
            "presented" => {
                view.startup = None;
                #[cfg(debug_assertions)]
                if crate::bench::requested().is_some() {
                    eprintln!("Social WebView presented, startup cover released");
                }
            }
            "classic" => self.exit_social_view(cx),
            "leave" => self.leave_voice(cx),
            "chat" => self.voice.panel.chat_open = message["open"] == true,
            "fullscreen" => view.fullscreen = true,
            "together" => view.together = true,
            "watchScene" => view.scene_screen = message["mounted"] == true,
            "watchScreenError" => self.watch_screen_error(message["key"].as_u64(), cx),
            "watchProgress" => {
                self.watch_screen_progress(&message);
                return;
            }
            "tasks" => {
                self.close_social(cx);
                self.open_tasks_by_user(cx);
            }
            "publish" => {
                if let (Some(engine), Some(packet)) = (&self.voice.engine, packet(&message)) {
                    engine.send(engine::Command::SocialData(packet));
                }
                return;
            }
            "mix" => {
                if let (Some(engine), Some(values)) = (&self.voice.engine, message["gains"].as_object()) {
                    let gains = values
                        .iter()
                        .filter_map(|(peer, gain)| {
                            self.voice
                                .snapshot
                                .mics
                                .contains_key(peer)
                                .then_some((peer.clone(), gain.as_f64()?.clamp(0., 1.) as f32))
                        })
                        .collect();
                    engine.send(engine::Command::SocialMix(gains));
                }
                return;
            }
            "watch" => {
                let Some(who) = message["identity"].as_str() else {
                    return;
                };
                if !who.is_empty() && !self.voice.snapshot.media.contains(&(who.to_string(), true)) {
                    return;
                }
                view.watching = who.to_owned();
                let remote = !who.is_empty() && who != self.voice.snapshot.identity;
                self.voice_set_watch(remote.then(|| who.to_owned()).into_iter().collect(), cx);
            }
            "request" => {
                self.social_request(id, message, cx);
                return;
            }
            _ => return,
        }
        cx.notify();
    }
}

fn packet(message: &Value) -> Option<livekit::DataPacket> {
    let topic = message["topic"].as_str()?;
    let payload = STANDARD.decode(message["bytes"].as_str()?).ok()?;
    if !valid_packet(topic, payload.len()) {
        return None;
    }
    let to = message["to"].as_array()?;
    if to.len() > 256 {
        return None;
    }
    let mut destinations = Vec::with_capacity(to.len());
    for item in to {
        let id = item.as_str()?;
        if id.is_empty() || id.len() > 128 {
            return None;
        }
        destinations.push(id.to_owned().into());
    }
    Some(livekit::DataPacket {
        topic: Some(topic.to_owned()),
        payload,
        destination_identities: destinations,
        reliable: message["reliable"].as_bool()?,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn social_packets_preserve_binary_payload_and_recipients() {
        let mut msg = json!({"topic":"jubbio.social-room.v1","bytes":"AP8B","to":["456"],"reliable":false});
        let data = packet(&msg).unwrap();
        assert_eq!(data.payload, [0, 255, 1]);
        assert_eq!(data.destination_identities[0].as_str(), "456");
        assert!(!data.reliable);
        msg["topic"] = json!("jubbio.unknown");
        assert!(packet(&msg).is_none());
        assert!(!valid_packet("jubbio.social-roomtype.v1", 129));
        assert!(!valid_packet("jubbio.social-room.v1", 1025));
        assert!(valid_packet("jubbio.talent.v1", 14_500));
        assert!(!valid_packet("jubbio.talent.v1", 14_501));
    }
}
