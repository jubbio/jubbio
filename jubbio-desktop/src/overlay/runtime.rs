//! The overlay at run time: which window is open (none, the passive one over the game, or the interactive one the shortcut
//! opens), what decides it, and the shortcut.
use super::positions::Positions;
use super::prefs::{hook_combo, Prefs};
use super::view::OverlayView;
use crate::home::HomeView;
use crate::voice::VoiceStatus;
use gpui::AppContext as _;
use gpui::{Context, WindowBackgroundAppearance, WindowBounds, WindowHandle, WindowKind, WindowOptions};
use std::time::Duration;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Mode {
    #[default]
    Hidden,
    /// Click-through participants over a game or the fullscreen social room.
    Passive,
    /// Opened by the shortcut: the widgets can be moved and the controls used.
    Interactive,
}

/// One message of the chat widget (`OverlayChatMessage`).
#[derive(Clone)]
pub struct ChatMessage {
    pub id: String,
    pub name: String,
    pub avatar: Option<String>,
    pub color: Option<u32>,
    pub content: String,
    /// `(file name, url, is an image)`
    pub attachments: Vec<(String, String, bool)>,
    pub at: std::time::Instant,
    /// The message as the application's own message row draws it (`HomeView::message_row`).
    pub message: Option<crate::app_api::Message>,
}

/// `CHAT_MAX_VISIBLE` and `CHAT_FADE_TIMEOUT` of `overlay-passive-renderer.js`.
pub const CHAT_MAX_VISIBLE: usize = 30;
pub const CHAT_FADE: Duration = Duration::from_secs(15);

pub struct State {
    pub(super) writes: std::sync::Arc<futures_util::lock::Mutex<()>>,
    pub(crate) direct: super::direct_messages::Alerts,
    pub chat_messages: std::collections::VecDeque<ChatMessage>,
    chat_lease: Option<((String, String), crate::gateway::SubscriptionLease)>,
    /// The server card of the interactive overlay and its composer.
    /// The id of the server whose page shows in the card.
    pub card: Option<String>,
    pub prefs: Prefs,
    pub positions: Positions,
    pub mode: Mode,
    /// Set by the shortcut, cleared by the shortcut, the close button and Escape.
    pub interactive: bool,
    pub main_active: bool,
    social_fullscreen: bool,
    /// The main window's native handle (Windows): the tick compares it with the window that has the system focus.
    #[cfg_attr(not(windows), allow(dead_code))]
    pub(crate) main_hwnd: Option<usize>,
    pub(super) window: Option<WindowHandle<OverlayView>>,
    pub(super) opening: bool,
    timer: Option<gpui::Task<()>>,
    #[cfg(target_os = "macos")]
    shortcut_monitor: Option<super::mac::ShortcutMonitor>,
}

impl Default for State {
    fn default() -> Self {
        Self { writes: Default::default(), direct: Default::default(), chat_messages: Default::default(), chat_lease: None, card: None, prefs: Prefs::default(), positions: Positions::default(), mode: Mode::Hidden, interactive: false, main_active: true, social_fullscreen: false, main_hwnd: None, window: None, opening: false, timer: None,
            #[cfg(target_os = "macos")]
            shortcut_monitor: None,
        }
    }
}

/// While focused, only a fullscreen social room needs the participant widget.
/// Passive chat remains exclusive to other applications.
fn wanted(prefs: &Prefs, interactive: bool, main_active: bool, social_fullscreen: bool, has_participants: bool, has_chat: bool) -> Mode {
    if !prefs.enabled {
        Mode::Hidden
    } else if interactive {
        Mode::Interactive
    } else if (has_participants && (!main_active || social_fullscreen)) || (has_chat && !main_active) {
        Mode::Passive
    } else {
        Mode::Hidden
    }
}

impl HomeView {
    #[cfg(target_os = "macos")]
    pub(crate) fn overlay_install_shortcut_monitor(&mut self, window: &gpui::Window, cx: &mut Context<Self>) {
        self.overlay.shortcut_monitor = super::mac::ShortcutMonitor::install(window.to_async(cx), cx.weak_entity());
    }

    /// Reads the saved preference and positions after sign-in.
    pub(crate) fn overlay_load(&mut self, cx: &mut Context<Self>) {
        self.overlay.positions = super::positions::load();
        self.overlay_prefs_changed(cx);
    }

