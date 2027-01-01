//! Requests of the member sheet: timeout / ban / kick, clearing a timeout, the voice restrictions,
//! and the `member_updated` sync.
use super::sheet::VoiceToggle;
use super::*;

impl HomeView {
    /// `onApply` of the modal: the modal closes at once, the request runs, the sheet follows the result.
    pub(super) fn mod_modal_apply(&mut self, cx: &mut Context<Self>) {
        let Some(state) = self.message_ui.moderation.as_ref() else {
            return;
        };
        let Some(modal) = state.modal.as_ref() else { return };
        let (instance, guild, user, kind) = (state.instance, state.guild.clone(), state.user, modal.kind);
        let reason = modal.reason.read(cx).text().trim().to_owned();
        let reason = if reason.is_empty() {
            crate::i18n::tr("moderation.noReasonProvided").to_owned()
        } else {
            reason
        };
        let seconds = modal.seconds();
        let delete_seconds = modal.delete_seconds;
        if kind == ModKind::Timeout && !seconds.is_some_and(|seconds| seconds > 0) {
            self.toast(crate::auth::ToastKind::Error, crate::i18n::tr("moderation.selectValidDuration"), "", cx);
            return;
        }
        if guild.is_empty() || user <= 0 {
            self.toast(crate::auth::ToastKind::Error, crate::i18n::tr("moderation.guildOrMemberMissing"), "", cx);
            return;
        }
        if let Some(state) = self.message_ui.moderation.as_mut() {
            state.modal = None;
        }
        let until = |seconds: i64| (chrono::Utc::now() + chrono::Duration::seconds(seconds)).to_rfc3339();
        self.run_in_background(
            move |api| {
                use crate::rest::guilds;
                match kind {
                    ModKind::Timeout => guilds::timeout_member(
                        &api,
                        &guild,
                        &user.to_string(),
                        &guilds::TimeoutPayload { until: until(seconds.unwrap_or(0)), reason: Some(reason) },
                    )
                    .map(|_| true),
                    ModKind::Ban => guilds::ban_member(
                        &api,
                        &guild,
                        &guilds::BanPayload {
                            delete_message_seconds: Some(delete_seconds),
                            user_id: Some(user),
                            reason: Some(reason),
                            until: seconds.filter(|seconds| *seconds > 0).map(until),
                            ..Default::default()
                        },
                    )
                    .map(|_| true),
                    ModKind::Kick => {
                        guilds::bulk_kick_members(&api, &guild, &[user.to_string()]).map(|result| result.successful > 0)
                    }
                }
            },
            move |this, result, cx| {
                match result {
                    Ok(done) => {
                        // `useGuildMemberActions`: a kick that was not carried out is an error, the rest a success toast
                        let (toast_kind, text) = match kind {
                            ModKind::Timeout => (crate::auth::ToastKind::Success, "moderation.timeoutApplied"),
                            ModKind::Ban => (crate::auth::ToastKind::Success, "server.memberBanned"),
                            ModKind::Kick if done => (crate::auth::ToastKind::Success, "server.memberKicked"),
                            ModKind::Kick => (crate::auth::ToastKind::Error, "server.memberKickFailed"),
                        };
                        this.toast(toast_kind, crate::i18n::tr(text), "", cx);
                        let Some(state) =
                            this.message_ui.moderation.as_mut().filter(|state| state.instance == instance)
                        else {
                            return;
                        };
                        if kind == ModKind::Timeout {
                            state.timeout_override = Some(true);
                            state.detail["is_timed_out"] = Value::Bool(true);
                        } else if done {
                            this.message_ui.moderation = None;
                        }
                    }
                    Err(error) => this.toast(crate::auth::ToastKind::Error, &error.message, "", cx),
                }
                cx.notify();
            },
            cx,
        );
        cx.notify();
    }

    /// `handleClearTimeout` behind the confirm dialog.
    pub(super) fn mod_clear_timeout(&mut self, cx: &mut Context<Self>) {
        let Some(state) = self.message_ui.moderation.as_ref().filter(|state| !state.clearing) else {
            return;
        };
        let resolved = sheet::resolve(state);
        let (instance, guild, user) = (state.instance, state.guild.clone(), state.user);
        if guild.is_empty() || user <= 0 || !self.mod_perms(&guild, resolved.owner).timeout || resolved.owner {
            return;
        }
        let name = resolved.name;
        if let Some(state) = self.message_ui.moderation.as_mut() {
            state.clearing = true;
        }
        self.run_in_background(
            move |api| crate::rest::guilds::clear_member_timeout(&api, &guild, &user.to_string(), None).map(|_| ()),
            move |this, result, cx| {
                let current = this.message_ui.moderation.as_mut().filter(|state| state.instance == instance);
                match result {
                    Ok(()) => {
                        if let Some(state) = current {
                            state.clearing = false;
                            state.clear_confirm = false;
                            state.timeout_override = Some(false);
                            state.detail["is_timed_out"] = Value::Bool(false);
                        }
                        this.toast(
                            crate::auth::ToastKind::Success,
                            &crate::i18n::format("server.timeoutCleared", &[("name", &name)]),
                            "",
                            cx,
                        );
                    }
                    Err(_) => {
                        if let Some(state) = current {
                            state.clearing = false;
                        }
                    }
                }
                cx.notify();
            },
            cx,
        );
        cx.notify();
    }

