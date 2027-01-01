//! Voice applications share the room, its access checks and one presence slot.
//! A picker selection or a still-live profile invitation is required to enter.
#[cfg(test)]
mod gateway_tests;
mod model;
mod picker;
mod presence;
mod stage;
mod surface;

use super::VoiceStatus;
use crate::{
    home::HomeView,
    i18n::tr,
    theme::{alpha, Theme},
    ui::{icon, tooltip::SimpleTooltip, Button, ButtonSize},
};
use gpui::{div, img, prelude::*, px, AnyElement, Context, FontWeight, MouseButton, ObjectFit, SharedString, Window};
pub(super) use model::App;
pub(super) use presence::remote_app;
use std::{
    sync::{Arc, OnceLock},
    time::{Duration, Instant},
};

#[derive(Default)]
pub(super) struct State {
    picker: Option<picker::Picker>,
    invite: Option<Invite>,
    presence: presence::Presence,
    pub(super) roster: Option<App>,
    #[cfg(debug_assertions)]
    pub(super) preview_tuval: Option<String>,
    #[cfg(debug_assertions)]
    preview_profile: bool,
}

#[derive(Clone)]
struct Invite {
    guild: String,
    channel: String,
    user: String,
    app: App,
    at: Instant,
}

impl App {
    fn image(self) -> Arc<gpui::Image> {
        static IMAGES: [OnceLock<Arc<gpui::Image>>; 3] = [const { OnceLock::new() }; 3];
        IMAGES[self as usize]
            .get_or_init(|| {
                let bytes: &[u8] = match self {
                    Self::Seyir => include_bytes!("apps/seyir.webp"),
                    Self::Tuval => include_bytes!("apps/tuval.webp"),
                    Self::Social => include_bytes!("apps/social-room.webp"),
                };
                Arc::new(gpui::Image::from_bytes(gpui::ImageFormat::Webp, bytes.to_vec()))
            })
            .clone()
    }

    fn name(self) -> &'static str {
        match self {
            Self::Seyir => "Seyir",
            Self::Tuval => "Tuval",
            Self::Social => tr("roomActivities.socialTitle"),
        }
    }

    fn action(self, social: bool) -> &'static str {
        tr(match self {
            Self::Seyir => "watchTogether.title",
            Self::Tuval => "roomActivities.draw",
            Self::Social if social => "socialRoom.classicView",
            Self::Social => "socialRoom.enterRoom",
        })
    }
}

impl HomeView {
    pub(super) fn voice_apps(&self) -> Vec<App> {
        #[cfg(debug_assertions)]
        if self.voice.guild_id.as_deref() == Some("preview") {
            return App::ALL.to_vec();
        }
        if self.voice.status != VoiceStatus::Joined || self.me_id().is_none() {
            return vec![];
        }
        let (Some(guild), Some(channel)) = (self.voice.guild_id.as_deref(), self.voice.channel_id.as_deref()) else {
            return vec![];
        };
        let stage = self.voice.stage_saved_mute.is_some() || self.is_stage_channel(channel);
        App::ALL
            .into_iter()
            .filter(|app| match app {
                App::Seyir => self.voice_watch_available(),
                App::Tuval => !stage && !guild.starts_with("dm-call-") && self.voice_board_available(),
                App::Social => !stage && self.social_action_available(),
            })
            .collect()
    }

    pub(super) fn voice_apps_open(&self) -> bool {
        self.voice.panel.apps.picker.is_some()
    }

    pub(super) fn voice_app_escape(&mut self, cx: &mut Context<Self>) -> bool {
        if self.voice.panel.apps.picker.take().is_some() || self.voice.panel.apps.roster.take().is_some() {
            cx.notify();
        } else if self.close_tuval_preview(cx) {
            return true;
        } else if self.guild_shared.is_some() {
            self.close_shared(cx);
        } else if self.watch_participating() {
            self.dismiss_watch(cx);
        } else {
            return false;
        }
        true
    }