    pub(crate) fn overlay_prefs_changed(&mut self, cx: &mut Context<Self>) {
        if let Some(data) = self.data() {
            self.overlay.prefs = Prefs::from_settings(&data.me.settings);
        }
        if !self.overlay.prefs.enabled {
            self.overlay.interactive = false;
        }
        self.sync_voice_hook(cx);
        self.overlay_chat_sync();
        self.overlay_apply(cx);
        // Poll focus and message expiry. Speaker changes notify the overlay via HomeView.
        if self.overlay.prefs.enabled && self.overlay.timer.is_none() {
            self.overlay.timer = Some(cx.spawn(async move |this, cx| loop {
                cx.background_executor().timer(Duration::from_millis(500)).await;
                if this.update(cx, |this, cx| {
                    // a message that faded off the widget has to be drawn away: nothing else notifies the overlay
                    if this.overlay_chat_tick() {
                        cx.notify();
                    }
                    this.overlay_apply(cx);
                }).is_err() {
                    break;
                }
            }));
        } else if !self.overlay.prefs.enabled {
            self.overlay.timer = None;
        }
    }

    pub(crate) fn overlay_positions_reset(&mut self, cx: &mut Context<Self>) {
        self.overlay.positions = Positions::default();
        cx.notify();
    }

    /// The overlay shortcut: opens or closes the interactive overlay (`showOverlay` / `hideOverlay`).
    pub(crate) fn overlay_toggle(&mut self, cx: &mut Context<Self>) {
        if !self.overlay.prefs.enabled || super::page::capture_active(self.settings.as_ref()) {
            return;
        }
        self.overlay.interactive = !self.overlay.interactive;
        if !self.overlay.interactive {
            self.overlay.card = None;
        }
        self.overlay_apply(cx);
    }

    pub(crate) fn overlay_close(&mut self, cx: &mut Context<Self>) {
        self.overlay.interactive = false;
        self.overlay.card = None;
        self.overlay_apply(cx);
    }

    pub(crate) fn overlay_main_active(&mut self, active: bool, cx: &mut Context<Self>) {
        // On Windows the next sample in overlay_apply resolves deactivation
        // against the owner. Keep focus during the gap between two HWNDs.
        if active || self.overlay.main_hwnd.is_none() {
            self.overlay.main_active = active;
        }
        self.overlay_apply(cx);
    }

    pub(crate) fn overlay_sync_social(&mut self, cx: &mut Context<Self>) {
        let fullscreen = self.voice.social.is_some() && self.voice.panel.fullscreen;
        if self.overlay.social_fullscreen != fullscreen {
            self.overlay.social_fullscreen = fullscreen;
            self.overlay_apply(cx);
        }
    }

    pub(super) fn overlay_app_active(&self) -> bool {
        #[cfg(all(unix, not(target_os = "macos")))]
        if crate::video::app_host::linux::active() {
            return true;
        }
        self.overlay.main_active
    }

    pub(crate) fn overlay_shortcut_combo(&self) -> Option<String> {
        self.overlay.prefs.enabled.then(|| hook_combo(&self.overlay.prefs.shortcut))
    }

    /// macOS always delivers window keystrokes, even without Input Monitoring for the global tap.
    #[cfg(target_os = "macos")]
    pub(super) fn overlay_local_shortcut(&mut self, code: Option<&str>, modifiers: gpui::Modifiers, repeated: bool, cx: &mut Context<Self>) -> bool {
        if crate::os::global_hook::keyboard_ready() || super::page::capture_active(self.settings.as_ref()) {
            return false;
        }
        let shortcut = self.overlay_shortcut_combo();
        let Some(combo) = crate::voice::prefs::parse_combo(shortcut.as_deref()) else { return false };
        if combo.mouse || code != Some(combo.key.as_str()) || combo.ctrl != modifiers.control
            || combo.meta != modifiers.platform || combo.shift != modifiers.shift || combo.alt != modifiers.alt
        {
            return false;
        }
        if !repeated { self.overlay_toggle(cx); }
        true
    }

    pub(crate) fn overlay_participants(&self) -> Vec<crate::voice::VoiceParticipant> {
        if !matches!(self.voice.status, VoiceStatus::Joined | VoiceStatus::Reconnecting) {
            return Vec::new();
        }
        let (Some(guild), Some(channel)) = (self.voice.guild_id.as_deref(), self.voice.channel_id.as_deref()) else {
            return Vec::new();
        };
        if guild.starts_with("dm-call-") && !self.overlay.social_fullscreen {
            return Vec::new();
        }
        let mut people = self.live_voice_participants(guild, channel, self.me_id().as_deref());
        for person in &mut people {
            person.speaking = person.speaking
                && !person.self_mute
                && !person.self_deaf
                && !self.stores.blocked_users.contains_key(&person.user_id);
        }
        people
    }