    /// `handleToggleServerMute` / `handleToggleVideoDisabled` / `handleToggleStreamDisabled`.
    pub(super) fn mod_toggle_voice(&mut self, toggle: VoiceToggle, cx: &mut Context<Self>) {
        use crate::rest::voice::ItemVoiceStateAction as Action;
        let Some(state) = self.message_ui.moderation.as_ref() else {
            return;
        };
        let (instance, guild, user) = (state.instance, state.guild.clone(), state.user);
        let busy = match toggle {
            VoiceToggle::Mute => state.mute_busy,
            VoiceToggle::Video => state.video_busy,
            VoiceToggle::Stream => state.stream_busy,
        };
        let (channel, muted) = self.mod_voice_target(&guild, user, state.pending_mute);
        let Some(channel) = channel else { return };
        if guild.is_empty() || user <= 0 || busy {
            return;
        }
        let next = match toggle {
            VoiceToggle::Mute => !muted,
            VoiceToggle::Video => !state.video_off,
            VoiceToggle::Stream => !state.stream_off,
        };
        let action = match (toggle, next) {
            (VoiceToggle::Mute, true) => Action::Mute,
            (VoiceToggle::Mute, false) => Action::Unmute,
            (VoiceToggle::Video, true) => Action::DisableVideo,
            (VoiceToggle::Video, false) => Action::EnableVideo,
            (VoiceToggle::Stream, true) => Action::DisableStream,
            (VoiceToggle::Stream, false) => Action::EnableStream,
        };
        if let Some(state) = self.message_ui.moderation.as_mut() {
            match toggle {
                VoiceToggle::Mute => {
                    state.mute_busy = true;
                    state.pending_mute = Some(next);
                }
                VoiceToggle::Video => {
                    state.video_busy = true;
                    state.video_off = next;
                }
                VoiceToggle::Stream => {
                    state.stream_busy = true;
                    state.stream_off = next;
                }
            }
        }
        let target = (guild.clone(), user);
        self.run_in_background(
            move |api| {
                crate::rest::voice::update_voice_state(&api, &guild, &channel, &user.to_string(), &action).map(|_| ())
            },
            move |this, result, cx| {
                let ok = result.is_ok();
                if ok && matches!(toggle, VoiceToggle::Mute) {
                    // the other views (sidebar, participants) follow the store
                    if let Some(row) = this
                        .stores
                        .voice_states
                        .get_mut(&target.0)
                        .and_then(|rows| rows.get_mut(&target.1.to_string()))
                    {
                        row["server_mute"] = Value::Bool(next);
                    }
                }
                if let Some(state) = this.message_ui.moderation.as_mut().filter(|state| state.instance == instance) {
                    match toggle {
                        VoiceToggle::Mute => {
                            state.mute_busy = false;
                            state.pending_mute = None;
                        }
                        VoiceToggle::Video => {
                            state.video_busy = false;
                            if !ok {
                                state.video_off = !next;
                            }
                        }
                        VoiceToggle::Stream => {
                            state.stream_busy = false;
                            if !ok {
                                state.stream_off = !next;
                            }
                        }
                    }
                }
                if let Err(_) = result {
                }
                cx.notify();
            },
            cx,
        );
        cx.notify();
    }

    /// `useEventBus('member_updated')`: the timeout state follows remote changes while the sheet is open.
    pub(crate) fn moderation_member_event(&mut self, kind: &str, data: &Value, cx: &mut Context<Self>) -> bool {
        if !matches!(kind, "member_update" | "member_updated" | "guild_member_updated") {
            return false;
        }
        let Some(state) = self.message_ui.moderation.as_mut() else {
            return false;
        };
        let same_guild = crate::wire::id(&data["guild_id"]).is_some_and(|id| id == state.guild);
        let same_user = crate::wire::id(&data["user_id"]).is_some_and(|id| id == state.user.to_string());
        if !same_guild || !same_user {
            return false;
        }
        let until = &data["changes"]["timeout_until"];
        let timed_out = match until {
            Value::Null if data["changes"].get("timeout_until").is_some() => false,
            Value::String(text) if text.is_empty() => false,
            Value::Null => return false,
            _ => true,
        };
        state.timeout_override = Some(timed_out);
        if !state.detail.is_null() {
            state.detail["is_timed_out"] = Value::Bool(timed_out);
        }
        cx.notify();
        true
    }

    /// Leaves the sheet (and server settings) for a message of the history, like React's `navigate`.
    pub(crate) fn mod_jump_to(&mut self, channel: String, message: String, cx: &mut Context<Self>) {
        let Some(state) = self.message_ui.moderation.as_ref() else { return };
        if !state.history.iter().any(|row| row.id == message && row.channel_id == channel
            && self.moderation_row_allowed(&state.guild, row)) {
            return;
        }
        let Some(state) = self.message_ui.moderation.take() else { return };
        self.close_server_settings(cx);
        self.open_message_destination(Some(state.guild), channel, Some(message), cx);
        cx.notify();
    }
}
