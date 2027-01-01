//! The voice channel page (`VoicePanel.tsx`, `FloatingControlBar.tsx`, `voice/CustomParticipantTile.tsx`,
//! `VoiceChatSidePanel.tsx`): the join placeholder, the tile grid, the focus layout with its participants drawer, the
//! overlays that fade after three idle seconds, the floating control bar and the fullscreen layer.
use super::{engine, VoiceParticipant, VoiceStatus};
use crate::home::HomeView;
use crate::i18n::{tr};
use crate::theme::{alpha, tw, Theme};
use crate::ui::icon;
use crate::ui::tooltip::SimpleTooltip;
use gpui::{
    div, img, linear_color_stop, linear_gradient, prelude::*, px, AnyElement, Context, ElementId, FontWeight,
    MouseButton, ObjectFit, RenderImage, SharedString, Window,
};
use std::sync::Arc;
use std::time::{Duration, Instant};
pub(super) mod layout;
mod chat;
pub(super) mod stage;
mod motion;
mod screen_pen;
#[cfg(debug_assertions)]
mod preview;

/// `voiceViewStore`: what the room shows.
#[derive(Clone, Copy)]
pub struct ViewPrefs {
    pub show_own_camera: bool,
    pub show_without_video: bool,
    pub prioritize_speakers: bool,
    pub hide_screen_preview: bool,
    pub participant_sounds: bool,
    pub mirror_camera: bool,
}

impl Default for ViewPrefs {
    fn default() -> Self {
        let mut value = Self { show_own_camera: true, show_without_video: true, prioritize_speakers: false, hide_screen_preview: false, participant_sounds: true, mirror_camera: true };
        if let Some(saved) = crate::platform::prefs_dir().and_then(|p| std::fs::read(p.join("voice-view.json")).ok()).and_then(|bytes| serde_json::from_slice::<serde_json::Value>(&bytes).ok()) {
            value.show_own_camera = saved["showOwnCamera"].as_bool().unwrap_or(true);
            value.show_without_video = saved["showParticipantsWithoutVideo"].as_bool().unwrap_or(true);
            value.prioritize_speakers = saved["prioritizeSpeakers"].as_bool().unwrap_or(false);
            value.hide_screen_preview = saved["hideScreenSharePreview"].as_bool().unwrap_or(false);
            value.participant_sounds = saved["participantSoundsEnabled"].as_bool().unwrap_or(true);
            value.mirror_camera = saved["mirrorCamera"].as_bool().unwrap_or(true);
        }
        value
    }
}

impl ViewPrefs {
    pub(crate) fn save(self) {
        if let Some(dir) = crate::platform::prefs_dir() {
            let _ = std::fs::create_dir_all(&dir);
            let value = serde_json::json!({"showOwnCamera":self.show_own_camera,"showParticipantsWithoutVideo":self.show_without_video,"prioritizeSpeakers":self.prioritize_speakers,"hideScreenSharePreview":self.hide_screen_preview,"participantSoundsEnabled":self.participant_sounds,"mirrorCamera":self.mirror_camera});
            let _ = std::fs::write(dir.join("voice-view.json"), value.to_string());
        }
    }
}

/// The `useState`s of `VoicePanel` / `VoiceConferenceContentInner`.
#[derive(Default)]
pub struct PanelState {
    pub(super) apps: super::apps::State,
    soundboard_focus: bool,
    gesture: Option<screen_pen::Gesture>,
    #[cfg(debug_assertions)]
    preview_count: Option<usize>,
    /// Actual conference bounds, excluding navigation and chat columns.
    pub(crate) viewport: (f32, f32),
    pub(super) mirrored_camera: Option<(Arc<RenderImage>, Arc<RenderImage>)>,
    pub chat_open: bool,
    chat_width: Option<f32>,
    chat_drag: Option<(f32, f32)>,
    pub fullscreen: bool,
    /// The window itself was put into fullscreen by the room's key (so leaving the room view puts it back, whatever way
    /// the room view ended: the key, Escape, leaving the call, a kick).
    window_fullscreen: bool,
    /// `isCarouselCollapsed`
    pub collapsed: bool,
    /// The drawer of the focus layout is pulled up.
    pub drawer_open: bool,
    drawer_height: Option<f32>,
    drawer_drag: Option<(f32, f32)>,
    drawer_drag_moved: bool,
    /// The pinned (focused) track: user id and whether it is the screen share.
    pub pinned: Option<(String, bool)>,
    pub view: ViewPrefs,
    /// The grid's tile transitions (`AnimatedVoiceTile`).
    motion: motion::TileMotion,
    /// The chat of the channel while the room is fullscreen: the page builds it, the fullscreen layer shows it beside the room.
    pub(crate) fullscreen_chat: Option<AnyElement>,
    last_move: Option<Instant>,
    hide_task: Option<gpui::Task<()>>,
    /// The overlays' `transition-opacity duration-300`: the direction they fade in and when it began.
    fade: Option<(bool, Instant)>,
    /// The users that spoke last, first (`speakerRank`).
    rank: Vec<String>,
}

#[derive(Clone, Copy, PartialEq)]
enum Size {
    Sm,
    Md,
    Lg,
    Xl,
}

impl Size {
    /// avatar, info bar inset, info padding (x, y), info icon, info text (size, line height), name max width
    fn config(self) -> (f32, f32, (f32, f32), f32, (f32, f32), f32) {
        match self {
            Size::Sm => (56.0, 4.0, (6.0, 2.0), 14.0, (12.0, 16.0), 90.0),
            Size::Md => (80.0, 6.0, (8.0, 4.0), 16.0, (12.0, 16.0), 140.0),
            Size::Lg => (96.0, 8.0, (10.0, 4.0), 18.0, (14.0, 20.0), 200.0),
            Size::Xl => (128.0, 12.0, (12.0, 6.0), 20.0, (16.0, 24.0), 280.0),
        }
    }
}

/// One track of the room (`TrackReferenceOrPlaceholder`): a participant's camera or screen share.
#[derive(Clone)]
struct Tile {
    key: String,
    user_id: String,
    name: String,
    avatar_url: Option<String>,
    screen: bool,
    mine: bool,
    speaking: bool,
    muted: bool,
    deafened: bool,
    camera_on: bool,
    frame: Option<Arc<RenderImage>>,
    preview: Option<Arc<RenderImage>>,
    /// The participant's details have not arrived yet (`showSkeleton`): grey placeholders instead of name and picture.
    skeleton: bool,
    /// A DM call that still rings: the called person as a pulsing placeholder (`ringingPeer`).
    ringing: bool,
    /// The viewer may remove this person from the channel (`canKick`): a red key shows on hover.
    kickable: bool,
    /// The viewer turned this person's microphone to 0 (the "you muted this person" mark).
    locally_muted: bool,
}

const DEFAULT_CHAT_WIDTH: f32 = 400.0;

/// The voice chat beside the room: the channel header is a piece of its own on top, the messages and the input sit in
/// the floating card below it. Shared by the channel page and the audio-free native regression fixture.
pub(crate) fn floating_chat(header: AnyElement, body: AnyElement) -> gpui::Div {
    div().debug_selector(|| "floating-voice-chat".into())
        .w(px(DEFAULT_CHAT_WIDTH)).max_w(gpui::relative(0.5)).flex_none().h_full().flex().flex_col()
        .child(header)
        .child(floating_room_card(body))
}

pub(crate) fn floating_room_card(body: AnyElement) -> gpui::Div {
    div().relative().flex_1().min_h_0().min_w_0().m(px(12.0)).flex().flex_col()
        .rounded(px(12.0)).bg(Theme::surface_raised()).shadow_lg().overflow_hidden().child(body)
}

const IDLE: Duration = Duration::from_secs(3);

/// Match the web room loader during native WebView creation and bundle startup.
/// Clip the popup, keeping it running so the page can render its first frame.
fn social_startup(dm: bool) -> AnyElement {
    use gpui::{rgb, Animation, AnimationExt};
    let preview = super::social::preview_image(dm).map(|image| {
        img(image).w(px(340.)).h(px(170.)).max_w(gpui::relative(0.78))
            .object_fit(ObjectFit::Cover).rounded(px(18.)).shadow_lg().mb(px(14.))
    });
    let stripe = div().absolute().h_full().w(px(52.)).rounded_full().bg(rgb(0xe5c4a3));
    div().absolute().inset_0().overflow_hidden()
        .flex().flex_col().items_center().justify_center().gap(px(5.))
        .bg(linear_gradient(180., linear_color_stop(rgb(0x2c2729), 0.), linear_color_stop(rgb(0x1d1c21), 1.)))
        .child(jubbio_ui::occluder::probe())
        .children(preview)
        .child(div().text_size(px(21.)).line_height(px(29.)).font_weight(FontWeight::SEMIBOLD)
            .text_color(rgb(0xf6efe6)).child(tr(if dm { "socialRoom.cinema" } else { "socialRoom.lounge" })))
        .child(div().text_size(px(13.)).line_height(px(18.)).text_color(rgb(0xc9c1bb)).child(tr("socialRoom.sceneLoading")))
        .child(div().relative().mt(px(12.)).h(px(3.)).w(px(112.)).rounded_full().overflow_hidden()
            .bg(alpha(tw::white(), 0.086))
            .child(stripe.with_animation("voice-room-start", Animation::new(Duration::from_secs(1)).repeat(),
                |stripe, t| stripe.left(px(t * 164. - 52.)))))
        .into_any_element()
}

impl HomeView {
    /// `(guild id, channel id, name)` of the open server channel when it is a voice channel.
    pub(crate) fn open_voice_scope(&self) -> Option<(String, String, String)> {
        let state = self.server.as_ref()?;
        let open = state.channel.as_deref()?;
        let crate::home::Fetch::Ready(categories) = &state.channels else { return None };
        let channel = categories
            .iter()
            .flat_map(|category| category.channels.iter())
            .find(|channel| channel.id == open && matches!(channel.channel_type.as_str(), "voice" | "stage"))?;
        let guild = self.data().and_then(|data| data.guilds.get(state.guild)).map(|guild| guild.id.clone())?;
        Some((guild, open.to_owned(), channel.name.clone()))
    }

    fn voice_on_this_channel(&self, channel: &str) -> bool {
        self.voice.status != VoiceStatus::Idle && self.voice.channel_id.as_deref() == Some(channel)
    }