    pub(super) fn close_voice_apps(&mut self, cx: &mut Context<Self>) {
        self.voice.panel.apps.picker = None;
        self.voice.panel.apps.roster = None;
        self.close_tuval_preview(cx);
        if self.guild_shared.is_some() {
            self.close_shared(cx);
        }
        if self.watch_participating() {
            self.leave_watch(cx);
        }
    }

    fn launch_voice_app(&mut self, app: App, window: &mut Window, cx: &mut Context<Self>) {
        if !self.voice_apps().contains(&app) || !self.voice_room_on_screen() {
            return;
        }
        self.voice.panel.apps.picker = None;
        self.voice.panel.apps.roster = None;
        #[cfg(debug_assertions)]
        if self.voice.guild_id.as_deref() == Some("preview") {
            self.close_voice_apps(cx);
            match app {
                App::Seyir => self.preview_seyir("seyir", window, cx),
                App::Tuval => self.voice.panel.apps.preview_tuval = Some("board".into()),
                App::Social if self.voice.social.is_some() => self.close_social(cx),
                App::Social => self.open_social_view(cx),
            }
            cx.notify();
            return;
        }
        match app {
            App::Seyir => self.open_watch_together(window, cx),
            App::Tuval => {
                self.leave_watch(cx);
                if self.guild_shared.is_none() {
                    self.open_voice_board(cx);
                }
            }
            App::Social => {
                self.close_voice_apps(cx);
                self.toggle_social(window, cx);
            }
        }
        cx.notify();
    }

    fn close_tuval_preview(&mut self, _cx: &mut Context<Self>) -> bool {
        #[cfg(debug_assertions)]
        if self.voice.panel.apps.preview_tuval.take().is_some() {
            _cx.notify();
            return true;
        }
        false
    }

    pub(super) fn pump_voice_apps(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.voice.status == VoiceStatus::Idle {
            return;
        }
        if let Some(app) = self.voice.panel.apps.picker.as_mut().and_then(|p| p.submit.take()) {
            self.choose_voice_app(app, window, cx);
        }
        if let Some(invite) = self.voice.panel.apps.invite.take() {
            let matching = self.voice.guild_id.as_ref() == Some(&invite.guild)
                && self.voice.channel_id.as_ref() == Some(&invite.channel)
                && invite.at.elapsed() < Duration::from_secs(30)
                && self.app_for_peer(&invite.guild, &invite.channel, &invite.user) == Some(invite.app);
            if matching && self.voice.status == VoiceStatus::Joining {
                self.voice.panel.apps.invite = Some(invite);
            } else if matching
                && self.voice.status == VoiceStatus::Joined
                && self.can_join_app(&invite.guild, &invite.channel, invite.app)
                && (invite.app != App::Social || self.voice.social.is_none())
            {
                self.launch_voice_app(invite.app, window, cx);
            }
        }
        if self.voice.status == VoiceStatus::Joined {
            if self.watch_participating() && !self.voice_watch_available() {
                self.leave_watch(cx);
            }
            self.pump_watch_progress(cx);
            if self.guild_shared.is_some() && !self.voice_board_available() {
                self.close_shared(cx);
            }
            if self.voice_apps_open() && !self.voice_room_on_screen() {
                self.voice.panel.apps.picker = None;
            }
            self.sync_app_presence(cx);
        }
    }