    pub(super) fn overlay_apply(&mut self, cx: &mut Context<Self>) {
        // Recheck on the existing timer as well as on activation. Owned popups
        // can lose focus to another program without a second GPUI event.
        #[cfg(windows)]
        if let Some(active) = self.overlay.main_hwnd.and_then(super::win::main_in_front) {
            if active != self.overlay.main_active {
                self.overlay.main_active = active;
                cx.notify();
            }
        }
        let active = self.overlay_app_active();
        let has_participants = (!active || self.overlay.social_fullscreen) && !self.overlay_participants().is_empty();
        if self.overlay_direct_refresh() { cx.notify(); }
        let has_chat = (self.overlay.prefs.chat.enabled && self.overlay.prefs.chat.channel_id.is_some())
            || self.overlay.direct.key().is_some();
        let mode = wanted(&self.overlay.prefs, self.overlay.interactive, active, self.overlay.social_fullscreen, has_participants, has_chat);
        if self.overlay.opening || (mode == self.overlay.mode && (mode == Mode::Hidden) == self.overlay.window.is_none()) {
            return;
        }
        if crate::gateway::event_logging() {
            eprintln!("OVERLAY: {:?} -> {mode:?} (interactive {}, main in front {}, fullscreen room {}, people {has_participants}, chat widget {has_chat}, window {})", self.overlay.mode, self.overlay.interactive, active, self.overlay.social_fullscreen, self.overlay.window.is_some());
        }
        self.overlay.mode = mode;
        let existing = self.overlay.window;
        // Every window operation runs after this update: opening a window draws it at once, and the overlay reads this view.
        if mode == Mode::Hidden {
            self.overlay.window = None;
            if let Some(window) = existing {
                cx.spawn(async move |_, cx| {
                    let _ = cx.update(|app| window.update(app, |_, window, _| window.remove_window()));
                })
                .detach();
            }
            return;
        }
        if existing.is_none() {
            self.overlay.opening = true;
        }
        let home = cx.entity();
        cx.spawn(async move |this, cx| {
            let window = match existing {
                Some(window) => window,
                None => {
                    let opened = cx.update(|app| {
                        let bounds = app.primary_display().map(|display| display.bounds());
                        app.open_window(
                            WindowOptions {
                                window_bounds: bounds.map(WindowBounds::Windowed),
                                titlebar: None,
                                focus: mode == Mode::Interactive,
                                show: true,
                                kind: WindowKind::PopUp,
                                is_movable: false,
                                is_resizable: false,
                                is_minimizable: false,
                                window_background: WindowBackgroundAppearance::Transparent,
                                ..Default::default()
                            },
                            move |_, app| app.new(|cx| OverlayView::new(home, cx)),
                        )
                    });
                    match opened.and_then(|inner| inner) {
                        Ok(window) => {
                            if crate::gateway::event_logging() {
                                eprintln!("OVERLAY: the window is open");
                            }
                            let _ = this.update(cx, |this, cx| {
                                this.overlay.window = Some(window);
                                this.overlay.opening = false;
                                // The room can exit fullscreen while the overlay is opening.
                                this.overlay_apply(cx);
                            });
                            window
                        }
                        Err(error) => {
                            crate::diagnostics::record(&format!("overlay: the window could not be opened: {error}"));
                            let _ = this.update(cx, |this, _| {
                                this.overlay.mode = Mode::Hidden;
                                this.overlay.opening = false;
                            });
                            return;
                        }
                    }
                }
            };
            #[cfg(windows)]
            {
                let passive = this.read_with(cx, |this, _| this.overlay.mode == Mode::Passive).unwrap_or(true);
                let _ = cx.update(|app| {
                    window.update(app, |_, window, _| {
                        if let Some(hwnd) = super::win::hwnd_of(window) {
                            super::win::style(hwnd, passive);
                        }
                    })
                });
            }
            #[cfg(not(windows))]
            {
                let passive = this.read_with(cx, |this, _| this.overlay.mode == Mode::Passive).unwrap_or(true);
                let _ = cx.update(|app| {
                    window.update(app, |_, window, _| super::style_window(window, passive))
                });
            }
            let _ = cx.update(|app| window.update(app, |_, _, cx| cx.notify()));
        })
        .detach();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn prefs(enabled: bool) -> Prefs {
        Prefs { enabled, ..Prefs::default() }
    }

    #[test]
    fn passive_participants_only_override_focus_in_fullscreen_social_rooms() {
        assert_eq!(wanted(&prefs(true), false, true, false, true, false), Mode::Hidden);
        assert_eq!(wanted(&prefs(true), false, true, true, true, false), Mode::Passive);
        assert_eq!(wanted(&prefs(true), false, true, true, false, true), Mode::Hidden);
        assert_eq!(wanted(&prefs(false), false, true, true, true, true), Mode::Hidden);
        assert_eq!(wanted(&prefs(true), false, false, false, true, false), Mode::Passive);
        assert_eq!(wanted(&prefs(true), false, false, false, false, false), Mode::Hidden);
    }

    #[test]
    fn chat_and_explicit_shortcuts_keep_their_own_visibility_rules() {
        assert_eq!(wanted(&prefs(false), true, false, true, true, false), Mode::Hidden);
        assert_eq!(wanted(&prefs(true), false, false, false, false, true), Mode::Passive);
        assert_eq!(wanted(&prefs(true), false, true, false, false, true), Mode::Hidden);
        assert_eq!(wanted(&prefs(true), true, true, false, false, false), Mode::Interactive);
        assert_eq!(wanted(&prefs(true), true, true, true, true, false), Mode::Interactive);
    }
}

impl HomeView {
    /// The chat widget menu's Save button: stores the draft like the settings page does.
    pub(crate) fn overlay_chat_save(&mut self, chat: super::prefs::ChatPrefs, cx: &mut Context<Self>) {
        let mut next = self.overlay.prefs.clone();
        next.chat = chat;
        let patch = next.patch(&self.overlay.prefs);
        self.submit_overlay_change(patch, None, cx);
    }