    /// The pointer moved: the overlays show and hide again after three idle seconds.
    pub(crate) fn voice_panel_touch(&mut self, cx: &mut Context<Self>) {
        let panel = &mut self.voice.panel;
        let was_visible = panel.last_move.is_some_and(|at| at.elapsed() < IDLE);
        panel.last_move = Some(Instant::now());
        panel.hide_task = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(IDLE + Duration::from_millis(50)).await;
            let _ = this.update(cx, |_, cx| cx.notify());
        }));
        if !was_visible {
            cx.notify();
        }
    }

    /// A view / tile menu, the stats popover or the soundboard keeps the overlays on screen (`isOverlayMenuOpen`).
    fn voice_overlay_pinned(&self) -> bool {
        self.open_menu.as_ref().is_some_and(|menu| matches!(menu.owner, crate::menus::Owner::VoiceView | crate::menus::Owner::VoiceTile(..)))
            || self.voice.stats_open
            || self.voice.soundboard_open
            || self.voice_apps_open()
            || self.voice_app_expanded()
    }

    /// Returns the overlay opacity and whether the fade needs another frame.
    fn voice_controls_fade(&mut self, cx: &mut Context<Self>) -> (bool, f32) {
        const FADE: Duration = Duration::from_millis(300);
        let target = self.voice_controls_visible(cx);
        let panel = &mut self.voice.panel;
        let since = match panel.fade {
            Some((direction, since)) if direction == target => since,
            _ => {
                // the first frame of a room starts settled; a change starts a fade
                let settled = panel.fade.is_none();
                let since = if settled { Instant::now() - FADE } else { Instant::now() };
                panel.fade = Some((target, since));
                since
            }
        };
        let progress = (since.elapsed().as_secs_f32() / FADE.as_secs_f32()).clamp(0.0, 1.0);
        let opacity = if target { progress } else { 1.0 - progress };
        (progress < 1.0, opacity)
    }

    fn voice_controls_visible(&mut self, cx: &mut Context<Self>) -> bool {
        #[cfg(debug_assertions)]
        if self.voice.panel.preview_count.is_some() { return true; }
        if self.voice_overlay_pinned() {
            return true;
        }
        // the web starts the three-second timer when the room mounts, not at the first pointer move
        if self.voice.panel.last_move.is_none() {
            self.voice.panel.last_move = Some(Instant::now());
            self.voice.panel.hide_task = Some(cx.spawn(async move |this, cx| {
                cx.background_executor().timer(IDLE + Duration::from_millis(50)).await;
                let _ = this.update(cx, |_, cx| cx.notify());
            }));
        }
        self.voice.panel.last_move.is_some_and(|at| at.elapsed() < IDLE)
    }

    /// Frames only decode while the page is on screen; leaving it stops them.
    pub(crate) fn voice_housekeeping(&mut self, cx: &mut Context<Self>) {
        if !self.voice.media_open {
            return;
        }
        let in_room = self.voice.panel.fullscreen
            || self.open_voice_scope().is_some_and(|(_, channel, _)| self.voice_on_this_channel(&channel))
            || self.dm_call_channel().is_some_and(|id| self.open_scope().is_some_and(|(guild, channel)| guild.is_none() && channel == id));
        if !in_room {
            self.close_voice_apps(cx);
            self.close_social(cx);
            self.sync_app_presence(cx);
        }
        let here = in_room
            // the floating widget shows the room's picture, so the pictures keep coming while it is on screen
            || self.voice_widget_visible();
        if !here {
            self.voice.media_open = false;
            self.voice.panel.mirrored_camera = None;
            self.voice.watch.clear();
            self.voice.previews.clear();
            if let Some(engine) = &self.voice.engine {
                engine.send(engine::Command::View(false));
                engine.send(engine::Command::Watch(Vec::new()));
            }
            cx.notify();
        }
    }

    pub(crate) fn voice_view_opened(&mut self, cx: &mut Context<Self>) {
        if self.voice.media_open {
            return;
        }
        self.voice.media_open = true;
        // a fresh visit: the tiles appear as they are (`initial={false}`)
        self.voice.panel.motion.reset();
        // a fresh visit: the overlays show, then hide after three idle seconds
        self.voice.panel.last_move = None;
        if let Some(engine) = &self.voice.engine {
            engine.send(engine::Command::View(true));
        }
        self.start_voice_previews(cx);
    }

    pub(crate) fn toggle_own_screen_preview(&mut self) {
        let view = &mut self.voice.panel.view;
        view.hide_screen_preview = !view.hide_screen_preview;
        view.save();
        if let Some(engine) = &self.voice.engine {
            engine.send(engine::Command::ShowOwnScreen(!view.hide_screen_preview));
        }
    }

    /// The tracks of the room, in the order of `activeTracks`.
    fn voice_tiles(&mut self, guild: &str, channel: &str) -> Vec<Tile> {
        #[cfg(debug_assertions)]
        if let Some(count) = self.voice.panel.preview_count { return preview::tiles(count); }
        let me_id = self.me_id();
        let mut people = self.live_voice_participants(guild, channel, me_id.as_deref());
        if let Some(me) = me_id.as_deref() {
            if !people.iter().any(|person| person.user_id == me) && self.voice.status != VoiceStatus::Idle {
                let (name, avatar_url) = self
                    .data()
                    .map(|data| (data.me.display_name.clone().unwrap_or_else(|| data.me.username.clone()), data.me.avatar_url.clone()))
                    .unwrap_or_default();
                people.insert(
                    0,
                    VoiceParticipant {
                        user_id: me.to_owned(),
                        name,
                        avatar_url,
                        self_mute: self.voice.self_mute || self.voice.self_deaf,
                        self_deaf: self.voice.self_deaf,
                        streaming: self.voice.snapshot.screen,
                        video: self.voice.snapshot.camera,
                        speaking: self.voice.snapshot.speaking.contains(me),
                    },
                );
            }
        }
        // a watched stream that ended is no longer watched: the split leave key goes back to one key
        if !self.voice.watch.is_empty() {
            let live: std::collections::BTreeSet<String> = self
                .voice
                .watch
                .iter()
                .filter(|id| people.iter().any(|person| person.streaming && person.user_id == **id))
                .cloned()
                .collect();
            if live.len() != self.voice.watch.len() {
                self.voice.watch = live;
                if let Some(engine) = &self.voice.engine {
                    engine.send(engine::Command::Watch(self.voice.watch.iter().cloned().collect()));
                }
            }
        }
        let mirrored = self.voice_mirrored_preview(me_id.as_deref());
        let frame = |user: &str, screen: bool| {
            if !screen && me_id.as_deref() == Some(user) && self.voice.panel.view.mirror_camera {
                if let Some(image) = &mirrored { return Some(image.clone()); }
            }
            self.voice
                .snapshot
                .videos
                .values()
                .find(|video| video.identity == user && video.screen == screen)
                .map(|video| video.image.clone())
        };
        let view = self.voice.panel.view;
        let in_dm_call = guild.starts_with("dm-call-");
        let can_kick_any = !in_dm_call && {
            let access = self.resolved_guild_access(guild);
            access.owner || crate::permissions::has(access.bits, crate::permissions::ADMINISTRATOR | crate::permissions::MOVE_MEMBERS)
        };
        let ringing_peer: Option<String> = if in_dm_call && self.call.status == crate::dm_call::CallStatus::Ringing {
            let members = self.voice.room_members();
            self.dm_call_people(channel).into_iter().map(|person| person.user_id).find(|id| me_id.as_deref() != Some(id.as_str()) && !members.contains(id))
        } else {
            None
        };
        let make = |person: &VoiceParticipant, screen: bool| Tile {
            key: format!("{}:{}", person.user_id, if screen { "screen" } else { "camera" }),
            user_id: person.user_id.clone(),
            name: if person.name.is_empty() { person.user_id.clone() } else { person.name.clone() },
            avatar_url: person.avatar_url.clone(),
            screen,
            mine: me_id.as_deref() == Some(person.user_id.as_str()),
            speaking: person.speaking,
            muted: person.self_mute,
            deafened: person.self_deaf,
            camera_on: person.video,
            frame: frame(&person.user_id, screen),
            preview: if screen { self.voice.previews.get(&person.user_id).cloned() } else { None },
            skeleton: person.name.is_empty() && person.avatar_url.is_none(),
            ringing: !screen && ringing_peer.as_deref() == Some(person.user_id.as_str()),
            kickable: can_kick_any && !screen && me_id.as_deref() != Some(person.user_id.as_str()),
            locally_muted: !screen && me_id.as_deref() != Some(person.user_id.as_str()) && super::volume_prefs::get(&person.user_id, false) == 0.0,
        };
        let mut cameras: Vec<Tile> = people.iter().map(|person| make(person, false)).collect();
        let screens: Vec<Tile> = people
            .iter()
            .filter(|person| person.streaming)
            .map(|person| make(person, true))
            .filter(|tile| !(view.hide_screen_preview && tile.mine))
            .collect();
        let base_len = cameras.len() + screens.len();
        cameras.retain(|tile| {
            if self.voice.stage_saved_mute.is_some() { return true; }
            let has_video = tile.camera_on || tile.frame.is_some();
            !((tile.mine && has_video && !view.show_own_camera) || (!has_video && !view.show_without_video))
        });
        let mut visible = cameras;
        visible.extend(screens.iter().cloned());
        if visible.is_empty() && base_len > 0 {
            // `if (visible.length === 0) visible = base`
            visible = people.iter().map(|person| make(person, false)).chain(screens).collect();
        }
        if view.prioritize_speakers && !self.voice.panel.rank.is_empty() {
            let rank = &self.voice.panel.rank;
            visible.sort_by_key(|tile| {
                if tile.screen {
                    0
                } else {
                    1 + rank.iter().position(|id| *id == tile.user_id).unwrap_or(rank.len())
                }
            });
        }
        visible
    }

    fn voice_mirrored_preview(&mut self, identity: Option<&str>) -> Option<Arc<RenderImage>> {
        let source = identity.and_then(|identity| self.voice.snapshot.videos.values()
            .find(|video| !video.screen && video.identity == identity).map(|video| video.image.clone()));
        if !self.voice.panel.view.mirror_camera || source.is_none() {
            self.voice.panel.mirrored_camera = None;
            return None;
        }
        let source = source?;
        if let Some((previous, image)) = &self.voice.panel.mirrored_camera {
            if Arc::ptr_eq(previous, &source) { return Some(image.clone()); }
        }
        if let Some(image) = source.mirrored_planar() {
            let image = Arc::new(image);
            self.voice.panel.mirrored_camera = Some((source, image.clone()));
            return Some(image);
        }
        let size = source.size(0);
        let width: u32 = size.width.0.try_into().ok()?;
        let height: u32 = size.height.0.try_into().ok()?;
        let pixels = layout::mirror_pixels(width as usize, source.as_bytes(0)?);
        let buffer = image::RgbaImage::from_raw(width, height, pixels)?;
        let image = Arc::new(RenderImage::new([image::Frame::new(buffer)]));
        self.voice.panel.mirrored_camera = Some((source, image.clone()));
        Some(image)
    }

    // --- the page -----------------------------------------------------------------------------------------------

    /// The content of the open voice channel: the page and, when it is open, the chat side panel.
    pub(crate) fn voice_pane(&mut self, chat: AnyElement, name: &str, cx: &mut Context<Self>) -> AnyElement {
        let Some((guild, channel, _)) = self.open_voice_scope() else { return chat };
        let joined = self.voice_on_this_channel(&channel);
        let stage = self.is_stage_channel(&channel);
        let chat_open = self.voice.panel.chat_open;
        let fullscreen = self.voice.panel.fullscreen;
        let mut chat = Some(chat);
        let page = if stage && (!joined || self.voice.status == VoiceStatus::Joining) {
            self.stage_lobby(&guild, &channel, name, cx)
        } else if !joined {
            self.voice_placeholder(&guild, &channel, name, cx)
        } else if fullscreen {
            // the conference lives in the fullscreen layer, and so does the chat when it is open
            self.voice.panel.fullscreen_chat = if chat_open { chat.take() } else { None };
            div().flex_1().into_any_element()
        } else {
            self.voice_view_opened(cx);
            self.voice_conference(&guild, &channel, name, false, cx)
        };
        // Desktop variation: shared text-channel header inside the floating chat,
        // without a member column or vertical separator.
        if !fullscreen {
            self.voice.panel.fullscreen_chat = None;
        }
        let side = if chat_open && (!fullscreen || !joined) { chat } else { None };
        div().flex_1().min_w_0().h_full().flex().child(page).children(side).into_any_element()
    }

    /// `placeholderContent`: shown while the user is not in the channel.
    fn voice_placeholder(&mut self, guild: &str, channel: &str, name: &str, cx: &mut Context<Self>) -> AnyElement {
        let (guild_name, guild_avatar) = self
            .data()
            .and_then(|data| data.guilds.iter().find(|g| g.id == guild))
            .map(|g| (g.name.clone(), g.avatar_url.clone()))
            .unwrap_or_else(|| (crate::i18n::tr("app.server").to_owned(), None));
        // React `channelInfo.avatar_url || guildInfo?.avatar_url`: the channel's own picture wins
        let channel_avatar = self.server.as_ref().and_then(|server| {
            if let crate::home::Fetch::Ready(categories) = &server.channels {
                categories
                    .iter()
                    .flat_map(|category| category.channels.iter())
                    .find(|row| row.id == channel)
                    .and_then(|row| row.avatar_url.clone())
                    .filter(|url| !url.is_empty())
            } else {
                None
            }
        });
        let avatar = channel_avatar.or(guild_avatar);
        let face_name = if avatar.is_some() { name.to_owned() } else { guild_name.clone() };
        let face = match avatar.as_deref().filter(|url| !url.is_empty()) {
            Some(url) => self.avatar_shaped(Some(url), &face_name, 48.0, 18.0, Some(12.0), cx),
            None => div()
                .size(px(48.0))
                .rounded(px(12.0))
                .bg(Theme::surface_inset())
                .flex()
                .items_center()
                .justify_center()
                .text_size(px(18.0))
                .font(crate::theme::inter(FontWeight::SEMIBOLD))
                .text_color(Theme::text_secondary())
                .child(SharedString::from(guild_name.chars().next().map(|c| c.to_uppercase().to_string()).unwrap_or_else(|| "S".into())))
                .into_any_element(),
        };
        let (g, c, n) = (guild.to_owned(), channel.to_owned(), name.to_owned());
        div()
            .flex_1()
            .min_w_0()
            .h_full()
            .flex()
            .items_center()
            .justify_center()
            .bg(Theme::surface_base())
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(16.0))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(12.0))
                            .child(
                                div()
                                    .relative()
                                    .size(px(48.0))
                                    .flex_none()
                                    .child(face)
                                    .child(
                                        div()
                                            .absolute()
                                            .bottom(px(-4.0))
                                            .right(px(-4.0))
                                            .size(px(20.0))
                                            .rounded(px(6.0))
                                            .bg(Theme::surface_base())
                                            .border_1()
                                            .border_color(Theme::border_subtle())
                                            .flex()
                                            .items_center()
                                            .justify_center()
                                            .child(icon("icons/solar-volume-loud-bold.svg", 12.0, Theme::text_muted())),
                                    ),
                            )
                            .child(
                                div()
                                    .child(
                                        div()
                                            .text_size(px(16.0))
                                            .font(crate::theme::inter(FontWeight::SEMIBOLD))
                                            .text_color(Theme::text_primary())
                                            .child(SharedString::from(format!("#{name}"))),
                                    )
                                    .child(
                                        div()
                                            .text_size(px(14.0))
                                            .text_color(Theme::text_muted())
                                            .child(tr("server.voiceChannelJoinDesc")),
                                    ),
                            ),
                    )
                    .child(
                        div().w_full().child(
                            crate::ui::Btn::new("voice-placeholder-join", tr("server.joinRoom"))
                                .icon("icons/lucide-arrow-right.svg")
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.sidebar_join_voice(g.clone(), c.clone(), n.clone(), cx)
                                })),
                        ),
                    ),
            )
            .into_any_element()
    }

    /// The conference: grid or focus layout, the overlays and the control bar.
    fn social_conference(&mut self, guild: &str, channel: &str, name: &str, fullscreen: bool, cx: &mut Context<Self>) -> AnyElement {
        use serde_json::json;
        let dm = guild.starts_with("dm-call-");
        let people = if dm { self.dm_call_people(channel) } else { self.voice_participants(guild, channel) };
        let snapshot = &self.voice.snapshot;
        let me = if snapshot.identity.is_empty() { self.me_id().unwrap_or_else(|| "preview-0".into()) } else { snapshot.identity.clone() };
        let member = |id: &str, mic: bool| {
            let person = people.iter().find(|p| p.user_id == id);
            let name = person.map(|p| p.name.as_str()).filter(|n| !n.is_empty()).or_else(|| {
                self.data().filter(|_| id == me).map(|data| data.me.display_name.as_deref().unwrap_or(&data.me.username))
            }).unwrap_or(id);
            let avatar = person.and_then(|p| p.avatar_url.as_deref());
            json!({
                "identity":id, "name":name,
                "metadata":json!({"userId":id,"display_name":name,"avatar_url":avatar}).to_string(),
                "isSpeaking":self.voice.is_speaking(id), "isMicrophoneEnabled":mic,
                "screen":snapshot.media.contains(&(id.to_owned(), true))
            })
        };
        let peers: Vec<_> = snapshot.mics.iter()
            .filter(|(id, _)| **id != me && (dm || snapshot.remote_members.get(*id)
                .is_none_or(|peer| !self.stores.voice_session_ended(&peer.sid))))
            .map(|(id, mic)| member(id, *mic)).collect();
        let manage = dm || {
            let access = self.resolved_guild_access(guild);
            access.owner || crate::permissions::has(access.bits, crate::permissions::ADMINISTRATOR | crate::permissions::MANAGE_CHANNELS)
        };
        let preview = cfg!(debug_assertions) && guild == "preview";
        let state = json!({
            "type":"state", "local":member(&me,!self.voice.self_mute && !self.voice.self_deaf),
            "peers":peers, "guildId":guild, "channelId":channel, "channelName":name, "isDM":dm,
            "language":crate::i18n::language(), "dark":Theme::is_dark(),
            "blocked":self.stores.blocked_users.keys().collect::<Vec<_>>(),
            "manage":manage || preview, "lights":!dm && self.message_channel_permission(crate::permissions::MANAGE_CHANNELS),
            "metadata":json!({"cinema_lights_off":snapshot.cinema_lights_off}).to_string(),
            "connected":snapshot.phase == engine::Phase::Connected || preview, "generation":snapshot.reconnect_generation,
            "deafened":self.voice.self_deaf,"chat":self.voice.panel.chat_open,"fullscreen":fullscreen,
            "watching":self.voice.watch,
            "watchScreen":self.watch_screen_state()
        });
        let view = self.voice.social.as_mut().unwrap();
        let loading = view.loading();
        let session = view.update(state, snapshot);
        let show_bar = !loading && (view.hud_visible || view.bar_hovered || self.voice_bar_menu_open()
            || self.voice.soundboard_open || self.voice_apps_open() || self.voice_app_expanded());
        let visible = !self.voice_app_expanded() && (preview || (self.native_surface_clear()
            && self.voice.picker.is_none()
            && !self.voice.camera_preview
            && self.voice.blocked.is_none()));
        // Fill the viewport. The bar registers only its own hit area for the native child window.
        div().relative().flex_1().min_w_0().h_full().flex().flex_col().bg(Theme::surface_base())
            .child(self.voice_viewport_probe(false, cx))
            .child(gpui::canvas(|_,_,_| (), move |area,_,window,_| {
                crate::video::app_host::place(window, session, area, visible);
            }).w_full().flex_1().min_h_0())
            .children(loading.then(|| social_startup(dm)))
            .children(self.voice_app_stage(cx))
            .children(show_bar.then(|| self.voice_control_bar(false, cx)))
            .into_any_element()
    }

    // Both layouts use the space left after the sidebar and optional chat.
    fn voice_viewport_probe(&self, animating: bool, cx: &mut Context<Self>) -> AnyElement {
        let view = cx.entity().downgrade();
        gpui::canvas(move |bounds, window, cx| {
            if animating {
                window.request_animation_frame();
            }
            let size = (f32::from(bounds.size.width), f32::from(bounds.size.height));
            let view = view.clone();
            cx.defer(move |cx| { let _ = view.update(cx, |this, cx| {
                let old = this.voice.panel.viewport;
                if (old.0 - size.0).abs() > 0.5 || (old.1 - size.1).abs() > 0.5 {
                    this.voice.panel.viewport = size;
                    cx.notify();
                }
            }); });
        }, |_, _, _, _| {}).absolute().inset_0().into_any_element()
    }

    pub(crate) fn social_window_actions(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if std::mem::take(&mut self.voice.panel.soundboard_focus) && self.voice.soundboard_open {
            if let Some(query) = &self.voice.board.query {
                query.read(cx).focus(window);
            }
        }
        self.pump_voice_apps(window, cx);
        let Some(view) = self.voice.social.as_mut() else { return };
        let together = std::mem::take(&mut view.together);
        if std::mem::take(&mut view.fullscreen) {
            self.set_voice_fullscreen(!self.voice.panel.fullscreen, window);
        }
        if together { self.open_watch_together(window, cx); }
    }

    pub(crate) fn voice_conference(&mut self, guild: &str, channel: &str, name: &str, fullscreen: bool, cx: &mut Context<Self>) -> AnyElement {
        if self.voice.stage_saved_mute.is_some() || self.is_stage_channel(channel) {
            return self.stage_conference(guild, channel, name, fullscreen, cx);
        }
        if self.voice.status == VoiceStatus::Joining && !guild.starts_with("dm-call-") {
            // Gateway rosters commonly arrive before LiveKit. The joining grid
            // never renders that speculative roster or a previous room's ghosts.
            self.voice.panel.motion.reset();
            self.voice.panel.pinned = None;
            self.voice.panel.rank.clear();
            let me = self.joining_voice_tile();
            let mut room = div().debug_selector(|| "voice-joining".into()).relative()
                .flex_1().min_w_0().h_full().flex().items_center().justify_center()
                .p(px(if fullscreen { 32. } else { 24. })).bg(Theme::surface_base());
            if let Some(me) = me {
                room = room.child(div().debug_selector(|| "voice-joining-local".into())
                    .relative().size_full().overflow_hidden().rounded(px(12.)).shadow_lg()
                    .child(self.voice_tile(&me, Size::Lg, false, 12., cx)));
            }
            return room.into_any_element();
        }
        if self.voice.social.is_some() {
            return self.social_conference(guild, channel, name, fullscreen, cx);
        }
        if self.voice.panel.last_move.is_none() {
            self.voice_panel_touch(cx);
        }
        // `speakerRank`: whoever spoke last comes first
        let speaking: Vec<String> = self.voice.snapshot.speaking.iter().cloned().collect();
        if self.voice.panel.view.prioritize_speakers {
            let rank = &mut self.voice.panel.rank;
            let head: Vec<String> = speaking.iter().filter(|id| !rank.iter().take(speaking.len()).any(|r| r == *id)).cloned().collect();
            if !head.is_empty() {
                rank.retain(|id| !head.contains(id));
                let mut next = head;
                next.append(rank);
                next.truncate(32);
                *rank = next;
            }
        } else {
            self.voice.panel.rank.clear();
        }
        let tiles = self.voice_tiles(guild, channel);
        // the pin ends with its track
        if let Some((user, screen)) = self.voice.panel.pinned.clone() {
            if !tiles.iter().any(|tile| tile.user_id == user && tile.screen == screen) {
                self.voice.panel.pinned = None;
            }
        }
        let pinned = self.voice.panel.pinned.clone();
        let (fading, opacity) = self.voice_controls_fade(cx);
        let visible = opacity > 0.0;
        let focus = pinned
            .as_ref()
            .and_then(|(user, screen)| tiles.iter().find(|tile| tile.user_id == *user && tile.screen == *screen).cloned());

        let now = Instant::now();
        let surface = match focus {
            None => self.voice_grid(&tiles, fullscreen, now, cx),
            Some(focus) => {
                let others: Vec<Tile> =
                    tiles.iter().filter(|tile| tile.key != focus.key).cloned().collect();
                self.voice_focus(focus, others, fullscreen, cx)
            }
        };

        let weak_stats = if self.voice.stats_open { self.voice_stats_panel(cx) } else { None };
        let focus_info = self.voice.panel.pinned.clone().and_then(|(user, screen)| {
            tiles.iter().find(|tile| tile.user_id == user && tile.screen == screen).cloned()
        });
        let overlays = visible.then(|| div().absolute().inset_0().opacity(opacity).child(self.voice_overlays(name, focus_info.as_ref(), fullscreen, cx)));
        let bar = visible.then(|| div().absolute().inset_0().opacity(opacity)
            .child(self.voice_control_bar(!self.voice_app_expanded() && focus_info.is_some() && tiles.len() > 1, cx)));
        let animating = fading || self.voice.panel.motion.busy(now);
        let measure = self.voice_viewport_probe(animating, cx);

        let bounds_key = if fullscreen { "voice-conference-full" } else { "voice-conference" };
        div()
            .id(bounds_key)
            .relative()
            .flex_1()
            .min_w_0()
            .h_full()
            .overflow_hidden()
            .bg(Theme::surface_raised())
            .child(crate::shell::resize_events(
                cx,
                |view| view.voice.panel.drawer_drag.is_some(),
                |this, event, _, cx| {
                    this.voice_drawer_move(f32::from(event.position.y), cx);
                    this.voice_panel_touch(cx);
                },
                Self::voice_drawer_finish,
            ))
            .on_mouse_move(cx.listener(|this, _, _, cx| this.voice_panel_touch(cx)))
            // `handleMouseLeave`: the overlays go at once unless a menu, the stats or the soundboard keeps them open
            // The control bar and the overlays occlude this surface, so "not hovered" also happens while the pointer is
            // over them: only a pointer outside the surface's own bounds counts as leaving.
            .on_hover(cx.listener(move |this, hovered: &bool, window, cx| {
                if *hovered || this.voice_overlay_pinned() {
                    return;
                }
                let inside = crate::ui::anchor::bounds(bounds_key).is_some_and(|bounds| bounds.contains(&window.mouse_position()));
                if !inside {
                    this.voice.panel.last_move = Instant::now().checked_sub(IDLE + Duration::from_millis(1));
                    cx.notify();
                }
            }))
            .child(crate::ui::anchor::surface_probe(bounds_key))
            .child(measure)
            // pinned to the room on all four sides, so the layouts never depend on a percentage height of their parent
            .child(div().absolute().inset_0().child(surface))
            .children(overlays)
            .children(weak_stats)
            .children(self.voice_viewers_popover(cx))
            .children(self.voice_camera_preview_card(cx))
            .children(self.voice_app_stage(cx))
            .children(bar)
            .into_any_element()
    }

    // --- layouts -------------------------------------------------------------------------------------------------

    fn joining_voice_tile(&self) -> Option<Tile> {
        #[cfg(debug_assertions)]
        if self.voice.guild_id.as_deref() == Some("preview") {
            let mut local = preview::tiles(1).into_iter().next()?;
            local.muted = self.voice.self_mute;
            return Some(local);
        }
        let me = &self.data()?.me;
        Some(Tile {
            key: format!("{}:camera", me.id), user_id: me.id.to_string(),
            name: me.display_name.clone().unwrap_or_else(|| me.username.clone()),
            avatar_url: me.avatar_url.clone(), screen: false, mine: true,
            speaking: false, muted: self.voice.self_mute || self.voice.self_deaf,
            deafened: self.voice.self_deaf, camera_on: false, frame: None, preview: None,
            skeleton: false, ringing: false, kickable: false, locally_muted: false,
        })
    }

    /// The grid (`!focusTrack`): the tiles wrap and stay centred; the sizes follow the number of tracks.
    fn voice_grid(&mut self, tiles: &[Tile], fullscreen: bool, now: Instant, cx: &mut Context<Self>) -> AnyElement {
        let (vw, vh) = (self.viewport_w, self.viewport_h);
        let count = tiles.len();
        // a call inside a DM is a short strip above the chat: `isDM && !isFullscreen` has its own padding and tile sizes
        let in_dm = !fullscreen && self.voice.guild_id.as_deref().is_some_and(|guild| guild.starts_with("dm-call-"));
        let padding = if fullscreen { 32.0 } else if in_dm { 16.0 } else { 24.0 };
        let room = self.voice.panel.viewport;
        let room = if room.0 > 0.0 && room.1 > 0.0 { room } else { (vw, vh) };
        let content = ((room.0 - padding * 2.0).max(1.0), (room.1 - padding * 2.0).max(1.0));
        let (width, height) = if in_dm {
            match count {
                // `w-full h-full`
                0 | 1 => content,
                // `w-[min(220px,45vw)]`, `min(180px,40vw)`, `min(140px,30vw)`, all `aspect-video max-h-[140px]`
                2 => { let w = 220f32.min(0.45 * vw); (w, (w * 9.0 / 16.0).min(140.0)) }
                3 | 4 => { let w = 180f32.min(0.40 * vw); (w, (w * 9.0 / 16.0).min(140.0)) }
                _ => { let w = 140f32.min(0.30 * vw); (w, (w * 9.0 / 16.0).min(140.0)) }
            }
        } else {
            layout::tile_size(count, (vw, vh), content)
        };
        let size = if in_dm {
            Size::Sm
        } else if count > 8 {
            Size::Sm
        } else if count == 1 {
            Size::Lg
        } else {
            Size::Md
        };
        let targets = vec![(width, height); count];
        self.voice.panel.motion.update(tiles, &targets, now);
        let mut wrap = div().relative().w_full().flex().flex_wrap().gap(px(12.0)).justify_center().items_center().content_center();
        wrap = wrap.child(crate::ui::anchor::probe("voice-grid-wrap"));
        if count == 1 {
            wrap = wrap.h_full();
        }
        for tile in tiles {
            let element = self.voice_tile(tile, size, false, 12.0, cx);
            let key = tile.key.clone();
            let click_tile = tile.clone();
            let (cell_w, cell_h) = self.voice.panel.motion.size(&key, now).unwrap_or((width, height));
            let fade = self.voice.panel.motion.opacity(&key, now);
            wrap = wrap.child(
                div()
                    .id(ElementId::Name(format!("voice-cell-{key}").into()))
                    .relative()
                    .flex_none()
                    .w(px(cell_w))
                    .h(px(cell_h))
                    .opacity(fade)
                    .child(crate::ui::anchor::probe(format!("voice-cell-{key}")))
                    .rounded(px(12.0))
                    .overflow_hidden()
                    .bg(Theme::surface_overlay())
                    .shadow_lg()
                    .hover(|s| s.shadow_xl())
                    .cursor_pointer()
                    .child(element)
                    .on_click(cx.listener(move |this, _, _, cx| this.voice_pin(&click_tile, cx))),
            );
        }
        // tiles that left (`mode="popLayout"`): out of the flow at once, fading and shrinking where they were
        if let Some(origin) = crate::ui::anchor::bounds("voice-grid-wrap").map(|bounds| bounds.origin) {
            let ghosts: Vec<(Tile, f32, f32, f32, f32, f32)> = self
                .voice
                .panel
                .motion
                .ghosts()
                .iter()
                .map(|ghost| {
                    let progress = motion::TileMotion::ghost_progress(ghost, now);
                    let scale = 1.0 - (1.0 - motion::TileMotion::enter_scale()) * progress;
                    let (w, h) = (f32::from(ghost.bounds.size.width) * scale, f32::from(ghost.bounds.size.height) * scale);
                    let x = f32::from(ghost.bounds.origin.x - origin.x) + (f32::from(ghost.bounds.size.width) - w) / 2.0;
                    let y = f32::from(ghost.bounds.origin.y - origin.y) + (f32::from(ghost.bounds.size.height) - h) / 2.0;
                    (ghost.tile.clone(), x, y, w, h, 1.0 - progress)
                })
                .collect();
            for (tile, x, y, w, h, alpha_now) in ghosts {
                let element = self.voice_tile(&tile, size, false, 12.0, cx);
                wrap = wrap.child(
                    div()
                        .absolute()
                        .left(px(x))
                        .top(px(y))
                        .w(px(w))
                        .h(px(h))
                        .opacity(alpha_now)
                        .rounded(px(12.0))
                        .overflow_hidden()
                        .bg(Theme::surface_overlay())
                        .child(element),
                );
            }
        }
        div()
            .id("voice-grid")
            .size_full()
            .overflow_y_scroll()
            .bg(Theme::surface_base())
            .p(px(padding))
            .child(div().min_h(px(content.1)).flex().items_center().justify_center().child(wrap))
            .into_any_element()
    }

    /// Focus mode: the pinned track fills the page, the rest sits in a drawer at the bottom.
    fn voice_focus(&mut self, focus: Tile, others: Vec<Tile>, fullscreen: bool, cx: &mut Context<Self>) -> AnyElement {
        self.voice.panel.motion.reset();
        let main = self.voice_tile(&focus, Size::Xl, true, 0.0, cx);
        let collapsed = self.voice.panel.collapsed;
        let expanded = self.voice.panel.drawer_open;
        let min_height = 176.0;
        let max_height = (self.viewport_h * 0.55).max(min_height);
        let drawer = (!others.is_empty() && !collapsed).then(|| {
            let mut content = div()
                .id("voice-drawer-tiles")
                .flex()
                .flex_wrap()
                .gap(px(8.0))
                .justify_center()
                .content_start()
                .overflow_y_scroll()
                .pt(px(4.0))
                .h_full();
            for tile in &others {
                let element = self.voice_tile(tile, Size::Sm, false, 8.0, cx);
                let click_tile = tile.clone();
                content = content.child(
                    div()
                        .id(ElementId::Name(format!("voice-drawer-{}", tile.key).into()))
                        .relative()
                        .flex_none()
                        .w(px(160.0))
                        .h(px(96.0))
                        .rounded(px(8.0))
                        .overflow_hidden()
                        .bg(alpha(Theme::surface_overlay(), 0.9))
                        .shadow_lg()
                        .cursor_pointer()
                        .child(element)
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.voice.panel.drawer_open = false;
                            this.voice_pin(&click_tile, cx);
                        })),
                );
            }
            let dark = Theme::kind() != crate::theme::ThemeKind::Light;
            let from = alpha(tw::black(), if dark { 0.9 } else { 0.4 });
            let via = alpha(tw::black(), if dark { 0.6 } else { 0.2 });
            let _ = via;
            div()
                .absolute()
                .bottom_0()
                .left_0()
                .right_0()
                .h(px(self.voice.panel.drawer_height.unwrap_or(if expanded { max_height } else { min_height }).clamp(min_height, max_height)))
                .pt(px(24.0))
                .px(px(if fullscreen { 24.0 } else { 16.0 }))
                .bg(linear_gradient(0.0, linear_color_stop(from, 0.0), linear_color_stop(alpha(tw::black(), 0.0), 1.0)))
                .flex()
                .flex_col()
                .child(
                    div()
                        .id("voice-drawer-handle")
                        .cursor(gpui::CursorStyle::ResizeUpDown)
                        .flex_none()
                        .flex()
                        .justify_center()
                        .py(px(12.0))
                        .cursor(gpui::CursorStyle::ResizeUpDown)
                        .child(div().w(px(48.0)).h(px(6.0)).rounded_full().bg(alpha(Theme::surface_overlay(), 0.6)))
                        .on_mouse_down(MouseButton::Left, cx.listener(|this, event: &gpui::MouseDownEvent, _, _| {
                            let maximum = (this.viewport_h * 0.55).max(176.0);
                            let height = this.voice.panel.drawer_height.unwrap_or(if this.voice.panel.drawer_open { maximum } else { 176.0 });
                            this.voice.panel.drawer_drag = Some((f32::from(event.position.y), height));
                            this.voice.panel.drawer_drag_moved = false;
                        }))
                        .on_click(cx.listener(|this, _, _, cx| {
                            if this.voice.panel.drawer_drag_moved { this.voice_drawer_finish(cx); this.voice.panel.drawer_drag_moved = false; return; }
                            this.voice.panel.drawer_open = !this.voice.panel.drawer_open;
                            this.voice.panel.drawer_height = None;
                            cx.notify();
                        })),
                )
                .child(div().flex_1().min_h_0().child(content))
        });
        let backdrop = expanded.then(|| {
            div()
                .id("voice-drawer-backdrop")
                .absolute()
                .inset_0()
                .bg(alpha(tw::black(), if Theme::kind() == crate::theme::ThemeKind::Light { 0.2 } else { 0.5 }))
                .on_click(cx.listener(|this, _, _, cx| {
                    this.voice.panel.drawer_open = false;
                    cx.notify();
                }))
        });
        div()
            .relative()
            .size_full()
            .child(
                div()
                    .id("voice-focus-main")
                    .absolute()
                    .inset_0()
                    .bg(if focus.screen { tw::black() } else { Theme::surface_raised() })
                    .cursor_pointer()
                    .child(main)
                    .on_click(cx.listener(move |this, _, _, cx| this.voice_pin(&focus, cx))),
            )
            .children(backdrop)
            .children(drawer)
            .into_any_element()
    }

    fn voice_drawer_move(&mut self, y: f32, cx: &mut Context<Self>) {
        let Some((start_y, start_height)) = self.voice.panel.drawer_drag else { return };
        let delta = start_y - y;
        if delta.abs() < 4.0 && !self.voice.panel.drawer_drag_moved { return; }
        let height = (start_height + delta).clamp(176.0, (self.viewport_h * 0.55).max(176.0));
        self.voice.panel.drawer_drag_moved = true;
        self.voice.panel.drawer_height = Some(height);
        self.voice.panel.drawer_open = height > 226.0;
        cx.notify();
    }

    pub(crate) fn voice_drawer_finish(&mut self, cx: &mut Context<Self>) {
        if self.voice.panel.drawer_drag.take().is_none() { return; }
        if self.voice.panel.drawer_drag_moved {
            if self.voice.panel.drawer_height.unwrap_or(176.0) < 236.0 {
                self.voice.panel.drawer_height = Some(176.0);
                self.voice.panel.drawer_open = false;
            }
            cx.notify();
        }
    }

    /// A click on a track: pinned tracks unpin, others take the focus (`handleClick`).
    fn voice_pin(&mut self, tile: &Tile, cx: &mut Context<Self>) {
        eprintln!("voice: tile click {} (screen {}), pinned now {:?}", tile.user_id, tile.screen, self.voice.panel.pinned);
        self.voice.panel.drawer_open = false;
        self.voice.panel.drawer_height = None;
        let target = (tile.user_id.clone(), tile.screen);
        if self.voice.panel.pinned.as_ref() == Some(&target) {
            self.voice.panel.pinned = None;
        } else {
            self.voice.panel.pinned = Some(target);
        }
        cx.notify();
    }

    // --- the tile (CustomParticipantTile) --------------------------------------------------------------------------

    fn voice_tile(&mut self, tile: &Tile, size: Size, fill: bool, radius: f32, cx: &mut Context<Self>) -> AnyElement {
        let (avatar_size, inset, (pad_x, pad_y), icon_size, (text_size, line_height), name_max) = size.config();
        if tile.ringing {
            // `ringingPeer`: a pulsing raised tile with the called person, no info bar
            let face: AnyElement = match tile.avatar_url.as_deref().filter(|url| !url.is_empty()) {
                Some(url) => self.voice_avatar(Some(url), &tile.name, 56.0, 22.0, false, cx),
                None => div()
                    .size(px(56.0))
                    .rounded_full()
                    .bg(Theme::surface_overlay())
                    .flex()
                    .items_center()
                    .justify_center()
                    .text_size(px(20.0))
                    .text_color(Theme::text_primary())
                    .child(SharedString::from(tile.name.chars().next().map(|c| c.to_uppercase().to_string()).unwrap_or_default()))
                    .into_any_element(),
            };
            let face = crate::profile_effects::avatar(tile.user_id.parse().unwrap_or_default(), 56., face, self.voice.prefs.avatar_animation.playing(false));
            return gpui::paint_animation(
                ElementId::Name(format!("voice-ringing-{}", tile.key).into()),
                div()
                    .size_full()
                    .bg(Theme::surface_raised())
                    .flex()
                    .flex_col()
                    .items_center()
                    .justify_center()
                    .gap(px(8.0))
                    .p(px(16.0))
                    .child(face)
                    .child(div().max_w_full().truncate().text_size(px(14.0)).line_height(px(20.0)).text_color(Theme::text_primary()).child(crate::name_style::name(tile.user_id.parse::<i64>().ok(), tile.name.clone()))),
                gpui::PaintAnimation::Pulse { duration: std::time::Duration::from_secs(2), min_opacity: 0.5 },
            )
            .into_any_element();
        }
        let compact = size == Size::Sm && !fill && avatar_size < 60.0;
        let avatar_size = if compact { 56.0 } else { avatar_size };
        let speaking_now = ((tile.speaking && !tile.muted) || (!tile.screen && self.voice.board.speaking(&tile.user_id))) && !self.stores.blocked_users.contains_key(&tile.user_id);
        let menu_user = tile.user_id.clone();
        let streams = tile.screen;
        let blocked = self.stores.blocked_users.contains_key(&tile.user_id);
        let dark = Theme::kind() != crate::theme::ThemeKind::Light;
        let (h, s, l) = layout::participant_hsl(&tile.user_id, dark);
        let background: gpui::Rgba = if blocked { gpui::hsla(0.0, 0.4, if dark { 0.22 } else { 0.85 }, 1.0) } else { gpui::hsla(h, s, l, 1.0) }.into();
        let hover_group = SharedString::from(format!("voice-tile-{}", tile.key));
        let hovered = crate::ui::gif::hovered(&hover_group);
        // received picture still on its way: `isVideoLoading` (a watched stream, or a camera that is on)
        let watching = self.voice.watch.contains(&tile.user_id);
        let loading = tile.frame.is_none() && self.voice.media_open && !tile.mine && if tile.screen { watching } else { tile.camera_on };
        let mut root = div()
            .relative()
            .group(hover_group.clone())
            .size_full()
            .rounded(px(radius))
            .overflow_hidden()
            .bg(if tile.screen || tile.frame.as_ref().is_some_and(|frame| frame.size(0).height.0 > frame.size(0).width.0) { tw::black() } else { background })
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(move |this, event: &gpui::MouseDownEvent, window, cx| {
                    cx.stop_propagation();
                    eprintln!("voice: tile menu requested for {menu_user}");
                    this.open_voice_tile_menu(menu_user.clone(), streams, event.position, window, cx);
                }),
            );
        // the picture: the live frame, else the avatar (camera) or the stream card (screen share)
        if let Some(frame) = tile.frame.clone() {
            // a shared screen is never cropped, and neither is any tall picture (a phone's screen, even when it is sent as
            // a camera): the whole height shows and the rest of the tile stays black
            let size = frame.size(0);
            let tall = size.height.0 > size.width.0;
            root = root.child(
                img(frame)
                    // Keep intrinsic video dimensions out of tile layout. A
                    // portrait image in normal flow can exceed the tile before
                    // object-fit runs, then overflow_hidden clips the picture.
                    .absolute()
                    .inset_0()
                    .size_full()
                    .min_w_0()
                    .min_h_0()
                    .rounded(px(radius))
                    .object_fit(if tile.screen || tall { ObjectFit::Contain } else { ObjectFit::Cover }),
            );
        } else if tile.screen && watching {
            root = root.child(Self::voice_tile_loading(tile, size));
        } else if tile.screen {
            let user = tile.user_id.clone();
            // `canAddStream`: somebody else's stream is watched already
            let can_add = !tile.mine && self.voice.watch.iter().any(|other| *other != tile.user_id);
            let preview_size = match size { Size::Sm => 32.0, Size::Md => 56.0, Size::Lg => 64.0, Size::Xl => 80.0 };
            let face = self.voice_avatar(tile.avatar_url.as_deref(), &tile.name, preview_size, 16.0, speaking_now || hovered, cx);
            let face = crate::profile_effects::avatar(if blocked { 0 } else { tile.user_id.parse().unwrap_or_default() },
                preview_size, face, self.voice.prefs.avatar_animation.playing(speaking_now || hovered));
            if let Some(preview) = tile.preview.clone() {
                root = root.child(img(preview).absolute().inset_0().size_full().min_w_0().min_h_0().object_fit(ObjectFit::Contain).opacity(0.35));
            }
            root = root.child(
                div()
                    .absolute()
                    .inset_0()
                    .flex()
                    .flex_col()
                    .items_center()
                    .justify_center()
                    .gap(px(if size == Size::Sm { 2.0 } else { 4.0 }))
                    .bg(alpha(Theme::surface_raised(), 0.9))
                    .child(face)
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(4.0))
                            .text_size(px(text_size))
                            .line_height(px(line_height))
                            .font(crate::theme::inter(FontWeight::MEDIUM))
                            .text_color(Theme::text_secondary())
                            .child(div().max_w(px(name_max)).truncate().child(crate::name_style::name(tile.user_id.parse::<i64>().ok(), tile.name.clone())))
                            .child(tr("voice.startedStream")),
                    )
                    .child(
                        div()
                            .id(ElementId::Name(format!("voice-watch-{}", tile.key).into()))
                            .px(px(if size == Size::Sm { 10.0 } else { 24.0 }))
                            .py(px(if size == Size::Sm { 4.0 } else { 8.0 }))
                            .rounded_full()
                            .bg(Theme::surface_inset())
                            .hover(|s| s.bg(Theme::accent_primary()).text_color(tw::black()))
                            .cursor_pointer()
                            .text_size(px(if size == Size::Sm { 10.0 } else { 14.0 }))
                            .font(crate::theme::inter(FontWeight::MEDIUM))
                            .text_color(Theme::text_primary())
                            .child(tr("voice.screenShare.watchStream"))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                cx.stop_propagation();
                                this.voice_set_watch(std::iter::once(user.clone()).collect(), cx);
                                this.voice.panel.pinned = Some((user.clone(), true));
                            })),
                    )
                    .children(can_add.then(|| {
                        // `voice.addStream`: keeps the streams that are watched already
                        let add_user = tile.user_id.clone();
                        div()
                            .id(ElementId::Name(format!("voice-add-stream-{}", tile.key).into()))
                            .mt(px(4.0))
                            .px(px(12.0))
                            .py(px(6.0))
                            .flex()
                            .items_center()
                            .gap(px(4.0))
                            .rounded_full()
                            .border_1()
                            .border_color(alpha(tw::white(), 0.2))
                            .hover(|s| s.bg(alpha(tw::white(), 0.1)))
                            .cursor_pointer()
                            .text_size(px(12.0))
                            .font(crate::theme::inter(FontWeight::MEDIUM))
                            .text_color(Theme::text_primary())
                            .child(icon("icons/lucide-plus.svg", 16.0, Theme::text_primary()))
                            .child(tr("voice.addStream"))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                cx.stop_propagation();
                                let mut watched = this.voice.watch.clone();
                                watched.insert(add_user.clone());
                                this.voice_set_watch(watched, cx);
                            }))
                    })),
            );
        } else {
            let face: AnyElement = match tile.avatar_url.as_deref().filter(|url| !url.is_empty()) {
                _ if tile.skeleton => gpui::paint_animation(
                    ElementId::Name(format!("voice-skeleton-{}", tile.key).into()),
                    div().size(px(avatar_size)).rounded_full().bg(Theme::surface_inset()),
                    gpui::PaintAnimation::Pulse { duration: std::time::Duration::from_secs(2), min_opacity: 0.5 },
                )
                .into_any_element(),
                Some(url) => self.voice_avatar(Some(url), &tile.name, avatar_size, avatar_size * 0.4, speaking_now || hovered, cx),
                None => div()
                    .size(px(avatar_size))
                    .rounded_full()
                    .bg(Theme::accent_primary())
                    .flex()
                    .items_center()
                    .justify_center()
                            .child(icon("icons/lucide-user.svg", match size { Size::Sm => 24.0, Size::Md => 32.0, Size::Lg => 40.0, Size::Xl => 56.0 }, tw::black()))
                    .into_any_element(),
            };
            let face = crate::profile_effects::avatar(
                if blocked || tile.skeleton { 0 } else { tile.user_id.parse().unwrap_or_default() },
                avatar_size, face, self.voice.prefs.avatar_animation.playing(speaking_now || hovered),
            );
            root = root.child(
                div().absolute().inset_0().flex().items_center().justify_center().child(
                    // ring-[3px] ring-offset-[3px]: the speaking ring around the avatar
                    div()
                        .p(px(3.0))
                        .rounded_full()
                        .border(px(3.0))
                        .border_color(if speaking_now { Theme::accent_primary() } else { alpha(tw::black(), 0.0) })
                        .bg(if speaking_now { Theme::surface_base() } else { alpha(tw::black(), 0.0) })
                        .opacity(if blocked { 0.6 } else { 1.0 })
                        .child(face),
                ),
            );
        }
        if !tile.screen {
            if speaking_now && tile.frame.is_some() {
                root = root.child(div().absolute().inset_0().rounded(px(12.)).border_2().border_color(Theme::accent_primary()));
            }
            root = root.children(self.board_reactions(&tile.user_id, cx));
        }
        if loading && !tile.screen {
            root = root.child(Self::voice_tile_loading(tile, size));
        }
        // who watches this stream (`!hideViewersBadge`, only for our own stream or one we receive)
        if !fill && tile.screen && (tile.mine || tile.frame.is_some()) {
            if let Some(badge) = self.voice_viewers_badge(&tile.user_id, "tile", 32.0, cx) {
                root = root.child(div().absolute().top(px(8.0)).right(px(8.0)).child(badge));
            }
        }
        // bottom: the info bar (`hideInfoBar` in the focus layout)
        if !fill {
            let lead = if tile.screen {
                icon("icons/solar-screencast-bold-duotone.svg", icon_size, Theme::accent_primary_text()).into_any_element()
            } else if tile.deafened {
                icon("icons/jubbio-headphone-off.svg", icon_size, tw::red_400()).into_any_element()
            } else if tile.muted {
                icon("icons/jubbio-microphone-off.svg", icon_size, tw::red_400()).into_any_element()
            } else {
                icon("icons/jubbio-microphone.svg", icon_size, tw::white()).into_any_element()
            };
            root = root.child(
                div()
                    .absolute()
                    .bottom(px(inset))
                    .left(px(inset))
                    .right(px(inset))
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap(px(8.0))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(8.0))
                            .min_w_0()
                            .px(px(pad_x))
                            .py(px(pad_y))
                            .rounded(px(8.0))
                            .bg(alpha(tw::black(), 0.55))
                            .border_1()
                            .border_color(alpha(tw::white(), 0.1))
                            .shadow_lg()
                            .child(lead)
                            .children(if self.voice.status != VoiceStatus::Joined || tile.screen || blocked || tile.skeleton { None } else {
                                self.voice.guild_id.as_deref().zip(self.voice.channel_id.as_deref())
                                    .and_then(|(guild, channel)| self.voice_app_badge(guild, channel, &tile.user_id, cx))
                            })
                            .child(if tile.skeleton {
                                gpui::paint_animation(
                                    ElementId::Name(format!("voice-name-skeleton-{}", tile.key).into()),
                                    div().w(px(80.0)).h(px(16.0)).rounded(px(4.0)).bg(Theme::surface_inset()),
                                    gpui::PaintAnimation::Pulse { duration: std::time::Duration::from_secs(2), min_opacity: 0.5 },
                                )
                                .into_any_element()
                            } else {
                                div()
                                    .max_w(px(name_max))
                                    .truncate()
                                    .text_size(px(text_size))
                                    .line_height(px(line_height))
                                    .font(crate::theme::inter(FontWeight::SEMIBOLD))
                                    .text_color(tw::white())
                                    .child(crate::name_style::name(tile.user_id.parse::<i64>().ok(), tile.name.clone()))
                                    .into_any_element()
                            }),
                    )
                    // `isLocallyMuted`: the viewer silenced this person
                    .children((tile.locally_muted && !tile.muted && !tile.screen).then(|| {
                        div()
                            .id(ElementId::Name(format!("voice-local-mute-{}", tile.key).into()))
                            .px(px(pad_x))
                            .py(px(pad_y))
                            .rounded(px(6.0))
                            .bg(alpha(Theme::surface_raised(), 0.9))
                            .child(icon("icons/solar-volume-cross-bold-duotone.svg", 12.0, tw::red_400()))
                            .simple_tooltip(SharedString::from(format!("voice-local-mute-tip-{}", tile.key)), tr("voice.youMutedThisPerson"))
                    }))
                    // `canKick`: the red "Sesten At" key that shows while the pointer is over the tile
                    .children((tile.kickable && !tile.screen).then(|| {
                        let kick_user = tile.user_id.clone();
                        div()
                            .id(ElementId::Name(format!("voice-kick-{}", tile.key).into()))
                            .opacity(0.0)
                            .group_hover(hover_group.clone(), |style| style.opacity(1.0))
                            .px(px(pad_x))
                            .py(px(pad_y))
                            .rounded(px(6.0))
                            .bg(alpha(tw::red_500(), 0.8))
                            .hover(|style| style.bg(tw::red_500()))
                            .cursor_pointer()
                            .child(icon("icons/solar-user-cross-bold.svg", 14.0, tw::white()))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                cx.stop_propagation();
                                this.voice_tile_picked(kick_user.clone(), false, "voice-kick", cx);
                            }))
                            .simple_tooltip(SharedString::from(format!("voice-kick-tip-{}", tile.key)), "Sesten At")
                    })),
            );
        }
        if tile.screen && !blocked {
            root = root.children(self.screen_pen_layer(tile, cx));
        }
        use crate::ui::GifHover;
        root.id(hover_group.clone()).gif_hover(hover_group).into_any_element()
    }

    /// The loading overlay of a tile whose picture is on its way: a turning ring, "Video yükleniyor" and three bouncing dots.
    fn voice_tile_loading(tile: &Tile, size: Size) -> AnyElement {
        let compact = size == Size::Sm;
        let text = if tile.screen { crate::i18n::tr("voice.tile.streamLoading") } else { crate::i18n::tr("voice.tile.videoLoading") };
        let dot = |index: usize| {
            gpui::paint_animation(
                ElementId::Name(format!("voice-loading-dot-{}-{index}", tile.key).into()),
                div().relative().size(px(if compact { 6.0 } else { 8.0 })).rounded_full().bg(Theme::accent_primary()),
                gpui::PaintAnimation::Bounce { duration: std::time::Duration::from_secs(1), height: 4.0, phase: (2 - index) as f32 * 0.15 },
            )
        };
        div()
            .absolute()
            .inset_0()
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .gap(px(if compact { 6.0 } else { 16.0 }))
            .bg(alpha(Theme::surface_raised(), 0.95))
            .child(crate::ui::spinning(format!("voice-loading-ring-{}", tile.key), "icons/lucide-loader-circle.svg", if compact { 24.0 } else { 48.0 }, Theme::accent_primary()))
            .child(
                div()
                    .text_size(px(if compact { 10.0 } else { 14.0 }))
                    .font(crate::theme::inter(FontWeight::MEDIUM))
                    .text_color(Theme::text_secondary())
                    .child(text),
            )
            .child(div().flex().gap(px(4.0)).child(dot(0)).child(dot(1)).child(dot(2)))
            .into_any_element()
    }

    // --- overlays --------------------------------------------------------------------------------------------------

    fn voice_overlays(&mut self, name: &str, focus: Option<&Tile>, fullscreen: bool, cx: &mut Context<Self>) -> AnyElement {
        let screen_live = self.voice.snapshot.screen;
        let chat_open = self.voice.panel.chat_open;
        let stats_open = self.voice.stats_open;
        let in_dm_call = self.voice.guild_id.as_deref().is_some_and(|guild| guild.starts_with("dm-call-"));
        let show_chat = !in_dm_call || fullscreen;
        let pill = |id: &'static str| {
            div()
                .id(id)
                .h(px(40.0))
                .flex()
                .items_center()
                .rounded_full()
                .bg(alpha(tw::black(), 0.45))
                .border_1()
                .border_color(alpha(tw::white(), 0.1))
        };
        let channel_avatar = self.server.as_ref().and_then(|server| {
            if let crate::home::Fetch::Ready(categories) = &server.channels {
                categories.iter().flat_map(|category| category.channels.iter())
                    .find(|channel| Some(channel.id.as_str()) == self.voice.channel_id.as_deref())
                    .and_then(|channel| channel.avatar_url.clone())
            } else { None }
        });
        let channel_icon = if let Some(url) = channel_avatar.as_deref().filter(|url| !url.is_empty()) {
            self.avatar(Some(url), name, 24.0, 10.0, cx)
        } else { icon("icons/solar-volume-loud-bold-duotone.svg", 20.0, alpha(tw::white(), 0.7)).into_any_element() };
        // the inset on the left equals the gap above and below the picture or glyph inside the 40px pill (1px border)
        let left_pad = if channel_avatar.as_deref().is_some_and(|url| !url.is_empty()) { (38.0 - 24.0) / 2.0 } else { (38.0 - 20.0) / 2.0 };
        let top_left = div()
            .absolute()
            .top(px(16.0))
            .left(px(16.0))
            .flex()
            .items_center()
            .gap(px(8.0))
            .child(
                pill("voice-channel-pill")
                    .pl(px(left_pad))
                    .pr(px(12.0))
                    .gap(px(10.0))
                    .child(channel_icon)
                    .child(
                        div()
                            .max_w(px(220.0))
                            .truncate()
                            .text_size(px(14.0))
                            .font(crate::theme::inter(FontWeight::SEMIBOLD))
                            .text_color(tw::white())
                            .child(SharedString::from(name.to_owned())),
                    ),
            )
            .child(
                pill("voice-report")
                    .px(px(12.0))
                    .cursor_pointer()
                    .child(icon("icons/solar-flag-bold-duotone.svg", 20.0, tw::white()))
                    .on_click(cx.listener(|this, _, _, cx| {
                        if let Some(channel_id) = this.voice.channel_id.clone() {
                            this.open_report(crate::report_dialog::ReportTarget::Voice { channel_id }, cx);
                        }
                    })),
            )
            .children(screen_live.then(|| {
                div()
                    .h(px(40.0))
                    .px(px(14.0))
                    .flex()
                    .items_center()
                    .gap(px(8.0))
                    .rounded_full()
                    .bg(alpha(tw::red_500(), 0.9))
                    .shadow_lg()
                    .child(div().size(px(8.0)).rounded_full().bg(tw::white()))
                    .child(
                        div()
                            .text_size(px(12.0))
                            .font(crate::theme::inter(FontWeight::BOLD))
                            .text_color(tw::white())
                            .child(SharedString::from(crate::i18n::tr("server.live"))),
                    )
            }));
        // while we stream, the viewers of our own stream sit beside the live badge (`StreamViewersBadge className="h-10"`)
        let own_viewers = if screen_live { let me = self.me_id().unwrap_or_default(); self.voice_viewers_badge(&me, "live", 40.0, cx) } else { None };
        let top_left = top_left.children(own_viewers);
        // top right: the viewers of the focused stream and the quality the own stream goes out with (`!isDM`)
        let focus_viewers = match focus.filter(|tile| tile.screen) {
            Some(tile) => { let user = tile.user_id.clone(); self.voice_viewers_badge(&user, "focus", 32.0, cx) }
            None => None,
        };
        let live_quality = if in_dm_call { None } else { self.voice_live_quality_badge() };
        let quality = self
            .voice
            .snapshot
            .quality
            .get(&self.me_id().unwrap_or_default())
            .copied()
            .unwrap_or_default();
        let (quality_color, bars) = match quality {
            engine::Quality::Excellent => (tw::green_400(), 4),
            engine::Quality::Good => (tw::lime_400(), 3),
            engine::Quality::Poor => (tw::orange_400(), 2),
            engine::Quality::Lost => (tw::red_500(), 1),
            engine::Quality::Unknown => (Theme::text_tertiary(), 0),
        };
        let rtt = self.voice.snapshot.stats.as_ref().and_then(|stats| stats.rtt_ms);
        let mut signal = div().flex().items_end().gap(px(2.0)).h(px(12.0));
        for level in 1..=4 {
            signal = signal.child(
                div()
                    .w(px(3.0))
                    .h(px(level as f32 * 3.0))
                    .rounded(px(1.0))
                    .bg(quality_color)
                    .when(level > bars, |bar| bar.opacity(0.25)),
            );
        }
        let top_right = div()
            .absolute()
            .top(px(16.0))
            .right(px(16.0))
            .flex()
            .items_center()
            .gap(px(8.0))
            .children(focus_viewers)
            .children(live_quality)
            .child(
                pill("voice-room-stats")
                    .px(px(12.0))
                    .gap(px(8.0))
                    .cursor_pointer()
                    .relative()
                    .child(crate::ui::anchor::probe("voice-room-stats"))
                    .when(stats_open, |d| d.bg(alpha(tw::black(), 0.65)))
                    .child(signal)
                    .when_some(rtt, |d, rtt| {
                        d.child(div().text_size(px(12.0)).text_color(tw::white()).child(SharedString::from(format!("{rtt} ms"))))
                    })
                    .on_click(cx.listener(|this, _, _, cx| this.toggle_voice_stats(cx))),
            )
            .children(show_chat.then(|| {
                div()
                    .id("voice-chat-toggle")
                    .cursor_pointer()
                    .child(icon(
                        "icons/solar-dialog-bold.svg",
                        32.0,
                        if chat_open { Theme::accent_primary() } else { tw::white() },
                    ))
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.voice.panel.chat_open = !this.voice.panel.chat_open;
                        cx.notify();
                    }))
            }));
        let bottom_left = focus.map(|tile| {
            let face = self.avatar(tile.avatar_url.as_deref(), &tile.name, 32.0, 14.0, cx);
            let face = crate::profile_effects::avatar(tile.user_id.parse().unwrap_or_default(), 32., face, false);
            div()
                .absolute()
                .bottom(px(24.0))
                .left(px(24.0))
                .flex()
                .items_center()
                .gap(px(10.0))
                .child(face)
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .child(
                            div()
                                .max_w(px(200.0))
                                .truncate()
                                .text_size(px(14.0))
                                .line_height(px(20.0))
                                .font(crate::theme::inter(FontWeight::SEMIBOLD))
                                .text_color(tw::white())
                                .child(crate::name_style::name(tile.user_id.parse::<i64>().ok(), tile.name.clone())),
                        )
                        .children(tile.screen.then(|| {
                            div()
                                .flex()
                                .items_center()
                                .gap(px(4.0))
                                .text_size(px(12.0))
                                .text_color(alpha(tw::white(), 0.7))
                                .child(icon("icons/solar-screencast-bold.svg", 12.0, alpha(tw::white(), 0.7)))
                                .child(tr("voice.screenShare.sharing"))
                        })),
                )
        });
        let full = div()
            .id("voice-fullscreen")
            .absolute()
            .bottom(px(24.0))
            .right(px(24.0))
            .size(px(40.0))
            .flex()
            .items_center()
            .justify_center()
            .rounded_full()
            .bg(alpha(tw::black(), 0.45))
            .hover(|s| s.bg(alpha(tw::black(), 0.6)))
            .border_1()
            .border_color(alpha(tw::white(), 0.1))
            .cursor_pointer()
            .child(icon(
                if fullscreen { "icons/solar-quit-full-screen-bold-duotone.svg" } else { "icons/solar-full-screen-bold-duotone.svg" },
                20.0,
                alpha(tw::white(), 0.9),
            ))
            .on_click(cx.listener(|this, _, window, cx| {
                this.set_voice_fullscreen(!this.voice.panel.fullscreen, window);
                cx.notify();
            }));
        let top_fade = div()
            .absolute()
            .top_0()
            .left_0()
            .right_0()
            .h(px(96.0))
            .bg(linear_gradient(180.0, linear_color_stop(alpha(tw::black(), 0.5), 0.0), linear_color_stop(alpha(tw::black(), 0.0), 1.0)));
        let bottom_fade = div()
            .absolute()
            .bottom_0()
            .left_0()
            .right_0()
            .h(px(128.0))
            .bg(linear_gradient(0.0, linear_color_stop(alpha(tw::black(), 0.55), 0.0), linear_color_stop(alpha(tw::black(), 0.0), 1.0)));
        div()
            .absolute()
            .inset_0()
            .child(top_fade)
            .child(bottom_fade)
            .child(top_left)
            .child(top_right)
            .children(bottom_left)
            .child(full)
            .into_any_element()
    }

    // --- the floating control bar ---------------------------------------------------------------------------------

    fn voice_control_bar(&mut self, has_carousel: bool, cx: &mut Context<Self>) -> AnyElement {
        use gpui::rgb;
        use crate::menus::Owner;
        let stage = self.voice.stage_saved_mute.is_some();
        let social = !stage && self.voice.social.is_some();
        let ink = if social { rgb(0xf3ece6) } else { Theme::text_secondary() };
        let radius = if social { 12.0 } else { 8.0 };
        let shade = |top, base| linear_gradient(180., linear_color_stop(rgb(top), 0.), linear_color_stop(rgb(base), 1.));
        let muted = self.voice.self_mute || self.voice.self_deaf;
        let camera = self.voice.camera_active();
        let screen = self.voice.screen_active();
        let ptt = self.voice.ptt_mode();
        let ptt_active = self.voice.ptt_active;
        let collapsed = self.voice.panel.collapsed;
        let view_menu = self.open_menu.as_ref().is_some_and(|menu| matches!(menu.owner, crate::menus::Owner::VoiceView));
        let dark = Theme::is_dark();
        // size-10 button on `surface-inset` (25 % darker), 1px border
        // `tinted`: the key brings its own hover colour (GPUI allows one hover style per element)
        let button = |id: &'static str, tinted: bool| {
            div()
                .id(id)
                .size(px(40.0))
                .flex_none()
                .flex()
                .items_center()
                .justify_center()
                .rounded(px(radius))
                .cursor_pointer()
                .border_1()
                .border_color(Theme::border_strong())
                .bg(crate::theme::darker(Theme::surface_inset(), 0.25))
                .when(!tinted && !social, |d| d.hover(|s| s.bg(alpha(Theme::surface_inset(), 0.6))))
                .when(!tinted && social, |d| d.relative().group(id)
                    .border_color(gpui::transparent_black())
                    .bg(shade(0x423c3e, 0x302b30))
                    .child(crate::ui::raised_edge(radius).tint(rgb(0xffebd7)).hover_group(id))
                    .hover(|s| s.bg(rgb(0x504649))))
        };
        let tinted_button = |button: gpui::Stateful<gpui::Div>, group: &'static str, fill, edge| {
            let (rest, hover) = crate::ui::raised::raised_tinted_fills(fill);
            button.relative()
                .group(group)
                .border_color(gpui::transparent_black())
                .bg(rest)
                .hover(move |s| s.bg(hover))
                .child(crate::ui::raised_edge(radius).tint(edge).hover_group(group))
        };
        let chevron = |id: &'static str| {
            let expanded = self.open_menu.as_ref().is_some_and(|m| matches!((&m.owner, id),
                (Owner::VoiceQuick, "voice-bar-device-menu") | (Owner::VoiceCamera, "voice-bar-camera-menu")
                | (Owner::VoiceStream, "voice-bar-screen-menu")));
            div()
                .id(id)
                .absolute()
                .top(px(-2.0))
                .right(px(-2.0))
                .size(px(18.0))
                .rounded_full()
                .border_1()
                .border_color(Theme::border_strong())
                .when(dark, |d| d.border_color(alpha(tw::white(), gpui::RAISED_TOP)).border_raised())
                .bg(Theme::surface_raised())
                .when(social, |d| d.bg(if expanded { rgb(0x655249) } else { rgb(0x282328) })
                    .border_color(alpha(rgb(0xffefdc), 0.16)).hover(|s| s.bg(rgb(0x594b47))))
                .shadow_md()
                .flex_none()
                .flex()
                .items_center()
                .justify_center()
                .cursor_pointer()
                // the key sits on top of its button: it must not click the button underneath (camera / screen dialogs)
                .occlude()
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .child(crate::ui::anchor::probe(id))
                .child(icon(if expanded { "icons/lucide-chevron-up.svg" } else { "icons/lucide-chevron-down.svg" }, 12.0, ink))
        };
        let mic = {
            let transmitting = ptt && ptt_active;
            let color = if transmitting {
                Theme::accent_primary_text()
            } else if muted {
                Theme::danger()
            } else {
                ink
            };
            button("voice-bar-mic", muted && !transmitting)
                .when(stage, |d| d.debug_selector(|| "stage-mic".into()))
                .child(icon(
                    if muted { "icons/jubbio-microphone-bold-muted-26.svg" } else { "icons/solar-microphone-bold.svg" },
                    26.0,
                    color,
                ))
                .when(transmitting, |mic| {
                    mic.bg(Theme::accent_subtle())
                        .border_color(alpha(Theme::accent_primary(), 0.5))
                        .when(dark, |d| d.border_raised())
                })
                .when(muted && !transmitting, |mic| {
                    tinted_button(mic, "voice-bar-mic", tw::red_500(), tw::red_400())
                })
                .when(ptt, |d| d.opacity(if ptt_active { 1.0 } else { 0.5 }))
                .when(!ptt, |d| d.on_click(cx.listener(|this, _, _, cx| this.toggle_self_mute(cx))))
        };
        let mic = mic.simple_tooltip("voice-mic-tip", tr("voice.microphone"));
        let camera_button = button("voice-bar-camera", camera)
            .child(icon(
                "icons/solar-webcam-bold.svg",
                26.0,
                if camera { tw::yellow_400() } else { ink },
            ))
            .when(camera, |button| tinted_button(button, "voice-bar-camera", tw::yellow_500(), tw::yellow_400()))
            .on_click(cx.listener(|this, _, _, cx| this.toggle_voice_video(false, cx)))
            .simple_tooltip("voice-camera-tip", tr("voice.screenShare.camera"));
        let screen_button = button("voice-bar-screen", screen)
            .child(icon(
                "icons/solar-screencast-bold.svg",
                24.0,
                if screen { tw::green_400() } else { ink },
            ))
            .when(screen, |button| tinted_button(button, "voice-bar-screen", tw::green_500(), tw::green_400()))
            .on_click(cx.listener(|this, _, _, cx| this.toggle_voice_video(true, cx)))
            .simple_tooltip("voice-share-tip", tr("voice.screenShare.title"));
        let apps = self.voice_apps();
        let social_only = apps == [super::apps::App::Social];
        let active = self.voice_apps_open() || (social_only && social);
        let app_button = button("voice-bar-apps", active)
            .debug_selector(|| "voice-bar-apps".into())
            .child(crate::ui::anchor::probe("voice-bar-apps"))
            .child(icon(if social_only && !social { "icons/solar-box-minimalistic-bold.svg" }
                else { "icons/solar-widget-bold-duotone.svg" }, 22., if active { Theme::accent_primary_text() } else { ink }))
            .when(active, |d| d.bg(Theme::accent_subtle()).border_color(Theme::accent_primary()))
            .simple_tooltip("voice-apps-tip", if social_only { self.social_toggle_label() } else { tr("appDiscovery.title") })
            .on_click(cx.listener(|this, _, window, cx| this.toggle_voice_apps(window, cx)));
        let view_button = button("voice-bar-view", false)
            .child(crate::ui::anchor::probe("voice-bar-view"))
            .when(view_menu || self.voice.soundboard_open, |d| d.bg(if social { rgb(0x604e46) } else { alpha(Theme::surface_inset(), 0.6) }))
            .child(icon("icons/solar-menu-dots-bold.svg", 24.0, ink))
            .on_click(cx.listener(|this, _, window, cx| this.open_voice_view_menu(window, cx)));
        let leave = div()
            .id("voice-bar-leave")
            .h(px(40.0))
            .w(px(80.0))
            .flex()
            .items_center()
            .justify_center()
            .rounded(px(radius))
            .cursor_pointer()
            .border_1()
            .border_color(if dark { alpha(tw::white(), 0.24) } else { alpha(tw::red_900(), 0.30) })
            .when(dark, |d| d.border_raised())
            .bg(tw::red_500())
            .when(social, |d| d.bg(shade(0xda6456, 0xb54140)).border_color(alpha(rgb(0xffd7bc), 0.25)).border_raised())
            .hover(|s| s.bg(tw::red_600()))
            .child(icon("icons/solar-call-cancel-bold.svg", 24.0, tw::white()))
            .on_click(cx.listener(|this, _, _, cx| {
                this.voice.panel.pinned = None;
                this.leave_voice(cx);
            }));
        let leave = leave.simple_tooltip("voice-leave-tip", tr("server.leaveVoice"));
        // while a remote stream is watched the key splits: the left half leaves the stream, the chevron offers leaving the call
        let leave = if !self.voice.watch.is_empty() {
            div()
                .id("voice-bar-leave-split")
                .relative()
                .flex()
                .items_center()
                .child(
                    div()
                        .id("voice-bar-leave-stream")
                        .h(px(40.0))
                        .px(px(12.0))
                        .flex()
                        .items_center()
                        .justify_center()
                        .rounded_l(px(8.0))
                        .cursor_pointer()
                        .bg(tw::red_800())
                        .hover(|s| s.bg(tw::red_900()))
                        .child(icon("icons/solar-monitor-bold.svg", 24.0, tw::red_100()))
                        .on_click(cx.listener(|this, _, _, cx| this.voice_stop_watching(cx)))
                        .simple_tooltip("voice-leave-stream-tip", tr("voice.leaveStream")),
                )
                .child(
                    div()
                        .id("voice-bar-leave-menu")
                        .h(px(40.0))
                        .px(px(6.0))
                        .flex()
                        .items_center()
                        .justify_center()
                        .rounded_r(px(8.0))
                        .cursor_pointer()
                        .bg(tw::red_800())
                        .hover(|s| s.bg(tw::red_900()))
                        .child(crate::ui::anchor::probe("voice-bar-leave-menu"))
                        .child(icon("icons/lucide-chevron-down.svg", 16.0, tw::red_100()))
                        .on_click(cx.listener(|this, _, window, cx| this.open_voice_leave_menu(window, cx))),
                )
                .child(crate::ui::raised_edge(8.0))
                .into_any_element()
        } else {
            leave.into_any_element()
        };
        let carousel_toggle = has_carousel.then(|| {
            div()
                .id("voice-carousel-toggle")
                .absolute()
                .bottom(px(56.0))
                .left_0()
                .right_0()
                .flex()
                .justify_center()
                .child(
                    div()
                        .id("voice-carousel-button")
.h(px(32.0))
                        .px(px(12.0))
                        .flex()
                        .items_center()
                        .gap(px(8.0))
                        .rounded_full()
                        .bg(Theme::surface_base())
                        .hover(|s| s.bg(Theme::surface_raised()))
                        .border_1()
                        .border_color(Theme::border_default())
                        .shadow_lg()
                        .cursor_pointer()
                        .text_color(Theme::text_secondary())
                        .child(icon(
                            if collapsed { "icons/lucide-chevron-up.svg" } else { "icons/lucide-chevron-down.svg" },
                            14.0,
                            Theme::text_secondary(),
                        ))
                        .child(
                            div()
                                .text_size(px(12.0))
                                .font(crate::theme::inter(FontWeight::MEDIUM))
                                .child(tr(if collapsed { "server.showParticipants" } else { "server.hideParticipants" })),
                        )
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.voice.panel.collapsed = !this.voice.panel.collapsed;
                            cx.notify();
                        })),
                )
        });
        let group = div()
            .id("voice-control-group")
            .relative()
            .when(social || self.watch_participating(), |d| d.child(jubbio_ui::occluder::rounded_probe(16.0)))
            .flex()
            .items_center()
            .gap(px(4.0))
            .p(px(6.0))
            .rounded(px(16.0))
            .border_1()
            .border_color(alpha(Theme::surface_inset(), 0.5))
            .bg(crate::theme::darker(Theme::surface_overlay(), 0.10))
            .when(social, |d| d.bg(shade(0x30292c, 0x211d23)).border_color(alpha(rgb(0xfff2df), 0.13)).border_raised())
            .shadow_lg()
            .occlude()
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .on_click(|_, _, cx| cx.stop_propagation())
            .child(
                div()
                    .relative()
                    .flex()
                    .child(mic)
                    .child(chevron("voice-bar-device-menu").on_click(cx.listener(|this, _, window, cx| {
                        this.open_voice_device_menu_at("voice-bar-device-menu", window, cx)
                    }))),
            )
            .child(
                div().relative().flex().child(camera_button).child(
                    chevron("voice-bar-camera-menu").on_click(cx.listener(|this, _, window, cx| this.open_voice_camera_menu(window, cx))),
                ),
            )
            .child(
                div().relative().flex().child(screen_button).child(
                    chevron("voice-bar-screen-menu").on_click(cx.listener(|this, _, window, cx| this.open_voice_stream_menu(window, cx))),
                ),
            )
            .when(!apps.is_empty(), |d| d.child(app_button))
            .child(view_button)
            .when(stage && self.stage_width() >= 480., |group| group.child(Self::step_down(false, cx)))
            .child(div().w(px(1.0)).h(px(28.0)).mx(px(2.0)).bg(Theme::border_strong()))
            .child(leave);
        // the strip itself lets pointer events through (the fullscreen key sits in the same row); only the bar blocks
        div()
            .absolute()
            .bottom(px(24.0))
            .left_0()
            .right_0()
            .flex()
            .justify_center()
            .child(
                div()
                    .id("voice-control-bar")
                    .when(social, |bar| bar.on_hover(cx.listener(|this, hovered: &bool, _, cx| {
                        if let Some(view) = this.voice.social.as_mut() {
                            view.bar_hovered = *hovered;
                            if !view.hud_visible { cx.notify(); }
                        }
                    })))
                    .relative()
                    .flex()
                    .flex_col()
                    .items_center()
                    .occlude()
                    .on_click(|_, _, cx| cx.stop_propagation())
                    .child(group)
                    .children(carousel_toggle),
            )
            .into_any_element()
    }

    /// `ViewDropdownContent`: what the room shows, as the shared menu above the `…` button.
    fn open_voice_view_menu(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.open_menu.as_ref().is_some_and(|open| matches!(open.owner, crate::menus::Owner::VoiceView)) {
            self.open_menu = None;
            cx.notify();
            return;
        }
        let Some(anchor) = crate::ui::anchor::bounds("voice-bar-view") else { return };
        let entries = self.voice_view_entries();
        self.show_menu(crate::menus::Owner::VoiceView, entries, Vec::new(), anchor.origin, window, cx);
        if let Some(open) = &self.open_menu {
            open.menu.update(cx, |menu, _| {
                menu.set_toggle_trigger(anchor);
                menu.place_above_end(anchor, 8.0, window);
            });
        }
    }

    fn voice_view_entries(&self) -> Vec<crate::ui::MenuEntry> {
        use crate::ui::MenuEntry;
        let view = self.voice.panel.view;
        let mut entries = Vec::new();
        if self.voice.has_soundboard() {
            entries.push(MenuEntry::item("view-soundboard", tr("soundboard.title")).icon("icons/lucide-audio-lines.svg"));
            entries.push(MenuEntry::separator());
        }
        entries.extend([
            MenuEntry::heading(tr("voice.viewSettings")),
            MenuEntry::item("view-own", tr("voice.showOwnCamera")).checked(view.show_own_camera).keep_open(),
            MenuEntry::item("view-novideo", tr("voice.showNoVideo")).checked(view.show_without_video).keep_open(),
            MenuEntry::item("view-speakers", tr("voice.prioritizeSpeakers")).checked(view.prioritize_speakers).keep_open(),
            MenuEntry::separator(),
            MenuEntry::item("view-sounds", tr("voice.participantSounds")).checked(view.participant_sounds).keep_open(),
            MenuEntry::separator(),
            MenuEntry::heading(tr("voice.cameraAndStream")),
            MenuEntry::item("view-mirror", tr("voice.mirrorCamera")).checked(view.mirror_camera).keep_open(),
            MenuEntry::item("view-hidepreview", tr("voice.hideStreamPreview")).checked(view.hide_screen_preview).keep_open(),
            MenuEntry::separator(),
            MenuEntry::item("view-settings", tr("server.voiceSettings")).icon("icons/solar-settings-bold.svg"),
        ]);
        entries
    }

    pub(crate) fn voice_view_picked(&mut self, action: &str, menu: &gpui::Entity<crate::ui::Menu>, cx: &mut Context<Self>) {
        let view = &mut self.voice.panel.view;
        match action {
            "view-soundboard" => {
                self.voice.board.trigger = "voice-bar-view";
                self.toggle_voice_soundboard(cx);
                self.voice.panel.soundboard_focus = self.voice.soundboard_open;
                return;
            }
            "view-own" => view.show_own_camera = !view.show_own_camera,
            "view-novideo" => view.show_without_video = !view.show_without_video,
            "view-speakers" => view.prioritize_speakers = !view.prioritize_speakers,
            "view-sounds" => view.participant_sounds = !view.participant_sounds,
            "view-mirror" => view.mirror_camera = !view.mirror_camera,
            "view-hidepreview" => self.toggle_own_screen_preview(),
            "view-settings" => {
                self.open_settings(cx);
                self.settings_select_tab(crate::user_settings::Tab::Voice, cx);
                return;
            }
            _ => return,
        }
        if action != "view-hidepreview" { self.voice.panel.view.save(); }
        let entries = self.voice_view_entries();
        menu.update(cx, |menu, cx| menu.refresh_entries(entries, cx));
        cx.notify();
    }

    /// The fullscreen layer (`isFullscreen`: `fixed inset-0`): the conference above the whole window.
    pub(crate) fn voice_fullscreen_layer(&mut self, cx: &mut Context<Self>) -> Option<AnyElement> {
        if !self.voice.panel.fullscreen {
            return None;
        }
        let joined = self.voice.status != VoiceStatus::Idle;
        let (Some(guild), Some(channel)) = (self.voice.guild_id.clone(), self.voice.channel_id.clone()) else {
            self.voice.panel.fullscreen = false;
            return None;
        };
        if !joined {
            self.voice.panel.fullscreen = false;
            return None;
        }
        let name = self.voice.channel_name.clone().unwrap_or_default();
        self.voice_view_opened(cx);
        let conference = self.voice_conference(&guild, &channel, &name, true, cx);
        let chat = if self.voice.panel.chat_open { self.voice.panel.fullscreen_chat.take() } else { None };
        Some(div().absolute().inset_0().flex().bg(Theme::surface_base()).occlude().child(conference).children(chat).into_any_element())
    }

    /// Escape leaves the fullscreen layout (`handleKeyDown`).
    pub(crate) fn voice_escape(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        // A foreground menu or modal gets its own Escape before the activity
        // underneath. Closing a source picker must not also leave Seyir.
        if (self.voice_apps_open() || self.voice_app_expanded() || self.watch_participating())
            && (!self.native_surface_clear() || self.open_menu.is_some() || self.voice.picker.is_some()
                || self.voice.quality.is_some() || self.voice.blocked.is_some()
                || self.voice.permission.is_some() || self.voice.stream_stats.is_some())
        {
            return false;
        }
        if !self.voice.soundboard_open && self.voice_app_escape(cx) {
            return true;
        }
        if self.voice.snapshot.pen.active.is_some() {
            self.voice.panel.gesture = None;
            self.pen_command(super::pen::Command::Stop);
            cx.notify();
            return true;
        }
        if self.voice.soundboard_open {
            if self.voice.board.choices {
                self.voice.board.choices = false;
            } else if self.voice.board.menu {
                self.voice.board.menu = false;
            } else {
                self.toggle_voice_soundboard(cx);
            }
            cx.notify();
            return true;
        }
        // The room WebView handles its menu, emote wheel and captured mouse
        // before the host can leave fullscreen. An idle HUD is still escapable.
        if self.voice.social.as_ref().is_some_and(|room| room.room_owns_escape) {
            return true;
        }
        if !self.voice.panel.fullscreen {
            return false;
        }
        self.set_voice_fullscreen(false, window);
        cx.notify();
        true
    }

    /// Only restore the native window when this call took it fullscreen.
    pub(super) fn set_voice_fullscreen(&mut self, fullscreen: bool, window: &mut Window) {
        self.voice.panel.fullscreen = fullscreen;
        if fullscreen && !window.is_fullscreen() && !self.voice.panel.window_fullscreen {
            self.voice.panel.window_fullscreen = true;
            window.toggle_fullscreen();
        }
        self.voice_sync_window_fullscreen(window);
    }

    /// Whatever ended the room's fullscreen view, the window leaves the fullscreen the room view put it in.
    pub(crate) fn voice_sync_window_fullscreen(&mut self, window: &mut Window) {
        if !self.voice.panel.fullscreen && self.voice.panel.window_fullscreen {
            self.voice.panel.window_fullscreen = false;
            if window.is_fullscreen() {
                window.toggle_fullscreen();
            }
        }
    }
}

#[cfg(test)]
#[gpui::test]
fn room_fullscreen_restores_only_the_window_it_expanded(cx: &mut gpui::TestAppContext) {
    cx.update(jubbio_ui::init);
    cx.add_empty_window().update(|window, cx| {
        let home = cx.new(|cx| HomeView::create(cx, false));
        home.update(cx, |home, cx| {
            assert!(!window.is_fullscreen());
            home.set_voice_fullscreen(true, window);
            home.set_voice_fullscreen(true, window);
            assert!(window.is_fullscreen() && home.voice.panel.fullscreen);
            assert!(home.voice_escape(window, cx));
            assert!(!window.is_fullscreen() && !home.voice.panel.fullscreen);

            // A close request from the web view is handled on the next render.
            home.set_voice_fullscreen(true, window);
            home.voice.panel.fullscreen = false;
            home.voice_sync_window_fullscreen(window);
            assert!(!window.is_fullscreen());

            window.toggle_fullscreen();
            home.set_voice_fullscreen(true, window);
            assert!(home.voice_escape(window, cx));
            assert!(window.is_fullscreen() && !home.voice.panel.fullscreen);
        });
    });
}