    fn app_for_peer(&self, guild: &str, channel: &str, user: &str) -> Option<App> {
        if guild.starts_with("dm-call-") || guild.is_empty() {
            return None;
        }
        let live = self.voice.guild_id.as_deref() == Some(guild)
            && self.voice.channel_id.as_deref() == Some(channel)
            && self.voice.status == VoiceStatus::Joined;
        let app = if live && self.me_id().as_deref() == Some(user) {
            self.active_voice_app()?
        } else {
            let row = self.stores.voice_states.get(guild)?.get(user)?;
            if crate::gw_stores::voice::channel_id(row).as_deref() != Some(channel) {
                return None;
            }
            let session = crate::gw_stores::voice::participant_sid(row);
            if session.is_some_and(|sid| self.stores.voice_session_ended(sid)) {
                return None;
            }
            // The gateway removes an invitation immediately on exit. Never
            // resurrect one from older metadata that is still in transit.
            let app = App::read(row["voice_app"].as_str()?)?;
            if live
                && (self.voice.snapshot.remote_members.get(user).is_some_and(|peer| {
                    self.stores.voice_session_ended(&peer.sid) || session.is_some_and(|sid| sid != peer.sid)
                }) || self
                    .voice
                    .snapshot
                    .remote_apps
                    .get(user)
                    .is_some_and(|active| *active != app))
            {
                return None;
            }
            app
        };
        if app == App::Seyir && !super::watch_together::enabled_in(guild, false) {
            return None;
        }
        let room = self.current_room(guild, channel)?;
        if !self.room_mask(guild, &room, crate::permissions::VIEW_CHANNEL)
            || self
                .protected_rooms(guild)
                .is_some_and(|rooms| rooms.iter().any(|r| r.id == channel && !r.admitted))
            || (!room.is_nsfw && !self.room_preview_allowed(Some(guild), channel))
        {
            return None;
        }
        Some(app)
    }

    fn can_join_app(&self, guild: &str, channel: &str, app: App) -> bool {
        let Some(room) = self.current_room(guild, channel) else {
            return false;
        };
        self.room_mask(guild, &room, crate::permissions::CONNECT)
            && match app {
                App::Tuval => {
                    room.channel_type == "voice"
                        && !room.is_nsfw
                        && room.parent_id.is_none()
                        && self.room_mask(guild, &room, crate::permissions::USE_ACTIVITIES)
                        && self.room_mask(guild, &room, crate::chat::message_policy::READ_MESSAGE_HISTORY)
                }
                App::Seyir => super::watch_together::enabled_in(guild, false),
                App::Social => room.channel_type == "voice",
            }
    }

    pub(crate) fn voice_app_badge(
        &self,
        guild: &str,
        channel: &str,
        user: &str,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let app = self.app_for_peer(guild, channel, user)?;
        let id = user.parse::<i64>().ok()?;
        let own = self.me_id().as_deref() == Some(user);
        let bot = self
            .stores
            .users
            .get(user)
            .is_some_and(|row| row["is_bot"] == true || row["bot"] == true);
        Some(
            div()
                .id(SharedString::from(format!("voice-app-badge-{channel}-{user}")))
                .size(px(18.))
                .flex_none()
                .rounded(px(4.))
                .overflow_hidden()
                .cursor_pointer()
                .child(img(app.image()).size_full().object_fit(ObjectFit::Cover))
                .simple_tooltip(
                    format!("voice-app-badge-tip-{channel}-{user}"),
                    format!("{} · {}", app.name(), app.action(false)),
                )
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .on_click(cx.listener(move |this, _, _, cx| {
                    cx.stop_propagation();
                    this.open_profile_modal_for(id, bot, own, cx);
                }))
                .into_any_element(),
        )
    }

    #[cfg(debug_assertions)]
    pub(crate) fn voice_profile_fixture(&mut self) {
        self.voice.panel.apps.preview_profile = true;
    }

