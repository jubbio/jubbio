//! Gateway signalling and native LiveKit media. Credentials never enter logs or preferences.
mod apps;
mod bar_menus;
pub(crate) mod motion;
pub(crate) mod widget;
mod sidebar_preview;
pub(crate) mod volume_prefs;
mod stream_ui;
mod capture;
mod video_image;
mod desktop_audio;
mod share_sound;
mod dm_social;
#[cfg(test)]
mod suggestions_voice;
#[cfg(windows)]
mod dshow;
pub(crate) mod devices;
mod device_panel;
mod engine;
mod pen;
#[cfg(windows)]
mod pen_overlay;
mod stage;
mod roster;
mod participant_order;
pub(crate) use engine::run_screen_publisher;
pub(crate) mod social;
mod exchange;
pub(crate) mod mic_test;
mod modals;
pub(crate) mod prefs;
mod quality_prefs;
mod preview;
pub(crate) mod panel;
pub(crate) mod sfx;
mod sounds;
pub(crate) mod soundboard;
mod soundboard_manage;
mod board;
mod board_wire;
mod board_picker;
pub(crate) mod ui;
pub(crate) mod watch_together;


use crate::home::HomeView;
use gpui::{AppContext as _, Context};
use serde_json::{json, Value};
use std::time::Duration;

/// Camera/screen capture size the user picked in the quality dialogs. The server policy still caps it.
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct QualitySetting {
    pub width: u32,
    pub height: u32,
    pub fps: u32,
    pub bitrate: u32,
}
impl Default for QualitySetting {
    fn default() -> Self {
        // Web `cameraQualityPresets.balanced`.
        Self { width: 1280, height: 720, fps: 24, bitrate: 1000 }
    }
}
impl QualitySetting {
    pub const CAMERA: [Self; 4] = [
        Self { width: 640, height: 360, fps: 15, bitrate: 300 },
        Self { width: 1280, height: 720, fps: 24, bitrate: 1000 },
        Self { width: 1280, height: 720, fps: 30, bitrate: 1500 },
        Self { width: 1920, height: 1080, fps: 30, bitrate: 3000 },
    ];
    /// Preserve the first four indices already stored in voice-quality.json.
    pub const SCREEN: [Self; 6] = [
        Self { width: 1280, height: 720, fps: 5, bitrate: 1500 },
        Self { width: 1280, height: 720, fps: 30, bitrate: 3000 },
        Self { width: 1280, height: 720, fps: 60, bitrate: 3750 },
        Self { width: 1920, height: 1080, fps: 60, bitrate: 12000 },
        Self { width: 2560, height: 1440, fps: 60, bitrate: 12000 },
        Self { width: 3840, height: 2160, fps: 60, bitrate: 20000 },
    ];

    fn presets(screen: bool) -> &'static [Self] {
        if screen { &Self::SCREEN } else { &Self::CAMERA }
    }

    fn saved_screen(stored: Option<quality_prefs::Stored>) -> Self {
        match stored {
            Some(quality_prefs::Stored::Preset(i)) => Self::SCREEN.get(i).copied().unwrap_or(Self::SCREEN[1]),
            Some(quality_prefs::Stored::Custom { height, fps }) => {
                let height = height.clamp(2, 2160);
                let fps = fps.clamp(1, 60);
                Self { width: height * 16 / 9, height, fps, bitrate: modals::calculate_bitrate(height.into(), fps.into()).min(20000) as u32 }
            }
            None => Self::SCREEN[1],
        }
    }

    // Match the selected cap, not the temporary resolution reached under congestion.
    fn screen_preset(height: u32, fps: u32, stored: Option<quality_prefs::Stored>) -> Option<usize> {
        if stored == Some(quality_prefs::Stored::Custom { height, fps }) { return None; }
        Self::SCREEN.iter().position(|p| (p.height, p.fps) == (height, fps))
    }

    pub fn limits(self) -> Option<capture::VideoLimits> {
        Some(capture::VideoLimits::new(
            i64::from(self.width),
            i64::from(self.height),
            i64::from(self.fps),
            i64::from(self.bitrate),
        ))
    }
}