    /// Cancel queued work and discard previews before another account loads.
    pub(crate) fn overlay_reset_account(&mut self, cx: &mut Context<Self>) {
        self.overlay.writes = Default::default();
        self.overlay.prefs = Prefs::default();
        self.overlay.timer = None;
        self.overlay.chat_messages.clear();
        self.overlay.chat_lease = None;
        self.overlay.direct = Default::default();
        self.overlay.social_fullscreen = false;
        self.overlay_close(cx);
    }

    /// The mic / camera / screen quality chevrons and the server icons: the overlay closes and the main window comes forward.
    pub(crate) fn overlay_leave_to_main(&mut self, cx: &mut Context<Self>) {
        self.overlay_close(cx);
        crate::os::tray::restore_main_window();
    }
}

/// `parseContentForOverlay` without the HTML: a guild emoji `<:name:id>` / `<a:name:id>` reads as `:name:`.
pub fn plain_content(content: &str) -> String {
    let mut out = String::with_capacity(content.len());
    let mut rest = content;
    while let Some(start) = rest.find('<') {
        out.push_str(&rest[..start]);
        let tail = &rest[start..];
        let emoji = tail.find('>').and_then(|end| {
            let inner = &tail[1..end];
            let inner = inner.strip_prefix('a').unwrap_or(inner);
            let mut parts = inner.strip_prefix(':')?.split(':');
            let name = parts.next()?;
            let id = parts.next()?;
            (parts.next().is_none() && !name.is_empty() && !id.is_empty() && id.chars().all(|c| c.is_ascii_digit())).then(|| (name.to_owned(), end))
        });
        match emoji {
            Some((name, end)) => {
                out.push(':');
                out.push_str(&name);
                out.push(':');
                rest = &tail[end + 1..];
            }
            None => {
                out.push('<');
                rest = &tail[1..];
            }
        }
    }
    out.push_str(rest);
    out
}

impl HomeView {
    /// The second `CHANNEL_PRESENCE_SUBSCRIBE` of `useOverlayChatWidget`: while the chat widget is on, the gateway sends
    /// the messages of its channel even when the main window shows another one.
    pub(crate) fn overlay_chat_sync(&mut self) {
        let prefs = &self.overlay.prefs;
        let wanted = (prefs.enabled && prefs.chat.enabled).then(|| prefs.chat.guild_id.clone().zip(prefs.chat.channel_id.clone())).flatten();
        let have = self.overlay.chat_lease.as_ref().map(|(key, _)| key.clone());
        if wanted == have {
            return;
        }
        self.overlay.chat_lease = None;
        self.overlay.chat_messages.clear();
        let (Some(key), Some(gateway)) = (wanted, self.gateway.as_ref()) else { return };
        if let Ok(lease) = gateway.subscribe("CHANNEL_PRESENCE_SUBSCRIBE", serde_json::json!({"guild_id": key.0, "channel_id": key.1})) {
            self.overlay.chat_lease = Some((key, lease));
        }
    }

    /// The chat widget's subscription is dropped (its gateway is gone); the next tick subscribes again on the new one.
    pub(crate) fn overlay_chat_release(&mut self) {
        self.overlay.direct.clear();
        self.overlay.chat_lease = None;
    }