    fn profile_invitation(&self, guild: &str, user: &str) -> Option<(Invite, String, bool)> {
        #[cfg(debug_assertions)]
        if self.voice.panel.apps.preview_profile && guild == "qa-guild" && user == "10" {
            return Some((
                Invite {
                    guild: guild.into(),
                    channel: "preview".into(),
                    user: user.into(),
                    app: App::Seyir,
                    at: Instant::now(),
                },
                "Genel Sohbet".into(),
                true,
            ));
        }
        let me = self.me_id()?;
        let row = self.stores.voice_states.get(guild)?.get(user)?;
        let channel = crate::gw_stores::voice::channel_id(row)?;
        let app = self.app_for_peer(guild, &channel, user)?;
        let room = self.current_room(guild, &channel)?;
        let allowed = user != me && self.can_join_app(guild, &channel, app);
        let invite = Invite {
            guild: guild.into(),
            channel,
            user: user.into(),
            app,
            at: Instant::now(),
        };
        Some((invite, room.name, allowed))
    }

    pub(crate) fn voice_profile_app(&self, guild: &str, user: &str, cx: &mut Context<Self>) -> Option<AnyElement> {
        let (invite, room_name, allowed) = self.profile_invitation(guild, user)?;
        let app = invite.app;
        Some(
            div()
                .debug_selector(|| "voice-profile-app".into())
                .w_full()
                .min_w_0()
                .flex()
                .items_center()
                .gap(px(12.))
                .rounded(px(12.))
                .p(px(10.))
                .border_1()
                .border_color(Theme::border_subtle())
                .bg(alpha(Theme::surface_inset(), 0.6))
                .child(
                    img(app.image())
                        .size(px(44.))
                        .flex_none()
                        .rounded(px(8.))
                        .object_fit(ObjectFit::Cover),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .flex()
                        .flex_col()
                        .gap(px(2.))
                        .child(
                            div()
                                .truncate()
                                .text_size(px(14.))
                                .text_color(Theme::text_primary())
                                .font_weight(FontWeight::SEMIBOLD)
                                .child(app.name()),
                        )
                        .child(
                            div()
                                .min_w_0()
                                .flex()
                                .items_center()
                                .gap(px(4.))
                                .text_size(px(12.))
                                .text_color(Theme::text_secondary())
                                .child(icon("icons/solar-volume-loud-bold.svg", 14., Theme::text_secondary()))
                                .child(div().truncate().child(room_name)),
                        ),
                )
                .children(allowed.then(|| {
                    Button::new("voice-app-join", tr("guildTools.join"))
                        .size(ButtonSize::Sm)
                        .disabled(self.voice.status == VoiceStatus::Joining)
                        .on_click(cx.listener(move |this, _, _, cx| this.join_profile_app(invite.clone(), cx)))
                }))
                .into_any_element(),
        )
    }

    fn join_profile_app(&mut self, mut invite: Invite, cx: &mut Context<Self>) {
        #[cfg(debug_assertions)]
        if self.voice.panel.apps.preview_profile && invite.guild == "qa-guild" {
            return;
        }
        if self.voice.status == VoiceStatus::Joining
            || self.me_id().as_ref() == Some(&invite.user)
            || self.app_for_peer(&invite.guild, &invite.channel, &invite.user) != Some(invite.app)
            || !self.can_join_app(&invite.guild, &invite.channel, invite.app)
        {
            return;
        }
        let next = invite.clone();
        self.close_profile_modal(cx);
        self.close_user_popover(cx);
        // Keep all standard age, access, timeout and moderation gates. Queue the app
        // only after the normal join path has actually chosen the target room.
        if self.guard_room(
            &invite.guild,
            &invite.channel,
            true,
            move |this, cx| this.join_profile_app(next, cx),
            cx,
        ) {
            return;
        }
        let Some(room) = self.current_room(&invite.guild, &invite.channel) else {
            return;
        };
        self.guild_open_voice(invite.guild.clone(), invite.channel.clone(), room.name, cx);
        if self.voice.guild_id.as_ref() == Some(&invite.guild)
            && self.voice.channel_id.as_ref() == Some(&invite.channel)
            && matches!(self.voice.status, VoiceStatus::Joining | VoiceStatus::Joined)
        {
            invite.at = Instant::now();
            self.voice.panel.apps.invite = Some(invite);
            cx.notify();
        }
    }
}