/// React `VoicePermissionModal`'s `VoicePermissionType`.
#[allow(dead_code)] // the full web type list; some native paths cannot distinguish these reasons yet
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PermissionKind {
    Connect,
    ChannelFull,
    Speak,
    Stream,
    Video,
    Vad,
    ServerMuted,
    ServerVideoDisabled,
    ServerStreamDisabled,
    NoDevice,
    PermissionDenied,
    MicError,
    CameraNoDevice,
    CameraPermissionDenied,
    CameraError,
    ScreenPermissionDenied,
    ScreenError,
}
impl PermissionKind {
    #[cfg(test)]
    pub const ALL: [Self; 17] = [
        Self::Connect,
        Self::ChannelFull,
        Self::Speak,
        Self::Stream,
        Self::Video,
        Self::Vad,
        Self::ServerMuted,
        Self::ServerVideoDisabled,
        Self::ServerStreamDisabled,
        Self::NoDevice,
        Self::PermissionDenied,
        Self::MicError,
        Self::CameraNoDevice,
        Self::CameraPermissionDenied,
        Self::CameraError,
        Self::ScreenPermissionDenied,
        Self::ScreenError,
    ];
    /// The `voicePermission.*` title / subtitle / description keys.
    pub fn keys(self) -> (&'static str, &'static str, &'static str) {
        match self {
            Self::Connect => (
                "voicePermission.connectTitle",
                "voicePermission.connectSubtitle",
                "voicePermission.connectDesc",
            ),
            Self::ChannelFull => (
                "voicePermission.channelFullTitle",
                "voicePermission.channelFullSubtitle",
                "voicePermission.channelFullDesc",
            ),
            Self::Speak => (
                "voicePermission.speakTitle",
                "voicePermission.speakSubtitle",
                "voicePermission.speakDesc",
            ),
            Self::Stream => (
                "voicePermission.streamTitle",
                "voicePermission.streamSubtitle",
                "voicePermission.streamDesc",
            ),
            Self::Video => (
                "voicePermission.videoTitle",
                "voicePermission.videoSubtitle",
                "voicePermission.videoDesc",
            ),
            Self::Vad => (
                "voicePermission.vadTitle",
                "voicePermission.vadSubtitle",
                "voicePermission.vadDesc",
            ),
            Self::ServerMuted => (
                "voicePermission.serverMutedTitle",
                "voicePermission.serverMutedSubtitle",
                "voicePermission.serverMutedDesc",
            ),
            Self::ServerVideoDisabled => (
                "voicePermission.serverVideoTitle",
                "voicePermission.serverVideoSubtitle",
                "voicePermission.serverVideoDesc",
            ),
            Self::ServerStreamDisabled => (
                "voicePermission.serverStreamTitle",
                "voicePermission.serverStreamSubtitle",
                "voicePermission.serverStreamDesc",
            ),
            Self::NoDevice => (
                "voicePermission.noDeviceTitle",
                "voicePermission.noDeviceSubtitle",
                "voicePermission.noDeviceDesc",
            ),
            Self::PermissionDenied => (
                "voicePermission.permissionDeniedTitle",
                "voicePermission.permissionDeniedSubtitle",
                "voicePermission.permissionDeniedDesc",
            ),
            Self::MicError => (
                "voicePermission.micErrorTitle",
                "voicePermission.micErrorSubtitle",
                "voicePermission.micErrorDesc",
            ),
            Self::CameraNoDevice => (
                "voicePermission.cameraNoDeviceTitle",
                "voicePermission.cameraNoDeviceSubtitle",
                "voicePermission.cameraNoDeviceDesc",
            ),
            Self::CameraPermissionDenied => (
                "voicePermission.cameraPermissionTitle",
                "voicePermission.cameraPermissionSubtitle",
                "voicePermission.cameraPermissionDesc",
            ),
            Self::CameraError => (
                "voicePermission.cameraErrorTitle",
                "voicePermission.cameraErrorSubtitle",
                "voicePermission.cameraErrorDesc",
            ),
            Self::ScreenPermissionDenied => (
                "voicePermission.screenPermissionTitle",
                "voicePermission.screenPermissionSubtitle",
                "voicePermission.screenPermissionDesc",
            ),
            Self::ScreenError => (
                "voicePermission.screenErrorTitle",
                "voicePermission.screenErrorSubtitle",
                "voicePermission.screenErrorDesc",
            ),
        }
    }
    /// React `showRetry`: only device/permission errors offer "continue as listener" + retry.
    pub fn retry(self) -> bool {
        matches!(
            self,
            Self::NoDevice
                | Self::PermissionDenied
                | Self::MicError
                | Self::CameraNoDevice
                | Self::CameraPermissionDenied
                | Self::CameraError
                | Self::ScreenError
        )
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum VoiceStatus {
    #[default]
    Idle,
    Joining,
    Joined,
    Reconnecting,
}
#[derive(Default)]
pub struct VoiceUi {
    stage_saved_mute: Option<bool>,
    stage_ui: panel::stage::StageUi,
    pub(crate) social: Option<social::Session>,
    dm_social: dm_social::Gate,
    watch_together: watch_together::WatchTogether,
    /// When the room connected (the session timer of the user panel).
    pub connected_at: Option<std::time::Instant>,
    /// The noise-suppression card above the user panel's voice section.
    pub noise_open: bool,
    room_sounds: sounds::RoomSounds,
    pending_mic_sound: Option<bool>,
    pub status: VoiceStatus,
    pub guild_id: Option<String>,
    pub channel_id: Option<String>,
    pub channel_name: Option<String>,
    pub self_mute: bool,
    pub self_deaf: bool,
    pre_deaf_mute: bool,
    engine: Option<engine::Engine>,
    updates: Option<gpui::Task<()>>,
    timeout: Option<gpui::Task<()>>,
    join_request: Option<gpui::Task<()>>,
    /// The LiveKit address of the running session and whether it is encrypted, for a rejoin.
    link: Option<(String, bool)>,
    /// Fetches a fresh token after an unexpected disconnect.
    rejoin: Option<gpui::Task<()>>,
    initial_auth_retry: bool,
    audio_bitrate: Option<u64>,
    snapshot: engine::Snapshot,
    pen_blocked: std::collections::BTreeSet<String>,
    connected_members: engine::RemoteMembers,
    pub can_speak: bool,
    pub can_video: bool,
    pub can_stream: bool,
    /// The channel denies USE_VAD: the microphone works with push-to-talk only.
    vad_denied: bool,
    media_open: bool,
    picker: Option<bool>,
    picker_audio: Option<desktop_audio::Sound>,
    /// The tab of the source picker and the source chosen in it (`ui::source_key`).
    pub picker_tab: ui::PickerTab,
    pub picker_selected: Option<String>,
    /// The camera menu's "Kamerayı önizle": a local capture that is shown, never published.
    pub camera_preview: bool,
    /// One shared tick for both the session timer and the sidebar times.
    room_clock: Option<gpui::Task<()>>,
    pub sidebar_clock_wanted: Option<std::time::Instant>,
    /// The floating widget outside the room page.
    pub widget: widget::WidgetState,
    /// The sidebar hover card of a streaming participant: thumbnails by `guild:channel:user`, the row the refresh runs for,
    /// and the watch-from-sidebar request with its error.
    pub sidebar_previews: std::collections::HashMap<String, sidebar_preview::SidebarPreview>,
    pub sidebar_preview_active: Option<String>,
    sidebar_preview_task: Option<gpui::Task<()>>,
    pub sidebar_watching: Option<String>,
    pub sidebar_watch_error: Option<String>,
    pub sidebar_watch_error_for: Option<String>,
    sidebar_watch_task: Option<gpui::Task<()>>,
    /// The three seconds after a removal in which a move may still hand us a new token (`awaitMove`).
    move_wait: Option<gpui::Task<()>>,
    /// Media can close before the gateway confirms that a second device took over.
    recent_guild_removal: Option<std::time::Instant>,
    /// The viewers list that is open: the publisher and the anchor key of the badge that opened it.
    pub viewers_open: Option<(String, String)>,
    /// The stream statistics dialog: user id, screen share or camera, display name.
    pub stream_stats: Option<(String, bool, String)>,
    pub preview_mirror: Option<(std::sync::Arc<gpui::RenderImage>, std::sync::Arc<gpui::RenderImage>)>,
    /// Stills of the screens and windows for the picker tiles (`ui::source_key` → picture), filled by a worker thread.
    pub thumbs: std::collections::HashMap<String, std::sync::Arc<gpui::RenderImage>>,
    thumb_task: Option<gpui::Task<()>>,
    pub preview_disabled: bool,
    /// React `VoicePermissionModal` and `BlockedUserInVoiceModal` state.
    pub permission: Option<PermissionKind>,
    pub blocked: Option<Vec<String>>,
    blocked_dismissed: bool,
    blocked_checked: bool,
    blocked_remember: bool,
    /// Server-mute restoration (web `_mutedBeforeServerMute`).
    pre_server_mute: bool,
    server_muted_seen: bool,
    /// React `VoiceReconnectModal`.
    pub reconnect: bool,
    /// Camera (`Some(false)`) / screen (`Some(true)`) quality dialog.
    pub quality: Option<bool>,
    pub quality_preferences_only: bool,
    pub quality_draft: QualitySetting,
    pub quality_custom: bool,
    /// The selected row of the preset list (an index into `QualitySetting::SCREEN` / `CAMERA`).
    pub quality_preset: usize,
    pub stats_open: bool,
    pub stats_history: modals::StatsHistory,
    pub soundboard_open: bool,
    sound_draft: Option<soundboard_manage::Draft>,
    sound_deleting: std::collections::BTreeSet<String>,
    sound_load_error: bool,
    pub sounds: Vec<crate::rest::types::soundboard::GuildSound>,
    board: board::Board,
    sound_seen: u64,
    camera_setting: QualitySetting,
    screen_setting: QualitySetting,
    pub policy: Option<crate::rest::services::voice::screen_share_policy::ScreenSharePolicy>,
    /// Stream thumbnails served by the voice service, keyed by user id.
    pub previews: std::collections::BTreeMap<String, std::sync::Arc<gpui::RenderImage>>,
    preview_task: Option<gpui::Task<()>>,
    /// Participant whose stream the room panel is focused on (`None` = every camera/screen).
    pub watch: std::collections::BTreeSet<String>,
    /// The voice channel page (`VoicePanel.tsx`).
    pub panel: panel::PanelState,
    /// Stored voice settings (React `settings.voice`), applied to the engine, hook and quick menu.
    pub prefs: prefs::Prefs,
    /// Push-to-talk currently holds the microphone open.
    pub ptt_active: bool,
    hook: Option<crate::os::global_hook::Hook>,
    hook_task: Option<gpui::Task<()>>,
    ptt_release: Option<gpui::Task<()>>,
    /// Devices the live engine is using (so unrelated saves do not restart capture).
    applied_devices: (String, String),
    /// Audio devices for the user-panel quick menu (`None` until the menu first opens).
    pub devices: Option<crate::home::Fetch<devices::Devices>>,
}
/// React `jubbio-voice-state` (localStorage): the microphone/deafen choice outlives the room, the app and an
/// account switch. Kept device-wide in `voice-state.json`, never per user.
fn voice_state_path() -> Option<std::path::PathBuf> {
    Some(crate::platform::prefs_dir()?.join("voice-state.json"))
}

impl VoiceUi {
    /// The call receives this microphone (web `processingActive`): connected and not muted.
    pub(crate) fn sends_microphone(&self) -> bool {
        let call = &self.snapshot;
        call.phase == engine::Phase::Connected && !self.self_mute && !call.server_muted && !call.forced_mute
    }
    /// The input mode in effect (React `isPTTMode`): the saved choice, or forced without USE_VAD.
    pub(crate) fn ptt_mode(&self) -> bool {
        self.prefs.push_to_talk || self.vad_denied
    }
    /// A fresh voice state that starts muted/deafened the way the user last left it (`getInitialVoiceState`).
    pub(crate) fn restored() -> Self {
        let mut ui = Self::default();
        let stored = voice_state_path()
            .and_then(|path| std::fs::read_to_string(path).ok())
            .and_then(|text| serde_json::from_str::<serde_json::Value>(&text).ok())
            .unwrap_or_default();
        let muted = stored["muted"].as_bool().unwrap_or(false);
        let deafened = stored["deafened"].as_bool().unwrap_or(false);
        ui.self_deaf = deafened;
        ui.pre_deaf_mute = muted;
        ui.self_mute = muted || deafened;
        ui
    }
    /// `persistVoiceState(muted, deafened)`: `muted` is the microphone choice of its own, not the forced mute of deafen.
    pub(crate) fn persist(&self) {
        let muted = self.stage_saved_mute.unwrap_or(if self.self_deaf { self.pre_deaf_mute } else { self.self_mute });
        let Some(path) = voice_state_path() else { return };
        if let Some(dir) = path.parent() { let _ = std::fs::create_dir_all(dir); }
        let _ = std::fs::write(path, json!({ "muted": muted, "deafened": self.self_deaf }).to_string());
    }
    fn restore_stage_mute(&mut self) {
        if let Some(muted) = self.stage_saved_mute.take() {
            self.pre_deaf_mute = muted;
            self.self_mute = self.self_deaf || muted;
        }
    }
    fn begin_stage(&mut self) {
        self.stage_saved_mute = Some(if self.self_deaf { self.pre_deaf_mute } else { self.self_mute });
        self.self_mute = true;
        self.pre_deaf_mute = true;
        self.can_speak = false;
        self.can_video = false;
        self.can_stream = false;
    }
    /// Drops the media engine of a dead room; the call or channel state stays (a reconnect starts a new one).
    pub(crate) fn drop_engine(&mut self) {
        self.engine = None;
        self.updates = None;
    }
    /// Identities LiveKit lists in the room (the call view has no voice-state rows to read).
    pub(crate) fn room_members(&self) -> Vec<String> {
        self.snapshot.quality.keys().cloned().collect()
    }
    /// A camera (`screen` false) or a screen share (`screen` true) of `user` is up.
    pub(crate) fn has_media(&self, user: &str, screen: bool) -> bool {
        self.snapshot.media.contains(&(user.to_owned(), screen))
    }
    /// `connectionQuality` of the user panel bars: excellent 3, good 2, poor 1, anything else 0.
    pub(crate) fn quality_level(&self, user: &str) -> u8 {
        match self.snapshot.quality.get(user) {
            Some(engine::Quality::Excellent) => 3,
            Some(engine::Quality::Good) => 2,
            Some(engine::Quality::Poor) => 1,
            _ => 0,
        }
    }
    pub(crate) fn has_soundboard(&self) -> bool {
        self.status == VoiceStatus::Joined && self.guild_id.as_ref().is_some_and(|id| !id.starts_with("dm-call-"))
    }

    pub(crate) fn playing_sound(&self, user: &str) -> bool {
        self.board.speaking(user)
    }
    pub(crate) fn is_speaking(&self, user: &str) -> bool {
        self.snapshot.speaking.contains(user) || self.board.speaking(user)
    }
    pub fn is_in(&self, channel: &str) -> bool {
        self.status != VoiceStatus::Idle && self.channel_id.as_deref() == Some(channel)
    }
    pub fn camera_active(&self) -> bool {
        self.snapshot.camera
    }
    pub fn screen_active(&self) -> bool {
        self.snapshot.screen
    }
}

impl HomeView {
    pub(crate) fn me_id(&self) -> Option<String> {
        self.data().map(|d| d.me.id.to_string())
    }
    pub(crate) fn join_voice(&mut self, guild: String, channel: String, name: String, cx: &mut Context<Self>) {
        let target = (guild.clone(), channel.clone(), name.clone());
        if self.guard_room(&guild, &channel, true, move |this, cx| this.join_voice(target.0, target.1, target.2, cx), cx) { return; }
        if self.voice.is_in(&channel) {
            self.open_voice_media(cx);
            return;
        }
        self.start_voice_join(guild, channel, name, cx);
    }
    /// React `enforceVoiceModeration`: a new restriction takes effect inside the running voice
    /// session at once (leave the room, mute the microphone, stop the camera or the screen share).
    pub(crate) fn voice_enforce_moderation(&mut self, cx: &mut Context<Self>) {
        if self.voice.status == VoiceStatus::Idle {
            return;
        }
        let guild = self.voice.guild_id.clone();
        let allowed = |this: &Self, action: &str| this.voice_moderation_allowed(action, guild.as_deref());
        if !allowed(self, "voice.join") {
            self.leave_voice(cx);
            return;
        }
        if let Some(guild) = guild.as_ref().filter(|guild| self.active_guild_timeout(guild).is_some()) {
            self.leave_voice(cx);
            self.open_timeout_modal(guild.clone(), cx);
            return;
        }
        if !allowed(self, "voice.speak") {
            self.voice.ptt_release = None;
            self.deactivate_ptt(cx);
            if !self.voice.self_mute {
                self.voice.self_mute = true;
                self.send_voice_state(cx);
            }
        }
        for (action, screen, active) in [
            ("voice.camera", false, self.voice.snapshot.camera),
            ("voice.stream", true, self.voice.snapshot.screen),
        ] {
            if allowed(self, action) { continue; }
            if self.voice.picker == Some(screen) {
                self.close_voice_picker();
            }
            if self.voice.quality == Some(screen) { self.voice.quality = None; }
            if active {
                if let Some(engine) = &self.voice.engine {
                    engine.send(engine::Command::StopVideo { screen });
                }
            }
        }
    }
    /// The state a fresh join starts from (a guild channel or a DM call).
    pub(crate) fn voice_prepare_join(&mut self, guild: String, channel: String, name: String) {
        self.voice.connected_members = Default::default();
        self.voice.initial_auth_retry = false;
        self.voice.audio_bitrate = None;
        self.voice.recent_guild_removal = None;
        self.voice.restore_stage_mute();
        self.voice.stage_ui = Default::default();
        let stage = !guild.starts_with("dm-call-") && (self.active_guild_channel()
            .is_some_and(|row| row.id == channel && row.channel_type == "stage")
            || self.known_channels(&guild).is_some_and(|groups| groups.iter()
                .flat_map(|g| &g.channels).any(|c| c.id == channel && c.channel_type == "stage")));
        if stage {
            self.voice.begin_stage();
        }
        self.voice.status = VoiceStatus::Joining;
        self.voice.guild_id = Some(guild);
        self.voice.channel_id = Some(channel);
        self.voice.channel_name = Some(name);
        self.voice.permission = None;
        self.voice.reconnect = false;
        self.voice.quality = None;
        self.voice.stats_open = false;
        self.voice.soundboard_open = false;
        self.voice.sound_draft = None;
        self.voice.sound_deleting.clear();
        self.voice.sound_load_error = false;
        self.voice.previews.clear();
        self.voice.preview_task = None;
        self.voice.watch.clear();
        self.voice.connected_at = None;
        self.voice.noise_open = false;
        self.voice.blocked_checked = false;
        self.voice.blocked = None;
        self.voice.server_muted_seen = false;
        self.voice.pre_server_mute = false;
        self.voice.sound_seen = 0;
        self.voice.board.leave();
        self.voice.vad_denied = false;
        self.voice.rejoin = None;
    }
    /// Bound the join while leaving time for the SDK's signal/ICE retries.
    pub(crate) fn voice_join_timeout(&mut self, cx: &mut Context<Self>) {
        self.voice.timeout = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(engine::connection_timeout() + Duration::from_secs(10)).await;
            let _ = this.update(cx, |this, cx| {
                if this.voice.status == VoiceStatus::Joining {
                    this.leave_voice(cx);
                    this.toast(crate::auth::ToastKind::Error, crate::i18n::tr("voiceReconnect.joinFailed"), "", cx);
                }
            });
        }));
    }
    /// The gateway turns a join down with a bare error frame (op 9), not with a `voice_state_update`.
    pub(crate) fn voice_join_refused(&mut self, reason: &str, cx: &mut Context<Self>) -> bool {
        if reason != "Missing channel permission" || self.voice.status != VoiceStatus::Joining {
            return false;
        }
        self.voice.permission = Some(PermissionKind::Connect);
        self.leave_voice_with(false, cx);
        true
    }
    fn start_voice_join(&mut self, guild: String, channel: String, name: String, cx: &mut Context<Self>) {
        if !self.guard_voice_moderation("voice.join", Some(&guild), cx) || !self.guard_guild_timeout(Some(&guild), cx) {
            return;
        }
        if self.gateway.is_none() || !self.realtime.snapshot_ready {
            return;
        }
        let closing = self.voice.engine.as_ref().map(|engine| engine.updates.clone());
        self.leave_voice(cx);
        self.voice_prepare_join(guild, channel, name);
        if let Some(mut closing) = closing {
            self.voice.join_request = Some(cx.spawn(async move |this, cx| {
                while closing.borrow().phase != engine::Phase::Closed {
                    if closing.changed().await.is_err() {
                        break;
                    }
                }
                let _ = this.update(cx, |this, cx| {
                    if this.voice.status == VoiceStatus::Joining {
                        this.request_voice_join(cx);
                    }
                });
            }));
        } else {
            self.request_voice_join(cx);
        }
        self.voice.timeout = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(Duration::from_secs(35)).await;
            let _ = this.update(cx, |this, cx| {
                if this.voice.status == VoiceStatus::Joining {
                    this.leave_voice(cx);
                    this.toast(
                        crate::auth::ToastKind::Error,
                        crate::i18n::tr("voiceReconnect.joinFailed"),
                        "",
                        cx,
                    );
                }
            });
        }));
    }
    pub(crate) fn leave_voice(&mut self, cx: &mut Context<Self>) {
        self.leave_voice_with(true, cx);
    }

    /// `leaveVoiceChannel({ notifyServer })`: without the notice neither the gateway leave nor the end of a DM call is sent,
    /// which is what a session the server ended or another device took over needs (a leave would drop that device too).
    pub(crate) fn leave_voice_with(&mut self, notify_server: bool, cx: &mut Context<Self>) {
        self.clear_dm_social(true, cx);
        self.voice.recent_guild_removal = None;
        self.voice.move_wait = None;
        if notify_server {
            self.dm_call_left(cx);
        } else {
            self.call.reset();
        }
        self.voice.pending_mic_sound = None;
        self.voice.panel.mirrored_camera = None;
        if let Some(effect) = self.voice.room_sounds.leave() { sfx::effect(effect); }
        if notify_server && self.voice.status != VoiceStatus::Idle {
            if let (Some(gateway), Some(guild)) = (&self.gateway, self.voice.guild_id.as_ref().filter(|guild| !guild.starts_with("dm-call-"))) {
                gateway.send_raw_op(crate::gateway::OP_VOICE_STATE_UPDATE, json!({"guild_id":guild,"channel_id":null,"self_mute":self.voice.self_mute,"self_deaf":self.voice.self_deaf}));
            }
        }
        self.voice.panel.fullscreen = false;
        self.voice.social = None;
        self.voice.engine = None;
        self.voice.updates = None;
        self.voice.timeout = None;
        self.voice.join_request = None;
        self.voice.rejoin = None;
        self.voice.status = VoiceStatus::Idle;
        self.voice.guild_id = None;
        self.voice.restore_stage_mute();
        self.voice.stage_ui = Default::default();
        self.voice.channel_id = None;
        self.voice.channel_name = None;
        self.voice.snapshot = Default::default();
        self.voice.connected_members = Default::default();
        self.voice.panel.apps = Default::default();
        if self.guild_shared.is_some() {
            self.close_shared(cx);
        }
        self.voice.watch_together = Default::default();
        crate::video::hide_watch_media();
        self.voice.picker = None;
        self.voice.camera_preview = false;
        self.voice.viewers_open = None;
        self.voice.stream_stats = None;
        self.clear_voice_thumbnails();
        self.voice.media_open = false;
        self.voice.quality = None;
        self.voice.stats_open = false;
        self.voice.soundboard_open = false;
        self.voice.sounds.clear();
        self.voice.sound_draft = None;
        self.voice.sound_deleting.clear();
        self.voice.sound_load_error = false;
        self.voice.board.loaded = None;
        self.voice.previews.clear();
        self.voice.preview_task = None;
        self.voice.watch.clear();
        self.voice.blocked_checked = false;
        self.voice.blocked = None;
        self.voice.server_muted_seen = false;
        self.voice.pre_server_mute = false;
        self.voice.sound_seen = 0;
        self.voice.board.leave();
        self.voice.ptt_active = false;
        self.voice.ptt_release = None;
        self.sync_voice_hook(cx);
        cx.notify();
    }
    fn finish_voice_removal(&mut self, cx: &mut Context<Self>) {
        let guild_session = self.voice.guild_id.as_deref().is_some_and(|guild| !guild.starts_with("dm-call-"));
        self.leave_voice_with(false, cx);
        self.voice.recent_guild_removal = guild_session.then(std::time::Instant::now);
    }

    fn voice_session_replaced(&mut self, cx: &mut Context<Self>) {
        self.leave_voice_with(false, cx);
        self.toast(crate::auth::ToastKind::Info, crate::i18n::tr("voice.sessionReplaced"), "", cx);
    }
    pub(crate) fn toggle_self_mute(&mut self, cx: &mut Context<Self>) {
        if self.voice.stage_saved_mute.is_some() && !self.voice.can_speak { return; }
        // Outside a room the button only flips the stored choice the next join starts with (React `handleMuteClick`).
        if self.voice.status == VoiceStatus::Idle {
            if self.voice.self_deaf {
                self.toggle_self_deaf(cx);
                return;
            }
            self.voice.self_mute = !self.voice.self_mute;
            sfx::effect(if self.voice.self_mute { sounds::Effect::MicOff } else { sounds::Effect::MicOn });
            self.voice.persist();
            cx.notify();
            return;
        }
        if self.voice.self_mute && self.voice.status == VoiceStatus::Joined {
            // React `guardVoiceModeration('voice.speak')`
            let guild = self.voice.guild_id.clone();
            if !self.guard_voice_moderation("voice.speak", guild.as_deref(), cx) {
                return;
            }
            if self.voice.snapshot.server_muted {
                self.voice.permission = Some(PermissionKind::ServerMuted);
                cx.notify();
                return;
            }
            if !self.voice.can_speak {
                self.voice.permission = Some(PermissionKind::Speak);
                cx.notify();
                return;
            }
        }
        // Push-to-talk owns the microphone while connected (React disables the mute button then).
        if self.voice.ptt_mode() && self.voice.status == VoiceStatus::Joined {
            return;
        }
        if self.voice.self_deaf {
            self.toggle_self_deaf(cx);
            return;
        }
        self.voice.self_mute = !self.voice.self_mute;
        self.voice.pending_mic_sound = Some(!self.voice.self_mute);
        if !self.voice.self_mute {
            self.voice.self_deaf = false;
        }
        self.voice.persist();
        self.send_voice_state(cx);
    }
    /// The voice buttons outside the window (`updateThumbar`): only while in a room.
    #[cfg(windows)]
    pub(crate) fn voice_buttons(&self) -> Option<crate::os::taskbar::VoiceButtons> {
        matches!(self.voice.status, VoiceStatus::Joined | VoiceStatus::Reconnecting).then(|| crate::os::taskbar::VoiceButtons {
            muted: self.voice.self_mute,
            deafened: self.voice.self_deaf,
            push_to_talk: self.voice.ptt_mode(),
        })
    }
    pub(crate) fn toggle_self_deaf(&mut self, cx: &mut Context<Self>) {
        self.voice.self_deaf = !self.voice.self_deaf;
        if self.voice.self_deaf { self.voice.board.stop(); }
        sfx::effect(if self.voice.self_deaf { sounds::Effect::DeafenOn } else { sounds::Effect::DeafenOff });
        if self.voice.self_deaf {
            self.voice.pre_deaf_mute = self.voice.self_mute;
            self.voice.self_mute = true;
        } else {
            self.voice.self_mute = self.voice.pre_deaf_mute || (self.voice.stage_saved_mute.is_some() && !self.voice.can_speak);
        }
        self.voice.persist();
        self.send_voice_state(cx);
    }
    fn voice_channel_payload(&self) -> Option<Value> {
        let guild = self.voice.guild_id.as_deref().filter(|guild| !guild.starts_with("dm-call-"))?;
        let channel = self.voice.channel_id.as_deref()?;
        Some(json!({
            "guild_id": guild,
            "channel_id": channel,
            "self_mute": self.voice.self_mute,
            "self_deaf": self.voice.self_deaf,
        }))
    }
    fn request_voice_join(&self, cx: &mut Context<Self>) {
        if let (Some(gateway), Some(payload)) = (&self.gateway, self.voice_channel_payload()) {
            gateway.send_raw_op(crate::gateway::OP_VOICE_STATE_UPDATE, payload);
        }
        cx.notify();
    }
    fn send_voice_state(&mut self, cx: &mut Context<Self>) {
        if let Some(engine) = &self.voice.engine {
            engine.send(engine::Command::Audio {
                muted: self.voice.self_mute,
                deaf: self.voice.self_deaf,
            });
        }
        if self.voice.status == VoiceStatus::Joined {
            if let (Some(gateway), Some(payload)) = (&self.gateway, self.voice_channel_payload()) {
                // Opcode 4 would rejoin the room and send VOICE_SESSION_REPLACED to the user's other devices.
                gateway.send_dispatch("voice_state_update", payload);
            }
        }
        cx.notify();
    }
    /// Starts the media engine for the room the server named; `encrypted` is the server's `e2ee_enabled` next to the token.
    pub(crate) fn start_voice_engine(&mut self, endpoint: String, token: String, session: crate::C, encrypted: bool, cx: &mut Context<Self>) {
        self.voice.applied_devices = (
            self.voice.prefs.input_device.clone(),
            self.voice.prefs.output_device.clone(),
        );
        self.voice.link = Some((endpoint.clone(), encrypted));
        self.voice.screen_setting = QualitySetting::saved_screen(quality_prefs::load(true));
        let engine = engine::Engine::start(engine::Config {
            url: endpoint,
            token,
            session,
            guild: self.voice.guild_id.clone().unwrap_or_default(),
            channel: self.voice.channel_id.clone().unwrap_or_default(),
            muted: self.voice.self_mute,
            deaf: self.voice.self_deaf,
            stage: self.voice.stage_saved_mute.is_some(),
            speak: self.voice.can_speak,
            video: self.voice.can_video,
            stream: self.voice.can_stream,
            encrypted,
            preview: !self.voice.preview_disabled,
            show_own_screen: !self.voice.panel.view.hide_screen_preview,
            camera: self.voice.camera_setting.limits(),
            screen: self.voice.screen_setting.limits(),
            input_device: self.voice.prefs.input_device.clone(),
            output_device: self.voice.prefs.output_device.clone(),
            noise_suppression: self.voice.prefs.noise_suppression,
            auto_gain: self.voice.prefs.auto_gain,
            input_sensitivity: self.voice.prefs.input_sensitivity,
            input_volume: self.voice.prefs.input_volume,
            push_to_talk: self.voice.ptt_mode(),
            audio_bitrate: self.voice.audio_bitrate,
        });
        let mut updates = engine.updates.clone();
        if self.voice.media_open {
            engine.send(engine::Command::View(true));
        }
        if let Some(social) = &self.voice.social {
            engine.send(engine::Command::Social(Some(social.sink())));
        }
        self.voice.pen_blocked.clear();
        self.voice.engine = Some(engine);
        self.voice.updates = Some(cx.spawn(async move |this, cx| {
            while updates.changed().await.is_ok() {
                let snapshot = updates.borrow_and_update().clone();
                if this
                    .update(cx, |this, cx| {
                        let previous_error = this.voice.snapshot.error;
                        let watch_sync = snapshot.watch_revision != this.voice.snapshot.watch_revision
                            || snapshot.reconnect_generation != this.voice.snapshot.reconnect_generation
                            || (this.voice.snapshot.phase != engine::Phase::Connected && snapshot.phase == engine::Phase::Connected);
                        let watch_tick = snapshot.watch_tick.as_ref()
                            .filter(|tick| this.voice.snapshot.watch_tick.as_ref().map(|last| last.seq) != Some(tick.seq))
                            .cloned();
                        if snapshot.reconnect_generation != this.voice.snapshot.reconnect_generation {
                            this.voice.room_sounds.reconnecting();
                        }
                        if snapshot.phase == engine::Phase::Connected {
                            this.sync_voice_roster(&snapshot, cx);
                            this.close_watch_if_owner_left(&snapshot.quality, cx);
                        }
                        if snapshot.camera && !this.voice.snapshot.camera && !snapshot.videos.contains_key("preview") {
                            this.voice.camera_preview = false;
                            this.voice.preview_mirror = None;
                        }
                        if snapshot.screen || !this.voice.watch.is_empty() {
                            let blocked = &this.stores.blocked_users;
                            if blocked.len() != this.voice.pen_blocked.len()
                                || this.voice.pen_blocked.iter().any(|id| !blocked.contains_key(id))
                            {
                                this.voice.pen_blocked = blocked.keys().cloned().collect();
                                if let Some(engine) = &this.voice.engine {
                                    engine.send(engine::Command::Pen(pen::Command::Blocked(this.voice.pen_blocked.clone())));
                                }
                            }
                        }
                        this.voice.snapshot = snapshot;
                        this.sync_picker_camera(cx);
                        let effects = this.voice.room_sounds.observe(
                            this.voice.snapshot.phase,
                            this.voice.snapshot.quality.keys().cloned().collect(),
                            this.voice.snapshot.media.clone(),
                            this.voice.panel.view.participant_sounds,
                        );
                        for effect in effects {
                            if effect == sounds::Effect::Join {
                                this.voice.board.chime = Some(std::time::Instant::now() + Duration::from_millis(870));
                            }
                            sfx::effect(effect);
                        }
                        if let Some(effect) = sounds::microphone_effect(
                            &mut this.voice.pending_mic_sound, this.voice.snapshot.phase,
                            this.voice.snapshot.muted, this.voice.snapshot.error.is_some(),
                        ) { sfx::effect(effect); }
                        // the camera list arrives after the menu opened: keep its rows current
                        if this.open_menu.as_ref().is_some_and(|open| matches!(open.owner, crate::menus::Owner::VoiceCamera)) {
                            let entries = this.voice_camera_entries();
                            if let Some(open) = &this.open_menu {
                                open.menu.update(cx, |menu, cx| menu.refresh_entries(entries, cx));
                            }
                        }
                        if this.voice.stats_open {
                            if let Some(stats) = this.voice.snapshot.stats.as_ref().filter(|stats| stats.seq != this.voice.stats_history.seq) {
                                this.voice.stats_history.push(stats);
                            }
                        }
                        if this.voice.stage_saved_mute.is_some() && this.voice.can_speak && !this.voice.snapshot.can_speak {
                            this.voice.self_mute = true;
                            this.voice.pre_deaf_mute = true;
                            this.voice.ptt_release = None;
                            this.deactivate_ptt(cx);
                            this.send_voice_state(cx);
                        }
                        this.voice.can_speak = this.voice.snapshot.can_speak;
                        this.voice.can_video = this.voice.snapshot.can_video;
                        this.voice.can_stream = this.voice.snapshot.can_stream;
                        match this.voice.snapshot.phase {
                            engine::Phase::Connecting => {}
                            engine::Phase::Connected => {
                                this.voice.status = VoiceStatus::Joined;
                                if watch_sync {
                                    this.sync_watch_together(cx);
                                }
                                if let Some(tick) = watch_tick {
                                    this.apply_watch_tick(&tick, cx);
                                }
                                if this.voice.connected_at.is_none() {
                                    this.voice.connected_at = Some(std::time::Instant::now());
                                    this.ensure_voice_clock(cx);
                                }
                                this.voice.timeout = None;
                                this.voice.reconnect = false;
                                this.sync_voice_hook(cx);
                                // only an engine-side lock follows; a plain `muted` can be the stale state before it handled our unmute
                                if this.voice.snapshot.forced_mute && !this.voice.self_mute {
                                    this.voice.self_mute = true;
                                    this.send_voice_state(cx);
                                }
                                if this.voice.snapshot.server_muted && !this.voice.server_muted_seen {
                                    this.voice.server_muted_seen = true;
                                    this.voice.pre_server_mute = this.voice.self_mute;
                                    this.voice.self_mute = true;
                                    this.send_voice_state(cx);
                                    this.voice.ptt_release = None;
                                    this.deactivate_ptt(cx);
                                } else if !this.voice.snapshot.server_muted && this.voice.server_muted_seen {
                                    this.voice.server_muted_seen = false;
                                    this.voice.self_mute = this.voice.pre_server_mute;
                                    this.send_voice_state(cx);
                                }
                                if this.voice.media_open {
                                    this.start_voice_previews(cx);
                                }
                                this.check_blocked_in_voice(cx);
                            }
                            engine::Phase::Reconnecting => this.voice.status = VoiceStatus::Reconnecting,
                            engine::Phase::Closed => {
                                let error = this.voice.snapshot.error;
                                match this.voice.snapshot.disconnect {
                                    // another device of the account took the session over: leave quietly, tell nobody
                                    engine::Disconnect::Takeover if this.voice.status != VoiceStatus::Idle => {
                                        this.voice_session_replaced(cx);
                                        return;
                                    }
                                    // removed by the server: a move sends a new token at once, a kick sends nothing
                                    engine::Disconnect::Removed if this.voice.status != VoiceStatus::Idle => {
                                        this.voice.move_wait = Some(cx.spawn(async move |this, cx| {
                                            cx.background_executor().timer(Duration::from_secs(3)).await;
                                            let _ = this.update(cx, |this, cx| {
                                                if !matches!(this.voice.status, VoiceStatus::Joining | VoiceStatus::Joined) || this.voice.snapshot.phase == engine::Phase::Closed {
                                                    this.finish_voice_removal(cx);
                                                }
                                            });
                                        }));
                                        cx.notify();
                                        return;
                                    }
                                    _ => {}
                                }
                                // React `handleDisconnected`: a session that was up and dropped on its own is
                                // rejoined with a fresh token; the dialog is for when that fails
                                if this.voice.status != VoiceStatus::Idle && this.rejoin_voice(cx) {
                                    return;
                                }
                                if this.voice.status != VoiceStatus::Idle {
                                    // React `VoiceReconnectModal`: keep the channel and offer
                                    // reconnect/disconnect instead of dropping the call silently.
                                    this.voice.status = VoiceStatus::Reconnecting;
                                    this.voice.reconnect = true;
                                    this.voice.join_request = None;
                                }
                                if let Some(key) = error {
                                    this.toast(crate::auth::ToastKind::Error, &crate::i18n::tr(key), "", cx);
                                }
                                cx.notify();
                                return;
                            }
                        }
                        this.receive_board_events(cx);
                        if let Some(key) = this.voice.snapshot.error.filter(|e| Some(*e) != previous_error) {
                            this.voice.permission = match key {
                                "voice.noDevices" => Some(PermissionKind::NoDevice),
                                "voice.micTestFailed" => Some(PermissionKind::MicError),
                                "voice.screenShare.noCamera" => Some(PermissionKind::CameraNoDevice),
                                "voicePermission.cameraPermissionTitle" => Some(PermissionKind::CameraPermissionDenied),
                                "voicePermission.cameraErrorTitle" => Some(PermissionKind::CameraError),
                                "voicePermission.screenPermissionTitle" => Some(PermissionKind::ScreenPermissionDenied),
                                "voicePermission.screenErrorTitle" => Some(PermissionKind::ScreenError),
                                "voicePermission.streamTitle" => Some(PermissionKind::Stream),
                                "voicePermission.videoTitle" => Some(PermissionKind::Video),
                                _ => None,
                            };
                            if matches!(this.voice.permission, Some(PermissionKind::CameraPermissionDenied | PermissionKind::CameraError)) {
                                this.voice.camera_preview = false;
                                this.voice.preview_mirror = None;
                            }
                            {
                                let text = crate::i18n::tr(key);
                                this.toast(crate::auth::ToastKind::Error, &text, "", cx);
                            }
                        }
                        cx.notify();
                    })
                    .is_err()
                {
                    break;
                }
            }
        }));
    }
    pub(crate) fn on_voice_event(&mut self, kind: &str, data: &Value, cx: &mut Context<Self>) {
        self.observe_voice_departure(kind, data);
        if matches!(kind, "voice_server_update" | "channel_updated" | "channel_update" | "channel_bitrate_updated") {
            let row = data.get("channel").filter(|row| row.is_object()).unwrap_or(data);
            let channel = crate::wire::id(&row["channel_id"]).or_else(|| crate::wire::id(&row["id"]));
            let guild_matches = crate::wire::id(&row["guild_id"]).is_none_or(|guild| Some(guild) == self.voice.guild_id);
            if guild_matches && channel.is_some() && channel == self.voice.channel_id {
                if let Some(bitrate) = crate::wire::uint(&row["changes"]["bitrate"])
                    .or_else(|| crate::wire::uint(&row["max_bitrate"]))
                    .or_else(|| crate::wire::uint(&row["bitrate"])).filter(|value| *value > 0) {
                    self.voice.audio_bitrate = Some(bitrate);
                    if let Some(engine) = &self.voice.engine { engine.send(engine::Command::AudioBitrate(bitrate)); }
                }
            }
        }
        if kind == "voice_session_replaced" {
            let recently_removed = self.voice.recent_guild_removal.take()
                .is_some_and(|at| at.elapsed() < Duration::from_secs(15));
            let guild_session = self.voice.guild_id.as_deref().is_some_and(|guild| !guild.starts_with("dm-call-"));
            let has_session = matches!(self.voice.status, VoiceStatus::Joined | VoiceStatus::Reconnecting)
                || (self.voice.status == VoiceStatus::Joining && self.voice.engine.is_some());
            crate::diagnostics::record(&format!(
                "voice: replacement received, local={:?}, recently_removed={recently_removed}, showing_toast={}",
                self.voice.status, recently_removed || (guild_session && has_session),
            ));
            if recently_removed || (guild_session && has_session) {
                self.voice_session_replaced(cx);
            }
            return;
        }
        if kind.starts_with("guild_soundboard_sound_") {
            let guild = crate::wire::id(&data["guild_id"]);
            if guild.is_some() && self.voice.board.loaded.is_some() {
                if kind == "guild_soundboard_sound_delete" {
                    if let Some(id) = crate::wire::id(&data["sound_id"]) { self.voice.sounds.retain(|s| s.id != id); }
                } else if let Ok(sound) = serde_json::from_value::<crate::rest::types::soundboard::GuildSound>(data["sound"].clone()) {
                    self.voice.sounds.retain(|s| s.id != sound.id);
                    self.voice.sounds.push(sound);
                }
                cx.notify();
            }
            return;
        }
        if self.voice.status == VoiceStatus::Idle {
            return;
        }
        if kind == "voice_server_update" {
            if crate::wire::id(&data["guild_id"]) != self.voice.guild_id {
                return;
            }
            if let Some(channel) = crate::wire::id(&data["channel_id"]) {
                if Some(channel) != self.voice.channel_id {
                    return;
                }
            }
            let permissions = &data["permissions"];
            if self.voice.stage_saved_mute.is_some() && self.voice.engine.is_some() { return; }
            self.voice.can_speak = permissions["can_speak"].as_bool().unwrap_or(self.voice.can_speak);
            self.voice.can_video = permissions["can_video"].as_bool().unwrap_or(self.voice.can_video);
            self.voice.can_stream = permissions["can_stream"].as_bool().unwrap_or(self.voice.can_stream);
            let vad_changed = permissions["can_use_vad"].as_bool().is_some_and(|allowed| {
                std::mem::replace(&mut self.voice.vad_denied, !allowed) == allowed
            });
            if vad_changed && self.voice.engine.is_some() {
                self.voice.ptt_release = None;
                self.deactivate_ptt(cx);
                self.apply_voice_prefs(cx);
            }
            if let Some(engine) = &self.voice.engine {
                if permissions.is_object() {
                    engine.send(engine::Command::Permissions {
                        speak: self.voice.can_speak,
                        video: self.voice.can_video,
                        stream: self.voice.can_stream,
                    });
                }
                return;
            }
            let Some(token) = data["token"].as_str().filter(|s| !s.is_empty()) else {
                return;
            };
            let Some(session) = self.data().map(|d| d.session.clone()) else {
                return;
            };
            let endpoint = data["endpoint"]
                .as_str()
                .filter(|s| !s.contains("://livekit:") && (s.starts_with("wss://") || s.starts_with("ws://")))
                .map(str::to_owned)
                .unwrap_or_else(|| {
                    crate::platform::env_endpoint("JUBBIO_LIVEKIT_URL", "wss://livekit.jubbio.com")
                });
            self.start_voice_engine(endpoint, token.to_string(), session, data["e2ee_enabled"].as_bool() == Some(true), cx);
        } else if kind == "voice_user_moved_self" {
            // `voice_user_moved_self`: a moderator moved us; the token of the target channel comes with the event
            let (Some(guild), Some(target)) = (crate::wire::id(&data["guild_id"]), crate::wire::id(&data["target_channel_id"])) else { return };
            let Some(token) = data["token"].as_str().filter(|token| !token.is_empty()) else { return };
            if self.voice.guild_id.as_deref() != Some(guild.as_str()) {
                return;
            }
            let Some(session) = self.data().map(|d| d.session.clone()) else { return };
            let endpoint = data["livekit_url"]
                .as_str()
                .filter(|url| !url.contains("://livekit:") && (url.starts_with("wss://") || url.starts_with("ws://")))
                .map(str::to_owned)
                .unwrap_or_else(|| crate::platform::env_endpoint("JUBBIO_LIVEKIT_URL", "wss://livekit.jubbio.com"));
            let name = self
                .server
                .as_ref()
                .and_then(|server| match &server.channels {
                    crate::home::Fetch::Ready(categories) => categories.iter().flat_map(|category| category.channels.iter()).find(|channel| channel.id == target).map(|channel| channel.name.clone()),
                    _ => None,
                })
                .unwrap_or_default();
            self.voice.move_wait = None;
            self.voice.drop_engine();
            let vad_denied = self.voice.vad_denied;
            self.voice_prepare_join(guild, target, name);
            self.voice.vad_denied = data["permissions"]["can_use_vad"].as_bool().map_or(vad_denied, |allowed| !allowed);
            self.start_voice_engine(endpoint, token.to_owned(), session, data["e2ee_enabled"].as_bool() == Some(true), cx);
            self.voice_join_timeout(cx);
        } else if kind == "voice_state_update"
            && (crate::wire::id(&data["user_id"]) == self.me_id() || data["error"].is_string())
        {
            if crate::wire::id(&data["guild_id"]).is_some_and(|g| Some(g) != self.voice.guild_id) {
                return;
            }
            if data.get("channel_id").is_some_and(Value::is_null) {
                // The explicit leave from a channel switch can arrive after the next local join starts.
                if let Some(error) = data["error"].as_str().filter(|error| !error.is_empty()) {
                    if self.voice.status != VoiceStatus::Joining { return; }
                    self.voice.permission = Some(match error {
                        "missing_connect_permission" => {
                            PermissionKind::Connect
                        }
                        "voice_channel_full" => PermissionKind::ChannelFull,
                        _ => {
                            self.leave_voice_with(false, cx);
                            self.toast(crate::auth::ToastKind::Error, crate::i18n::tr("voiceReconnect.joinFailed"), "", cx);
                            return;
                        }
                    });
                }
                if data["error"].is_string() {
                    self.leave_voice_with(false, cx);
                } else if self.voice.status != VoiceStatus::Joining {
                    self.finish_voice_removal(cx);
                }
            } else if data["mute"].as_bool() == Some(true) || data["deaf"].as_bool() == Some(true) {
                self.voice.self_mute = true;
                self.send_voice_state(cx);
                // a held push-to-talk key must not keep a moderator-muted microphone open
                self.voice.ptt_release = None;
                self.deactivate_ptt(cx);
            }
        }
    }
    pub(crate) fn toggle_voice_video(&mut self, screen: bool, cx: &mut Context<Self>) {
        if self.voice.status != VoiceStatus::Joined {
            return;
        }
        // React `guardVoiceModeration('voice.camera' | 'voice.stream')`: starting is refused, stopping is not
        let running = if screen { self.voice.snapshot.screen } else { self.voice.snapshot.camera };
        if !running {
            let guild = self.voice.guild_id.clone();
            if !self.guard_voice_moderation(if screen { "voice.stream" } else { "voice.camera" }, guild.as_deref(), cx) {
                return;
            }
        }
        if let Some(engine) = &self.voice.engine {
            let active = if screen {
                self.voice.snapshot.screen
            } else {
                self.voice.snapshot.camera
            };
            if active {
                engine.send(engine::Command::StopVideo { screen });
            } else if (screen && self.voice.snapshot.server_stream_blocked)
                || (!screen && self.voice.snapshot.server_video_blocked)
            {
                self.voice.permission = Some(if screen {
                    PermissionKind::ServerStreamDisabled
                } else {
                    PermissionKind::ServerVideoDisabled
                });
            } else if if screen {
                self.voice.can_stream
            } else {
                self.voice.can_video
            } {
                if screen {
                    // `onOpenScreenModal`: the source picker comes first; its quality key opens the quality dialog.
                    self.voice.picker = Some(true);
                    self.voice.picker_tab = ui::PickerTab::Applications;
                    self.voice.picker_selected = None;
                    engine.send(engine::Command::Sources);
                    self.prepare_share_sound(cx);
                    self.load_voice_thumbnails(cx);
                    self.fetch_voice_policy(cx);
                } else {
                    // The camera asks for its quality first, then picks the device.
                    self.start_voice_quality(false, cx);
                }
                cx.notify();
                return;
            } else {
                self.voice.permission = Some(if screen {
                    PermissionKind::Stream
                } else {
                    PermissionKind::Video
                });
            }
        }
        cx.notify();
    }
    /// Captures one still per screen and window on a worker thread and shows each on its picker tile as it arrives, so
    /// opening the picker never waits on the capture (the web's desktop picker thumbnails).
    pub(crate) fn load_voice_thumbnails(&mut self, cx: &mut Context<Self>) {
        self.voice.thumbs.clear();
        let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel::<(String, capture::Thumb)>();
        let spawned = std::thread::Builder::new().name("jubbio-thumbs".into()).spawn(move || {
            capture::thumbnails(|key, thumb| {
                let _ = tx.send((key, thumb));
            });
        });
        if spawned.is_err() {
            return;
        }
        self.voice.thumb_task = Some(cx.spawn(async move |this, cx| {
            while let Some((key, thumb)) = rx.recv().await {
                let Some(pixels) = image::RgbaImage::from_raw(thumb.width, thumb.height, thumb.bgra) else { continue };
                let picture = std::sync::Arc::new(gpui::RenderImage::new([image::Frame::new(pixels)]));
                if this
                    .update(cx, |this, cx| {
                        this.voice.thumbs.insert(key, picture);
                        cx.notify();
                    })
                    .is_err()
                {
                    break;
                }
            }
        }));
    }
    /// Drops the picker stills (and stops a capture still in flight from delivering).
    pub(crate) fn clear_voice_thumbnails(&mut self) {
        self.voice.thumbs.clear();
        self.voice.thumb_task = None;
    }
    /// Opens the camera/screen quality dialog from the control bar.
    pub(crate) fn start_voice_quality(&mut self, screen: bool, cx: &mut Context<Self>) {
        if self.voice.status != VoiceStatus::Joined {
            return;
        }
        self.open_quality_picker(screen, false, cx);
    }

    /// Open from Nexus without joining a channel, starting capture or changing an ongoing call.
    pub(crate) fn nexus_quality_preferences(&mut self, screen: bool, cx: &mut Context<Self>) {
        self.voice.policy = None;
        self.open_quality_picker(screen, true, cx);
    }

    fn open_quality_picker(&mut self, screen: bool, preferences_only: bool, cx: &mut Context<Self>) {
        let presets = QualitySetting::presets(screen);
        self.voice.quality_preferences_only = preferences_only;
        self.voice.quality = Some(screen);
        let stored = quality_prefs::load(screen);
        if screen {
            let selection = self.voice.snapshot.screen_limits.filter(|_| !preferences_only).map(|l| QualitySetting {
                width: l.width, height: l.height, fps: l.fps, bitrate: l.bitrate,
            }).unwrap_or_else(|| QualitySetting::saved_screen(stored));
            let preset = QualitySetting::screen_preset(selection.height, selection.fps, stored);
            self.voice.quality_draft = selection;
            self.voice.quality_custom = preset.is_none();
            self.voice.quality_preset = preset.unwrap_or(1);
            self.fetch_voice_policy(cx);
            cx.notify();
            return;
        }
        match stored {
            Some(quality_prefs::Stored::Custom { height, fps }) => {
                let mut draft = self.voice.camera_setting;
                draft.height = height;
                draft.fps = fps;
                self.voice.quality_draft = draft;
                self.voice.quality_custom = true;
                self.voice.quality_preset = 1;
            }
            Some(quality_prefs::Stored::Preset(index)) if index < presets.len() => {
                self.voice.quality_draft = presets[index];
                self.voice.quality_custom = false;
                self.voice.quality_preset = index;
            }
            _ => {
                self.voice.quality_draft = presets[1];
                self.voice.quality_custom = false;
                self.voice.quality_preset = 1;
            }
        }
        self.fetch_voice_policy(cx);
        cx.notify();
    }
    /// Hides the quality dialog without changing capture.
    pub(crate) fn close_voice_quality(&mut self, cx: &mut Context<Self>) {
        self.voice.quality = None;
        self.voice.quality_preferences_only = false;
        cx.notify();
    }
    /// `handleApply` of the quality dialogs: the policy caps what is applied, the choice is remembered, and the camera
    /// goes on to the device picker (the screen-share dialog just closes, like the web's `onClose()`).
    pub(crate) fn apply_voice_quality(&mut self, cx: &mut Context<Self>) {
        let Some(screen) = self.voice.quality else { return };
        let action = if screen { "voice.stream" } else { "voice.camera" };
        let guild = self.voice.guild_id.clone();
        if !self.voice.quality_preferences_only && !self.guard_voice_moderation(action, guild.as_deref(), cx) { return; }
        let (max_height, max_fps, max_kbps) = self.voice_policy_caps(screen);
        let presets = QualitySetting::presets(screen);
        let draft = self.voice.quality_draft;
        let mut settings;
        if self.voice.quality_custom {
            let height = i64::from(draft.height).min(max_height.max(2));
            let fps = i64::from(draft.fps).min(max_fps.max(1));
            let bitrate = if screen { modals::calculate_bitrate(height, fps) } else { (height as f64 * fps as f64 * 0.06).round() as i64 }.min(max_kbps);
            settings = QualitySetting { width: 0, height: height as u32, fps: fps as u32, bitrate: bitrate.max(1) as u32 };
            quality_prefs::save(screen, quality_prefs::Stored::Custom { height: height as u32, fps: fps as u32 });
        } else {
            let index = self.voice.quality_preset.min(presets.len() - 1);
            let preset = presets[index];
            let height = i64::from(preset.height).min(max_height.max(2));
            let fps = i64::from(preset.fps).min(max_fps.max(1));
            let bitrate = i64::from(preset.bitrate).min(max_kbps);
            settings = QualitySetting { width: 0, height: height as u32, fps: fps as u32, bitrate: bitrate.max(1) as u32 };
            quality_prefs::save(screen, quality_prefs::Stored::Preset(index));
        }
        settings.width = ((settings.height as f32 * 16.0 / 9.0) as u32).max(2);
        if screen { self.voice.screen_setting = settings; } else { self.voice.camera_setting = settings; }
        if self.voice.quality_preferences_only {
            self.close_voice_quality(cx);
            return;
        }
        if let Some(engine) = &self.voice.engine {
            if let Some(limits) = settings.limits() {
                engine.send(engine::Command::Quality { screen, limits });
            }
        }
        self.voice.quality = None;
        if !screen && !self.voice.snapshot.camera {
            self.open_camera_picker(cx);
        }
        cx.notify();
    }
    /// Screen-share policy for the quality dialog's locked presets (web `useScreenSharePolicy`).
    fn fetch_voice_policy(&mut self, cx: &mut Context<Self>) {
        if self.voice.policy.is_some() {
            return;
        }
        let Some(session) = self.data().map(|d| d.session.clone()) else { return };
        let guild = self.voice.guild_id.clone();
        let work = cx.background_spawn(async move {
            let api = crate::app_api::AppApi::for_session(session, 0)?;
            crate::rest::services::voice::screen_share_policy::fetch_screen_share_policy(&api, guild.as_deref(), Some(true))
        });
        cx.spawn(async move |this, cx| {
            if let Ok(policy) = work.await {
                let _ = this.update(cx, |this, cx| {
                    this.voice.policy = Some(policy);
                    cx.notify();
                });
            }
        })
        .detach();
    }
    pub(crate) fn toggle_voice_stats(&mut self, cx: &mut Context<Self>) {
        self.voice.stats_open = !self.voice.stats_open;
        self.voice.stats_history = Default::default();
        cx.notify();
    }
    /// Rejoins after a transport failure (React `VoiceReconnectModal` "Reconnect").
    /// Starts over with a new token after an unexpected disconnect of a guild channel, retrying after
    /// 1, 2 and 4 seconds (React `useTokenRefresh`). False when this session cannot be rejoined: it never
    /// connected, or it is a call.
    fn rejoin_voice(&mut self, cx: &mut Context<Self>) -> bool {
        let guild = self.voice.guild_id.clone().filter(|guild| !guild.starts_with("dm-call-"));
        let session = self.data().map(|data| data.session.clone());
        let (Some(guild), Some(channel), Some((endpoint, encrypted)), Some(session)) =
            (guild, self.voice.channel_id.clone(), self.voice.link.clone(), session)
        else {
            return false;
        };
        // cleared until the new session connects, so one that never does ends in the dialog
        if self.voice.connected_at.take().is_none() {
            // A rejected initial token needs one fresh credential, not retries
            // of the same invalid token. Never loop indefinitely on a denial.
            if !engine::retry_initial_auth(self.voice.snapshot.authentication_failed, &mut self.voice.initial_auth_retry) {
                return false;
            }
        }
        self.voice.status = VoiceStatus::Reconnecting;
        self.voice.ptt_active = false;
        self.voice.ptt_release = None;
        self.voice.rejoin = Some(cx.spawn(async move |this, cx| {
            for delay in [0, 1, 2, 4] {
                cx.background_executor().timer(Duration::from_secs(delay)).await;
                let (api_session, guild, channel) = (session.clone(), guild.clone(), channel.clone());
                let answer = cx
                    .background_spawn(async move {
                        crate::app_api::AppApi::for_session(api_session, 0)
                            .and_then(|api| crate::rest::voice::generate_livekit_token(&api, &guild, &channel))
                    })
                    .await;
                let token = match answer {
                    Ok(answer) if !answer.token.is_empty() => answer.token,
                    Ok(_) => {
                        crate::diagnostics::record("voice: rejoin token response was empty");
                        continue;
                    }
                    Err(error) => {
                        crate::diagnostics::record(&format!("voice: rejoin token request failed: status={:?} code={:?}", error.status, error.code));
                        continue;
                    }
                };
                let _ = this.update(cx, |this, cx| {
                    this.voice.sound_seen = 0;
                    this.voice.watch.clear();
                    this.start_voice_engine(endpoint, token, session, encrypted, cx);
                });
                return;
            }
            let _ = this.update(cx, |this, cx| {
                this.voice.reconnect = true;
                cx.notify();
            });
        }));
        cx.notify();
        true
    }
    pub(crate) fn reconnect_voice(&mut self, cx: &mut Context<Self>) {
        let (Some(guild), Some(channel), name) = (
            self.voice.guild_id.clone(),
            self.voice.channel_id.clone(),
            self.voice.channel_name.clone().unwrap_or_default(),
        ) else {
            self.voice.reconnect = false;
            cx.notify();
            return;
        };
        self.voice.reconnect = false;
        if guild.starts_with("dm-call-") {
            // a call has its own endpoint for a fresh token (`reconnectCall`)
            self.dm_call_reconnect(cx);
            return;
        }
        self.leave_voice(cx);
        self.start_voice_join(guild, channel, name, cx);
    }
    /// "Go to channel": opens the page of the voice channel the user is in.
    pub(crate) fn open_voice_media(&mut self, cx: &mut Context<Self>) {
        let (Some(guild), Some(channel)) = (self.voice.guild_id.clone(), self.voice.channel_id.clone()) else { return };
        if guild.starts_with("dm-call-") {
            // `navigate_to_voice_channel` of a call: the DM it belongs to
            self.open_dm_by_channel(&channel, cx);
            return;
        }
        if let Some(index) = self.data().and_then(|data| data.guilds.iter().position(|g| g.id == guild)) {
            let open_guild = self.server.as_ref().and_then(|state| self.data().and_then(|data| data.guilds.get(state.guild)).map(|g| g.id.clone()));
            if open_guild.as_deref() != Some(guild.as_str()) {
                self.select_by_user(Some(index), cx);
            }
            self.open_channel_by_user(channel, cx);
        }
        cx.notify();
    }
    // -----------------------------------------------------------------------
    // Voice preferences: engine/hook application and the user-panel quick menu.
    // -----------------------------------------------------------------------

    /// Pushes the current prefs into the live session and the global hook.
    pub(crate) fn apply_voice_prefs(&mut self, cx: &mut Context<Self>) {
        self.refresh_board_levels();
        let devices = (
            self.voice.prefs.input_device.clone(),
            self.voice.prefs.output_device.clone(),
        );
        let devices_changed = devices != self.voice.applied_devices;
        if let Some(engine) = &self.voice.engine {
            engine.send(engine::Command::InputMode {
                push_to_talk: self.voice.ptt_mode(),
            });
            engine.send(engine::Command::Processing {
                noise_suppression: self.voice.prefs.noise_suppression,
            auto_gain: self.voice.prefs.auto_gain,
            input_sensitivity: self.voice.prefs.input_sensitivity,
                input_volume: self.voice.prefs.input_volume,
            });
            if devices_changed {
                engine.send(engine::Command::Devices {
                    input: devices.0.clone(),
                    output: devices.1.clone(),
                });
            }
            if self.voice.ptt_active {
                engine.send(engine::Command::PushToTalk(true));
            }
        }
        if devices_changed {
            self.voice.applied_devices = devices;
        }
        self.sync_voice_hook(cx);
        cx.notify();
    }

    /// Enables the hook only while connected (React passes the key filters per channel) and keeps the
    /// PTT binding inactive in voice-activity mode.
    pub(crate) fn sync_voice_hook(&mut self, cx: &mut Context<Self>) {
        let joined = matches!(self.voice.status, VoiceStatus::Joined | VoiceStatus::Reconnecting);
        let overlay = self.overlay_shortcut_combo();
        let filters = if joined {
            crate::os::global_hook::Filters {
                ptt: (self.voice.ptt_mode() && self.voice.can_speak)
                    .then(|| self.voice.prefs.ptt_key.clone())
                    .flatten(),
                mute: self.voice.prefs.mute_key.clone(),
                deafen: self.voice.prefs.deafen_key.clone(),
                overlay,
            }
        } else {
            crate::os::global_hook::Filters { overlay, ..Default::default() }
        };
        if self.voice.hook.is_none() && self.voice.hook_task.is_none() && !filters.is_empty() {
            let (hook, mut events) = crate::os::global_hook::start();
            self.voice.hook = Some(hook);
            self.voice.hook_task = Some(cx.spawn(async move |this, cx| {
                while let Some(event) = events.recv().await {
                    if this
                        .update(cx, |this, cx| this.on_voice_hook_event(event, cx))
                        .is_err()
                    {
                        break;
                    }
                }
            }));
        }
        if let Some(hook) = &self.voice.hook {
            hook.set_filters(filters);
        }
    }

    fn on_voice_hook_event(&mut self, event: crate::os::global_hook::Event, cx: &mut Context<Self>) {
        use crate::os::global_hook::Event;
        match event {
            Event::Ptt(true) => self.activate_ptt(cx),
            Event::Ptt(false) => self.release_ptt(cx),
            // React disables the mute toggle while PTT owns the microphone (`isPTTMode && inChannel`).
            Event::Mute => {
                if !(self.voice.ptt_mode() && self.voice.status == VoiceStatus::Joined) {
                    self.toggle_self_mute(cx);
                }
            }
            Event::Deafen => self.toggle_self_deaf(cx),
            Event::Overlay => self.overlay_toggle(cx),
            #[cfg(target_os = "linux")]
            Event::PortalStatusChanged => cx.notify(),
        }
    }

    fn activate_ptt(&mut self, cx: &mut Context<Self>) {
        let guild = self.voice.guild_id.clone();
        if !self.voice_moderation_allowed("voice.speak", guild.as_deref()) { return; }
        if self.voice.status != VoiceStatus::Joined
            || !self.voice.ptt_mode()
            || self.voice.self_deaf
            || self.voice.snapshot.server_muted
        {
            return;
        }
        // A new press cancels a pending release; the microphone is still open then.
        self.voice.ptt_release = None;
        if self.voice.ptt_active {
            return;
        }
        self.voice.ptt_active = true;
        if let Some(engine) = &self.voice.engine {
            engine.send(engine::Command::PushToTalk(true));
        }
        if self.voice.prefs.ptt_sound {
            sfx::play(true, self.voice.prefs.ptt_sound_volume);
        }
        cx.notify();
    }

    /// Release delay (React `pttReleaseDelay`): keep the mic open for the configured time.
    fn release_ptt(&mut self, cx: &mut Context<Self>) {
        if !self.voice.ptt_active {
            return;
        }
        let delay = u64::from(self.voice.prefs.ptt_release_delay);
        if delay == 0 {
            self.deactivate_ptt(cx);
            return;
        }
        self.voice.ptt_release = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(Duration::from_millis(delay)).await;
            let _ = this.update(cx, |this, cx| {
                if this.voice.ptt_active {
                    this.deactivate_ptt(cx);
                }
            });
        }));
    }

    fn deactivate_ptt(&mut self, cx: &mut Context<Self>) {
        if !self.voice.ptt_active {
            return;
        }
        self.voice.ptt_active = false;
        if let Some(engine) = &self.voice.engine {
            engine.send(engine::Command::PushToTalk(false));
        }
        if self.voice.prefs.ptt_sound {
            sfx::play(false, self.voice.prefs.ptt_sound_volume);
        }
        cx.notify();
    }

    /// React re-enumerates `mediaDevices` every time the dropdown opens.
    pub(crate) fn refresh_voice_devices(&mut self, cx: &mut Context<Self>) {
        self.voice.devices = Some(crate::home::Fetch::Loading);
        let work = cx.background_spawn(async move { devices::enumerate() });
        cx.spawn(async move |this, cx| {
            let result = work.await;
            let _ = this.update(cx, |this, cx| {
                this.voice.devices = Some(match result {
                    Ok(devices) => crate::home::Fetch::Ready(devices),
                    Err(()) => crate::home::Fetch::Failed(String::new()),
                });
                // The open quick menu was built before the ADM answered; fill in its device submenus.
                if this
                    .open_menu
                    .as_ref()
                    .is_some_and(|open| matches!(open.owner, crate::menus::Owner::VoiceQuick))
                {
                    let entries = this.voice_device_menu_entries();
                    let menu = this.open_menu.as_ref().map(|open| open.menu.clone());
                    if let Some(menu) = menu {
                        menu.update(cx, |menu, cx| menu.set_entries(entries, cx));
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }


    /// Device pick from the user panel (React `switchActiveDevice`): saved immediately, applied live.
    /// The noise-suppression key of the user panel: saved like the settings page does, then applied to the call.
    pub(crate) fn set_voice_noise_suppression(&mut self, on: bool, cx: &mut Context<Self>) {
        self.voice.prefs.noise_suppression = on;
        self.apply_voice_prefs(cx);
        let mut patch = crate::rest::settings_model::VoiceSettingsPatch::default();
        patch.noise_suppression = Some(on);
        self.persist_voice_patch(patch, cx);
    }
    pub(crate) fn set_voice_device(&mut self, input: bool, id: String, cx: &mut Context<Self>) {
        if input {
            self.voice.prefs.input_device = id;
        } else {
            self.voice.prefs.output_device = id;
        }
        let (input_device, output_device) = (
            self.voice.prefs.input_device.clone(),
            self.voice.prefs.output_device.clone(),
        );
        prefs::save_devices(&input_device, &output_device);
        self.apply_voice_prefs(cx);
        let mut patch = crate::rest::settings_model::VoiceSettingsPatch::default();
        patch.input_device = Some(input_device);
        patch.output_device = Some(output_device);
        self.persist_voice_patch(patch, cx);
    }

    /// Writes the voice patch and mirrors it into `me.settings`; failures surface as a toast.
    pub(crate) fn persist_voice_patch(
        &mut self,
        patch: crate::rest::settings_model::VoiceSettingsPatch,
        cx: &mut Context<Self>,
    ) {
        let prefs = self.voice.prefs.clone();
        if let Some(data) = self.data_mut() {
            prefs.write_settings(&mut data.me.settings);
        }
        let Some(session) = self.data().map(|data| data.session.clone()) else { return };
        cx.spawn(async move |this, cx| {
            let work = cx.background_spawn(async move {
                let api = crate::app_api::AppApi::for_session(session, 0)?;
                crate::rest::settings::update_voice_settings(&api, patch)
            });
            if work.await.is_err() {
                let _ = this.update(cx, |this, cx| {
                    this.toast(
                        crate::auth::ToastKind::Error,
                        &crate::i18n::tr("voice.saveFailed"),
                        "",
                        cx,
                    );
                });
            }
        })
        .detach();
    }

    /// React `BlockedUserInVoiceModal`: once per join, warn when a blocked user is in the room.
    fn check_blocked_in_voice(&mut self, cx: &mut Context<Self>) {
        if self.voice.blocked_checked || self.voice.blocked_dismissed || self.voice.blocked.is_some() {
            return;
        }
        self.voice.blocked_checked = true;
        let (Some(guild), Some(channel)) = (self.voice.guild_id.clone(), self.voice.channel_id.clone()) else {
            return;
        };
        let blocked: Vec<String> = self
            .voice_participants(&guild, &channel)
            .into_iter()
            .filter(|person| self.stores.blocked_users.contains_key(&person.user_id))
            .map(|person| if person.name.is_empty() { person.user_id } else { person.name })
            .collect();
        if !blocked.is_empty() {
            self.voice.blocked = Some(blocked);
            self.voice.blocked_remember = false;
            cx.notify();
        }
    }
    pub(crate) fn dismiss_blocked_in_voice(&mut self, dont_show_again: bool, cx: &mut Context<Self>) {
        self.voice.blocked = None;
        if dont_show_again {
            self.voice.blocked_dismissed = true;
        }
        cx.notify();
    }
    /// Stream thumbnails for participants who publish a preview (web `StreamPreviewImage`).
    pub(crate) fn start_voice_previews(&mut self, cx: &mut Context<Self>) {
        if self.voice.preview_task.is_some() {
            return;
        }
        let Some(session) = self.data().map(|d| d.session.clone()) else { return };
        self.voice.previews.clear();
        self.voice.preview_task = Some(cx.spawn(async move |this, cx| loop {
            let tick = this
                .update(cx, |this, _| {
                    if this.voice.status == VoiceStatus::Idle || !this.voice.media_open {
                        return None;
                    }
                    let guild = this.voice.guild_id.clone()?;
                    let channel = this.voice.channel_id.clone()?;
                    let users: Vec<String> = this
                        .voice_participants(&guild, &channel)
                        .into_iter()
                        .filter(|person| person.streaming)
                        .map(|person| person.user_id)
                        .collect();
                    Some((guild, channel, users))
                })
                .ok()
                .flatten();
            if let Some((guild, channel, users)) = tick {
                for user in users {
                    let Some(user_id) = user.parse::<i64>().ok() else { continue };
                    let (session, guild, channel) = (session.clone(), guild.clone(), channel.clone());
                    let bytes = cx
                        .background_spawn(async move {
                            let api = crate::app_api::AppApi::for_session(session, 0).ok()?;
                            crate::rest::stream_preview::get(&api, &guild, &channel, user_id).ok()
                        })
                        .await;
                    let Some(bytes) = bytes else { continue };
                    let image = image::load_from_memory(&bytes).ok().map(|image| {
                        let rgba = image.to_rgba8();
                        std::sync::Arc::new(gpui::RenderImage::new([image::Frame::new(rgba)]))
                    });
                    if let Some(image) = image {
                        let _ = this.update(cx, |this, cx| {
                            this.voice.previews.insert(user, image);
                            cx.notify();
                        });
                    }
                }
            }
            cx.background_executor().timer(Duration::from_secs(5)).await;
        }));
    }
    /// Other voice channels of the session's guild, for the participant "move to" submenu.
    fn voice_move_targets(&self) -> Vec<crate::ui::MenuEntry> {
        let Some(guild) = &self.voice.guild_id else { return Vec::new() };
        let channel = self.voice.channel_id.clone().unwrap_or_default();
        self.known_channels(guild)
            .unwrap_or_default()
            .into_iter()
            .flat_map(|category| category.channels)
            .filter(|entry| matches!(entry.channel_type.as_str(), "voice" | "stage") && entry.id != channel)
            .map(|entry| {
                crate::ui::MenuEntry::item(format!("voice-move:{}", entry.id), entry.name)
                    .icon(crate::server::channel_type_icon(&entry.channel_type))
            })
            .collect()
    }
    /// Right-click menu of a voice participant tile (React `CustomParticipantTile`).
    pub(crate) fn open_voice_tile_menu(
        &mut self,
        user_id: String,
        screen: bool,
        at: gpui::Point<gpui::Pixels>,
        window: &mut gpui::Window,
        cx: &mut Context<Self>,
    ) {
        let Some(entries) = self.voice_tile_menu_entries(&user_id, screen) else { return };
        self.show_menu(crate::menus::Owner::VoiceTile(user_id, screen), entries, Vec::new(), at, window, cx);
    }

    /// The rows of a participant tile's menu (`ContextMenuContent` of `CustomParticipantTile`).
    pub(crate) fn voice_tile_menu_entries(&mut self, user_id: &str, screen: bool) -> Option<Vec<crate::ui::MenuEntry>> {
        use crate::ui::MenuEntry;
        let user_id = user_id.to_owned();
        let guild = self.voice.guild_id.clone().or_else(|| self.open_voice_scope().map(|(guild, _, _)| guild))?;
        let is_me = self.me_id().as_deref() == Some(user_id.as_str());
        let access = self.resolved_guild_access(&guild);
        let can_mute = !is_me
            && (access.owner
                || crate::permissions::has(access.bits, crate::permissions::MUTE_MEMBERS));
        let can_kick = !is_me
            && (access.owner
                || crate::permissions::has(access.bits, crate::permissions::MOVE_MEMBERS));
        let mut entries = vec![
            MenuEntry::item(
                "voice-profile",
                crate::i18n::tr("friends.showProfile"),
            )
            .icon("icons/solar-user-bold-duotone.svg"),
        ];
        if self.voice_tile_has_remote_video(&user_id, screen) {
            // `hasVideo && isSubscribed && !isLocal`: the statistics of the stream we receive
            entries.push(MenuEntry::item("voice-stats", crate::i18n::tr("server.streamStats")).icon("icons/lucide-bar-chart-3.svg"));
        }
        if screen {
            entries.push(MenuEntry::separator());
            let watching = self.voice.watch.contains(&user_id);
            entries.push(
                MenuEntry::item(
                    if watching { "voice-unwatch" } else { "voice-watch" },
                    crate::i18n::tr(if watching { "server.stopWatching" } else { "voice.watchStream" }),
                )
                .icon("icons/solar-screencast-2-bold.svg"),
            );
        }
        if !is_me {
            // the volume of this person's microphone, or of the stream sound on a stream tile (0–200 %)
            let volume = volume_prefs::get(&user_id, screen);
            let percent = (volume * 100.0).round();
            entries.push(MenuEntry::separator());
            entries.push(MenuEntry::slider(
                "voice-volume",
                if screen { crate::i18n::tr("voice.streamAudio").to_string() } else { crate::i18n::tr("voice.micVolume").to_owned() },
                crate::ui::MenuSlider {
                    glyph: if screen { "icons/solar-screencast-bold-duotone.svg" } else { "icons/solar-microphone-bold-duotone.svg" },
                    glyph_color: if screen { crate::theme::Theme::accent_primary_text() } else { crate::theme::Theme::text_tertiary() },
                    value_text: format!("{percent}%").into(),
                    value: percent,
                    min: 0.0,
                    max: 200.0,
                },
            ));
            let silent = volume == 0.0;
            entries.push(
                MenuEntry::item(
                    if silent { "voice-volume-unmute" } else { "voice-volume-mute" },
                    if silent {
                        crate::i18n::tr(if screen { "voice.unmuteStreamAudio" } else { "voice.unmuteMic" }).to_string()
                    } else if screen {
                        crate::i18n::tr("voice.muteStreamAudio").to_string()
                    } else {
                        crate::i18n::tr("voice.muteMic").to_owned()
                    },
                )
                .icon(if silent { "icons/solar-volume-loud-bold-duotone.svg" } else { "icons/solar-volume-cross-bold-duotone.svg" }),
            );
        }
        if can_mute {
            entries.push(MenuEntry::separator());
            let server_muted = self
                .voice
                .guild_id
                .as_deref()
                .and_then(|guild| self.stores.voice_states.get(guild))
                .and_then(|rows| rows.get(&user_id))
                .is_some_and(|row| row["server_mute"] == true);
            entries.push(MenuEntry::item(
                if server_muted { "voice-server-unmute" } else { "voice-server-mute" },
                crate::i18n::tr(if server_muted { "server.removeServerMute" } else { "server.applyServerMute" }),
            )
            .icon("icons/solar-microphone-bold-duotone.svg"));
        }
        if can_kick {
            entries.push(
                MenuEntry::item("voice-kick", crate::i18n::tr("server.kickFromVoice"))
                    .icon("icons/solar-user-cross-bold.svg")
                    .destructive(),
            );
            let targets = self.voice_move_targets();
            if !targets.is_empty() {
                entries.push(
                    MenuEntry::item("voice-move", crate::i18n::tr("server.moveToChannel"))
                        .icon("icons/lucide-arrow-right.svg")
                        .submenu(targets),
                );
            }
        }
        if can_mute || can_kick {
            entries.push(MenuEntry::separator());
            entries.push(MenuEntry::item("voice-moderate", crate::i18n::tr("server.memberModeration"))
                .icon("icons/solar-shield-bold-duotone.svg"));
        }
        if self.message_developer_mode() {
            entries.push(MenuEntry::separator());
            entries.push(
                MenuEntry::item("voice-copy-id", crate::i18n::tr("server.copyParticipantId"))
                    .icon("icons/solar-copy-bold-duotone.svg"),
            );
        }
        Some(entries)
    }

    /// The slider row of the tile menu moved: the volume applies at once and is remembered.
    pub(crate) fn voice_tile_slider(&mut self, user: String, screen: bool, action: &str, value: f32, menu: &gpui::Entity<crate::ui::Menu>, cx: &mut Context<Self>) {
        if action != "voice-volume" {
            return;
        }
        self.set_participant_volume(&user, screen, (value / 100.0).clamp(0.0, 2.0));
        if let Some(entries) = self.voice_tile_menu_entries(&user, screen) {
            menu.update(cx, |menu, cx| menu.refresh_entries(entries, cx));
        }
        cx.notify();
    }

    /// Applies and saves the volume of a participant's microphone or stream sound.
    pub(crate) fn set_participant_volume(&mut self, user: &str, stream: bool, volume: f32) {
        volume_prefs::set(user, stream, volume);
        if !stream { self.refresh_board_levels(); }
        if let Some(engine) = &self.voice.engine {
            engine.send(engine::Command::Volume { identity: user.to_owned(), stream, volume });
        }
    }
    pub(crate) fn voice_tile_picked(&mut self, user_id: String, screen: bool, action: &str, cx: &mut Context<Self>) {
        let (Some(guild), Some(channel)) = (self.voice.guild_id.clone(), self.voice.channel_id.clone()) else {
            return;
        };
        if let Some(user) = user_id.parse::<i64>().ok() {
            if action == "voice-moderate" {
                let access = self.resolved_guild_access(&guild);
                if self.me_id().as_deref() != Some(user_id.as_str())
                    && (access.owner || crate::permissions::has(access.bits,
                        crate::permissions::MUTE_MEMBERS | crate::permissions::MOVE_MEMBERS)) {
                    self.open_guild_member_moderation(guild, user, cx);
                }
                return;
            }
            if action == "voice-profile" {
                let is_me = self.me_id().as_deref() == Some(user_id.as_str());
                let bot = self.stores.users.get(&user_id).is_some_and(|row| row["is_bot"] == true || row["bot"] == true);
                self.open_profile_modal_for(user, bot, is_me, cx);
                return;
            }
        }
        if action == "voice-volume-mute" || action == "voice-volume-unmute" {
            // `onMuteLocally` / `onUnmuteLocally`: silent, or back to 100 %
            self.set_participant_volume(&user_id, screen, if action == "voice-volume-mute" { 0.0 } else { 1.0 });
            cx.notify();
            return;
        }
        if action == "voice-stats" {
            let name = self.stores.users.get(&user_id).and_then(|row| row["display_name"].as_str().or(row["username"].as_str())).unwrap_or(&user_id).to_owned();
            self.voice.stream_stats = Some((user_id, screen, name));
            cx.notify();
            return;
        }
        if action == "voice-unwatch" {
            // `handleUnsubscribeScreenShare`: this stream and its sound
            let mut watched = self.voice.watch.clone();
            watched.remove(&user_id);
            self.voice_set_watch(watched, cx);
            return;
        }
        if action == "voice-watch" {
            self.open_voice_media(cx);
            // `watchStream` without `additive`: this stream replaces the ones watched before
            self.voice_set_watch(std::iter::once(user_id.clone()).collect(), cx);
            return;
        }
        if action == "voice-copy-id" {
            cx.write_to_clipboard(gpui::ClipboardItem::new_string(user_id));
            self.toast(crate::auth::ToastKind::Success, &crate::i18n::tr("common.copied"), "", cx);
            return;
        }
        let Some(session) = self.data().map(|d| d.session.clone()) else { return };
        let move_to = action.strip_prefix("voice-move:").map(str::to_owned);
        let request = (guild, channel, user_id, action.to_owned(), move_to);
        let work = cx.background_spawn(async move {
            let api = crate::app_api::AppApi::for_session(session, 0)?;
            let (guild, channel, user, action, move_to) = request;
            if let Some(target) = move_to {
                return crate::rest::voice::move_participant(&api, &guild, &channel, &user, &target).map(|_| ());
            }
            match action.as_str() {
                "voice-server-mute" => {
                    crate::rest::voice::update_voice_state(
                        &api,
                        &guild,
                        &channel,
                        &user,
                        &crate::rest::voice::ItemVoiceStateAction::Mute,
                    )
                    .map(|_| ())
                }
                "voice-server-unmute" => crate::rest::voice::update_voice_state(
                    &api,
                    &guild,
                    &channel,
                    &user,
                    &crate::rest::voice::ItemVoiceStateAction::Unmute,
                )
                .map(|_| ()),
                "voice-kick" => crate::rest::voice::kick_participant(&api, &guild, &channel, &user).map(|_| ()),
                _ => Ok(()),
            }
        });
        cx.spawn(async move |this, cx| {
            if work.await.is_err() {
                let _ = this.update(cx, |this, cx| {
                    this.toast(
                        crate::auth::ToastKind::Error,
                        &crate::i18n::tr("server.moveFailedGeneric"),
                        "",
                        cx,
                    );
                });
            }
        })
        .detach();
    }
    /// `VoiceParticipantDuration`: how long a person has been in the room, `MM:SS` (`HH:MM:SS` from an hour on). Your own
    /// time comes from the local connection, the others' from LiveKit or the gateway.
    pub(crate) fn voice_duration_text(&self, guild: &str, channel: &str, user: &str) -> Option<String> {
        let now = chrono::Utc::now().timestamp_millis();
        let local = (self.me_id().as_deref() == Some(user) && self.voice.is_in(channel))
            .then(|| self.voice.connected_at.map(|at| now - at.elapsed().as_millis() as i64))
            .flatten();
        let started = local.or_else(|| self.voice_joined_at_ms(guild, channel, user))?;
        let seconds = ((now - started) / 1000).max(0);
        let (hours, minutes, rest) = (seconds / 3600, seconds / 60 % 60, seconds % 60);
        Some(if hours > 0 { format!("{hours:02}:{minutes:02}:{rest:02}") } else { format!("{minutes:02}:{rest:02}") })
    }

    /// Keeps the one-second clock running while a sidebar draws times; it stops by itself when nothing asks for it.
    pub(crate) fn voice_sidebar_clock(&mut self, cx: &mut Context<Self>) {
        self.voice.sidebar_clock_wanted = Some(std::time::Instant::now());
        self.ensure_voice_clock(cx);
    }

    fn ensure_voice_clock(&mut self, cx: &mut Context<Self>) {
        if self.voice.room_clock.is_some() {
            return;
        }
        self.voice.room_clock = Some(cx.spawn(async move |this, cx| loop {
            cx.background_executor().timer(Duration::from_secs(1)).await;
            let alive = this
                .update(cx, |this, cx| {
                    let wanted = this.voice.connected_at.is_some()
                        || this.voice.sidebar_clock_wanted.is_some_and(|at| at.elapsed() < Duration::from_secs(3));
                    if wanted {
                        cx.notify();
                    } else {
                        this.voice.room_clock = None;
                    }
                    wanted
                })
                .unwrap_or(false);
            if !alive {
                break;
            }
        }));
    }

    /// Fill gaps in the gateway roster only while connected. Never persist these
    /// rows: leaving the room or a LiveKit disconnect must remove them immediately.
    pub(crate) fn guild_voice_roster(&self, guild: &str) -> Option<std::borrow::Cow<'_, std::collections::HashMap<String, serde_json::Value>>> {
        let mut roster = self.stores.voice_states.get(guild).map(std::borrow::Cow::Borrowed);
        let voice = &self.voice;
        if voice.guild_id.as_deref() != Some(guild) || voice.status != VoiceStatus::Joined
            || voice.snapshot.phase != engine::Phase::Connected || guild.starts_with("dm-call-") {
            return roster;
        }
        let Some(channel) = &voice.channel_id else { return roster };
        for (id, member) in voice.snapshot.remote_members.iter() {
            if roster.as_ref().is_some_and(|rows| rows.contains_key(id)) || self.stores.voice_session_ended(&member.sid) {
                continue;
            }
            let rows = roster.get_or_insert_with(|| std::borrow::Cow::Owned(Default::default())).to_mut();
            rows.insert(id.clone(), serde_json::json!({
                "user_id": id, "channel_id": channel, "display_name": member.name,
                "self_mute": voice.snapshot.mics.get(id) == Some(&false),
                "is_streaming": voice.snapshot.media.contains(&(id.clone(), true)),
                "is_video_enabled": voice.snapshot.media.contains(&(id.clone(), false)),
            }));
        }
        roster
    }

    pub(crate) fn voice_avatar(
        &mut self,
        url: Option<&str>,
        name: &str,
        size: f32,
        text: f32,
        speaking: bool,
        cx: &mut Context<Self>,
    ) -> gpui::AnyElement {
        if self.voice.prefs.avatar_animation.playing(speaking) {
            self.avatar_animated(url, name, size, text, cx)
        } else {
            // A non-hoverable row key keeps even pointer hover from starting a frozen GIF.
            self.avatar_in_row("voice-avatar-still", url, name, size, text, None, cx)
        }
    }

    pub(crate) fn voice_participants(&self, guild: &str, channel: &str) -> Vec<VoiceParticipant> {
        let Some(states) = self.guild_voice_roster(guild) else {
            return Vec::new();
        };
        // Gateway rows describe membership. LiveKit and the soundboard report speech
        // independently, and their participant identities only apply to this room.
        let live = self.voice.status == VoiceStatus::Joined
            && self.voice.snapshot.phase == engine::Phase::Connected
            && self.voice.guild_id.as_deref() == Some(guild)
            && self.voice.channel_id.as_deref() == Some(channel);
        let mut out: Vec<_> = states
            .values()
            .filter(|r| crate::wire::id(&r["channel_id"]).as_deref() == Some(channel))
            .map(|row| {
                let user_id = crate::wire::id(&row["user_id"]).unwrap_or_default();
                let stored = self.stores.users.get(&user_id);
                VoiceParticipant {
                    name: row["display_name"]
                        .as_str()
                        .map(str::trim)
                        .filter(|s| !s.is_empty())
                        .or_else(|| row["username"].as_str().filter(|name| !name.is_empty()))
                        .or_else(|| stored.and_then(|u| u["display_name"].as_str()).map(str::trim).filter(|s| !s.is_empty()))
                        .or_else(|| stored.and_then(|u| u["username"].as_str()))
                        .unwrap_or("")
                        .into(),
                    avatar_url: row["avatar_url"]
                        .as_str()
                        .filter(|s| !s.is_empty())
                        .or_else(|| stored.and_then(|u| u["avatar_url"].as_str()))
                        .map(str::to_owned),
                    speaking: live && self.voice.is_speaking(&user_id),
                    user_id,
                    self_mute: row["self_mute"] == true || row["is_muted"] == true || row["server_mute"] == true,
                    self_deaf: row["self_deaf"] == true || row["is_deafened"] == true || row["server_deaf"] == true,
                    streaming: row["is_streaming"] == true || row["self_stream"] == true,
                    video: row["is_video_enabled"] == true || row["self_video"] == true,
                }
            })
            .collect();
        participant_order::alphabetical(&mut out, crate::i18n::language());
        out
    }
}
#[derive(Debug, Clone)]
pub struct VoiceParticipant {
    pub user_id: String,
    pub name: String,
    pub avatar_url: Option<String>,
    pub self_mute: bool,
    pub self_deaf: bool,
    pub streaming: bool,
    pub video: bool,
    pub speaking: bool,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[gpui::test]
    fn audio_bitrate_follows_matching_channel_events_and_ignores_other_rooms(cx: &mut gpui::TestAppContext) {
        let view = cx.new(|cx| HomeView::create(cx, false));
        view.update(cx, |view, cx| {
            view.voice_prepare_join("guild".into(), "channel".into(), "Voice".into());
            view.on_voice_event("channel_updated", &json!({"guild_id":"guild", "channel_id":"channel", "changes":{"bitrate":128000}}), cx);
            assert_eq!(view.voice.audio_bitrate, Some(128000));
            view.on_voice_event("channel_updated", &json!({"guild_id":"other", "channel_id":"channel", "changes":{"bitrate":32000}}), cx);
            assert_eq!(view.voice.audio_bitrate, Some(128000));
            view.on_voice_event("channel_updated", &json!({"guild_id":"guild", "channel_id":"channel", "changes":{"bitrate":0}}), cx);
            assert_eq!(view.voice.audio_bitrate, Some(128000));
            view.voice_prepare_join("guild".into(), "other-channel".into(), "Other".into());
            assert_eq!(view.voice.audio_bitrate, None);
        });
    }

    #[gpui::test]
    fn camera_picker_selects_after_devices_arrive_and_keeps_a_valid_selection(cx: &mut gpui::TestAppContext) {
        let view = cx.new(|cx| HomeView::create(cx, false));
        view.update(cx, |view, cx| {
            view.voice.snapshot.phase = engine::Phase::Connected;
            view.open_camera_picker(cx);
            assert!(view.voice_picker_choice().is_none());

            let camera = |id: &str| capture::Source::Camera { id: id.into(), name: id.into() };
            let first = camera("test-picker-first");
            let second = camera("test-picker-second");
            view.voice.snapshot.sources = vec![first.clone(), second.clone()];
            view.sync_picker_camera(cx);
            assert_eq!(view.voice_picker_choice(), Some(first.clone()));

            view.voice.picker_selected = Some(ui::source_key(&second));
            view.sync_picker_camera(cx);
            assert_eq!(view.voice_picker_choice(), Some(second));

            view.voice.snapshot.sources.pop();
            view.sync_picker_camera(cx);
            assert_eq!(view.voice_picker_choice(), Some(first));
        });
    }

    #[gpui::test]
    fn stage_join_is_muted_and_service_failure_does_not_report_permission_denial(cx: &mut gpui::TestAppContext) {
        cx.update(jubbio_ui::init);
        let view = cx.new(|cx| HomeView::create(cx, false));
        let (gateway, commands) = crate::gateway::Gateway::with_test_commands();
        view.update(cx, |view, cx| {
            view.gateway = Some(gateway);
            view.voice.self_mute = false;
            view.voice.self_deaf = false;
            view.channel_sync.finish("8", Some(vec![crate::app_api::ChannelCategory {
                channels: [("12", "stage"), ("13", "voice"), ("14", "announcement")]
                    .into_iter()
                    .map(|(id, kind)| crate::app_api::Channel { id: id.into(), channel_type: kind.into(), ..Default::default() })
                    .collect(),
                ..Default::default()
            }]), std::time::Instant::now());
            view.voice_prepare_join("8".into(), "12".into(), "Stage".into());
            view.request_voice_join(cx);
            assert!(matches!(commands.try_recv(),
                Ok(crate::gateway::Command::Raw { op: crate::gateway::OP_VOICE_STATE_UPDATE, d })
                if d["channel_id"] == "12" && d["self_mute"] == true));
            view.toggle_self_mute(cx);
            assert!(view.voice.self_mute);
            let failed = json!({"guild_id":"8","channel_id":null,"error":"voice_connect_failed"});
            view.on_voice_event("voice_state_update", &failed, cx);
            assert_eq!(view.voice.status, VoiceStatus::Idle);
            assert!(!view.voice.self_mute && view.voice.permission.is_none());
            view.voice_prepare_join("8".into(), "13".into(), "Voice".into());
            let targets = view.voice_move_targets();
            assert_eq!(targets.len(), 1);
            assert_eq!(targets[0].action.as_ref(), "voice-move:12");
            assert_eq!(targets[0].icon, Some(crate::server::channel_type_icon("stage")));
            assert_eq!(view.voice_channel_payload().unwrap()["self_mute"], false);
            view.on_voice_event("voice_state_update", &json!({"guild_id":"8","channel_id":null,"error":"missing_connect_permission"}), cx);
            assert!(matches!(view.voice.permission, Some(PermissionKind::Connect)));
        });
    }

    #[gpui::test]
    fn gateway_takeover_clears_old_voice_and_preserves_pending_joins_and_dm_calls(cx: &mut gpui::TestAppContext) {
        let view = cx.new(|cx| HomeView::create(cx, false));
        let (gateway, commands) = crate::gateway::Gateway::with_test_commands();
        view.update(cx, |view, cx| {
            view.gateway = Some(gateway);
            let replaced = || {
                crate::gateway::parse_event(
                    "VOICE_SESSION_REPLACED",
                    json!({"guild_id": "456", "channel_id": "789"}),
                )
            };

            view.voice_prepare_join("123".into(), "321".into(), "Old room".into());
            view.request_voice_join(cx);
            assert!(matches!(
                commands.try_recv(),
                Ok(crate::gateway::Command::Raw { op: crate::gateway::OP_VOICE_STATE_UPDATE, d })
                    if d["channel_id"] == "321"
            ));
            view.apply(vec![replaced()], cx);
            assert_eq!(view.voice.status, VoiceStatus::Joining);
            assert_eq!(view.voice.channel_id.as_deref(), Some("321"));

            view.voice.status = VoiceStatus::Joined;
            view.voice.self_mute = true;
            view.voice.self_deaf = true;
            view.send_voice_state(cx);
            assert!(matches!(
                commands.try_recv(),
                Ok(crate::gateway::Command::Dispatch { t, d })
                    if t == "voice_state_update" && d["self_mute"] == true && d["self_deaf"] == true
            ));
            view.apply(vec![replaced(), replaced()], cx);
            assert_eq!(view.voice.status, VoiceStatus::Idle);
            assert!(view.voice.guild_id.is_none());
            assert!(view.voice.channel_id.is_none());
            assert!(commands.try_recv().is_err());
            assert_ne!(crate::i18n::tr("voice.sessionReplaced"), "voice.sessionReplaced");

            view.voice_prepare_join("123".into(), "321".into(), "Old room".into());
            view.voice.status = VoiceStatus::Reconnecting;
            view.apply(vec![replaced()], cx);
            assert_eq!(view.voice.status, VoiceStatus::Idle);
            assert!(commands.try_recv().is_err());

            view.voice_prepare_join("dm-call-42".into(), "42".into(), "Call".into());
            view.voice.status = VoiceStatus::Joined;
            view.apply(vec![replaced()], cx);
            assert_eq!(view.voice.status, VoiceStatus::Joined);
            assert_eq!(view.voice.channel_id.as_deref(), Some("42"));
        });
    }

    #[gpui::test]
    fn late_gateway_takeover_renders_a_toast_on_the_first_inactive_frame(cx: &mut gpui::TestAppContext) {
        cx.update(|cx| {
            jubbio_ui::init(cx);
            crate::input::bind_keys(cx);
        });
        let (view, cx) = cx.add_window_view(|_, cx| {
            let mut view = HomeView::create(cx, false);
            view.bench_start("chat-search".into(), cx);
            view.bench = None;
            view
        });
        cx.simulate_resize(gpui::size(gpui::px(1280.0), gpui::px(800.0)));
        cx.deactivate_window();
        view.update(cx, |view, cx| {
            view.voice_prepare_join("123".into(), "321".into(), "Old room".into());
            view.voice.status = VoiceStatus::Joined;
            view.finish_voice_removal(cx);
            assert_eq!(view.voice.status, VoiceStatus::Idle);
        });
        cx.update(|window, cx| window.draw(cx).clear());
        assert!(cx.debug_bounds("sonner-card-1").is_none());

        view.update(cx, |view, cx| {
            let event = || crate::gateway::parse_event(
                "VOICE_SESSION_REPLACED", json!({"guild_id": "456", "channel_id": "789"}),
            );
            view.apply(vec![event(), event()], cx);
        });
        cx.update(|window, cx| {
            assert!(!window.is_window_active());
            window.draw(cx).clear();
        });
        assert!(cx.debug_bounds("sonner-card-1").unwrap().origin.y >= gpui::px(32.0));
        assert!(cx.debug_bounds("sonner-card-2").is_none());
    }

    #[test]
    fn screen_dialog_uses_live_limits_ahead_of_an_old_preference() {
        use quality_prefs::Stored;
        assert_eq!(QualitySetting::screen_preset(720, 5, Some(Stored::Preset(3))), Some(0));
        assert_eq!(QualitySetting::screen_preset(720, 60, Some(Stored::Preset(3))), Some(2));
        assert_eq!(QualitySetting::screen_preset(720, 30, Some(Stored::Custom { height: 720, fps: 30 })), None);
        for (index, p) in QualitySetting::SCREEN.iter().enumerate() {
            let saved = QualitySetting::saved_screen(Some(Stored::Preset(index)));
            assert_eq!((saved.height, saved.fps), (p.height, p.fps));
        }
        assert_eq!(QualitySetting::SCREEN[4].height, 1440);
        assert_eq!(QualitySetting::SCREEN[5].height, 2160);
        assert_eq!(QualitySetting::saved_screen(None).fps, 30);
    }

    #[test]
    fn quality_presets_are_sixteen_by_nine_and_fit_the_encoder() {
        assert_eq!(modals::calculate_bitrate(1080, 60), 12_000);
        assert_eq!(modals::calculate_bitrate(1080, 30), 5_000);
        assert_eq!(modals::calculate_bitrate(720, 60), 3_750);
        for preset in QualitySetting::CAMERA.into_iter().chain(QualitySetting::SCREEN) {
            assert_eq!(preset.width * 9, preset.height * 16);
            let limits = preset.limits().expect("preset has limits");
            assert_eq!((limits.width, limits.height, limits.fps, limits.bitrate), (
                preset.width,
                preset.height,
                preset.fps,
                preset.bitrate
            ));
        }
        // The default camera quality is the web's "balanced" preset.
        let balanced = QualitySetting::default();
        assert_eq!((balanced.width, balanced.height, balanced.fps), (1280, 720, 24));
    }

    #[test]
    fn permission_modals_have_all_catalog_keys() {
        for kind in PermissionKind::ALL {
            let (title, subtitle, desc) = kind.keys();
            for key in [title, subtitle, desc] {
                assert_ne!(crate::i18n::tr(key), key, "missing {key}");
            }
        }
    }
}