    /// Drops the messages that have faded.
    /// Returns whether a message went away, so the widget has to be drawn again.
    pub(crate) fn overlay_chat_tick(&mut self) -> bool {
        self.overlay_chat_sync();
        let before = self.overlay.chat_messages.len();
        self.overlay.chat_messages.retain(|message| message.at.elapsed() < CHAT_FADE);
        self.overlay.chat_messages.len() != before
    }

    /// `message_created`: a message of the widget's channel goes onto the widget.
    /// Returns whether the message went onto the widget (the overlay has to be drawn again).
    pub(crate) fn overlay_chat_message(&mut self, raw: &serde_json::Value) -> bool {
        let prefs = &self.overlay.prefs;
        if !prefs.enabled || !prefs.chat.enabled {
            return false;
        }
        let Some(channel) = prefs.chat.channel_id.as_deref() else { return false };
        if crate::wire::id(&raw["channel_id"]).as_deref() != Some(channel) {
            return false;
        }
        let Some(message) = parse_chat_raw(raw) else { return false };
        self.overlay.chat_messages.push_back(message);
        while self.overlay.chat_messages.len() > CHAT_MAX_VISIBLE {
            self.overlay.chat_messages.pop_front();
        }
        true
    }
}

/// A `message_created` payload as the overlay shows it; `None` when it has neither text nor attachments.
pub fn parse_chat_raw(raw: &serde_json::Value) -> Option<ChatMessage> {
    {
        let text = |value: &serde_json::Value| value.as_str().filter(|text| !text.is_empty()).map(str::to_owned);
        let author = &raw["author"];
        let author_id = crate::wire::id(&raw["user_id"]).or_else(|| crate::wire::id(&raw["author_id"])).or_else(|| crate::wire::id(&author["id"])).unwrap_or_else(|| "unknown".into());
        let name = text(&raw["display_name"])
            .or_else(|| text(&author["display_name"]))
            .or_else(|| text(&raw["username"]))
            .or_else(|| text(&author["username"]))
            .unwrap_or_else(|| format!("User #{author_id}"));
        let avatar = text(&raw["avatar_url"]).or_else(|| text(&author["avatar_url"]));
        let color = [&raw["color"], &author["color"]].into_iter().find_map(|value| match value {
            serde_json::Value::Number(number) => number.as_u64().or_else(|| number.as_f64().map(|float| float as u64)).map(|n| (n & 0xffffff) as u32),
            serde_json::Value::String(text) => u32::from_str_radix(text.trim_start_matches('#'), 16).ok(),
            _ => None,
        });
        let content = raw["content"].as_str().unwrap_or_default().to_owned();
        let attachments: Vec<(String, String, bool)> = raw["attachments"]
            .as_array()
            .map(|list| {
                list.iter()
                    .map(|attachment| {
                        (
                            crate::download::display_name(attachment["filename"].as_str().filter(|s| !s.is_empty()).unwrap_or("file")),
                            text(&attachment["url"]).unwrap_or_default(),
                            attachment["content_type"].as_str().is_some_and(|kind| kind.starts_with("image/")),
                        )
                    })
                    .collect()
            })
            .unwrap_or_default();
        if content.trim().is_empty() && attachments.is_empty() {
            return None;
        }
        let id = crate::wire::id(&raw["message_id"]).or_else(|| crate::wire::id(&raw["id"])).unwrap_or_default();
        let content = if content.trim().is_empty() { String::new() } else { plain_content(&content) };
        Some(ChatMessage { id, name, avatar, color, content, attachments, at: std::time::Instant::now(), message: crate::realtime::parse_realtime_message(raw) })
    }
}

#[cfg(test)]
mod chat_tests {
    use super::plain_content;

    #[test]
    fn overlay_attachment_labels_keep_extensions_and_empty_name_fallback() {
        let raw = serde_json::json!({
            "attachments": [{"filename": "not\u{2067}lar.pdf"}, {"filename": ""}]
        });
        let message = super::parse_chat_raw(&raw).unwrap();
        assert_eq!(message.attachments[0].0, "not_lar.pdf");
        assert_eq!(message.attachments[1].0, "file");
    }

    #[test]
    fn a_guild_emoji_reads_as_its_shortcode() {
        assert_eq!(plain_content("hi <:wave:123> and <a:party:9>!"), "hi :wave: and :party:!");
        assert_eq!(plain_content("1 < 2 > 0 <b>"), "1 < 2 > 0 <b>");
    }
}
