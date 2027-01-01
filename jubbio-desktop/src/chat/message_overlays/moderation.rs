//! Member moderation sheet and its request-scoped actions.
use super::*;

mod actions;
mod history;
mod modal;
mod sheet;

impl HomeView {
    pub(crate) fn select_member_moderation_action(&mut self, action: &str, cx: &mut Context<Self>) {
        // The sidebar's ban / kick / timeout entries open the web's modal directly (useGuildMemberActions).
        if self.message_ui.moderation.is_some() {
            match action {
                "timeout" => self.open_mod_modal(ModKind::Timeout, cx),
                "kick" => self.open_mod_modal(ModKind::Kick, cx),
                "ban" => self.open_mod_modal(ModKind::Ban, cx),
                "clear-timeout" => {
                    if let Some(state) = self.message_ui.moderation.as_mut() {
                        state.clear_confirm = true;
                    }
                }
                _ => {}
            }
        }
        cx.notify();
    }
    pub(crate) fn open_message_moderation(&mut self, message: &Message, cx: &mut Context<Self>) {
        if !self.message_can_moderate() {
            return;
        }
        let Some(user) = message
            .author
            .as_ref()
            .map(|author| author.id)
            .filter(|id| *id > 0)
            .or_else(|| message.author_id.parse().ok())
        else {
            return;
        };
        let guild = if message.guild_id.is_empty() {
            self.open_scope().and_then(|(guild, _)| guild).unwrap_or_default()
        } else {
            message.guild_id.clone()
        };
        self.open_guild_member_moderation(guild, user, cx);
    }

    /// Shared entry for a message author or the server-settings member table.
    pub(crate) fn open_guild_member_moderation(&mut self, guild: String, user: i64, cx: &mut Context<Self>) {
        self.open_member_moderation(guild, user, ModMember::default(), cx);
    }

    /// The sheet always opens (React shows its access-denied view instead of refusing); `member` is what
    /// the caller already knows and stands in while the detail is missing.
    pub(crate) fn open_member_moderation(
        &mut self,
        guild: String,
        user: i64,
        member: ModMember,
        cx: &mut Context<Self>,
    ) {
        if user <= 0 { return; }
        self.message_ui.serial = self.message_ui.serial.wrapping_add(1);
        let instance = self.message_ui.serial;
        self.message_ui.moderation = Some(Moderation {
            instance,
            user,
            guild: guild.clone(),
            detail: Value::Null,
            loading: true,
            busy: false,
            action: None,
            scroll: Default::default(),
            history: Vec::new(),
            history_cursor: None,
            history_busy: false,
            history_error: false,
            member,
            modal: None,
            clear_confirm: false,
            clearing: false,
            timeout_override: None,
            mute_busy: false,
            video_busy: false,
            stream_busy: false,
            pending_mute: None,
            video_off: false,
            stream_off: false,
        });
        self.run_in_background(
            move |api| {
                crate::rest::guilds::get_guild_member_detail(
                    &api,
                    &guild,
                    &user.to_string(),
                    Some(&crate::rest::guilds::GetGuildMemberDetailOpts { force: Some(true) }),
                )
                .map(|detail| serde_json::to_value(detail).unwrap_or_default())
            },
            move |this, result, cx| {
                if let Some(state) = this
                    .message_ui
                    .moderation
                    .as_mut()
                    .filter(|state| state.instance == instance)
                {
                    state.loading = false;
                    if let Ok(detail) = result {
                        state.detail = detail;
                    }
                    // the history mounts once the detail is settled
                    this.load_message_moderation_history(cx);
                }
                cx.notify();
            },
            cx,
        );
        cx.notify();
    }

    fn load_message_moderation_history(&mut self, cx: &mut Context<Self>) {
        let Some(state) = self.message_ui.moderation.as_ref() else {
            return;
        };
        if state.history_busy
            || !self.tools_online() || self.history_permissions_pending(&state.guild)
            || !self.resolved_guild_access(&state.guild).has(crate::chat::message_policy::MANAGE_MESSAGES)
        {
            return;
        }
        let (instance, guild, user, cursor) = (
            state.instance,
            state.guild.clone(),
            state.user,
            state.history_cursor.clone(),
        );
        let state = self.message_ui.moderation.as_mut().unwrap();
        state.history_busy = true;
        state.history_error = false;
        let current_guild = guild.clone();
        self.run_in_background(
            move |api| crate::rest::search::get_member_message_history(&api, &guild, user, cursor.as_deref()),
            move |this, result, cx| {
                let allowed = this.tools_online() && !this.history_permissions_pending(&current_guild)
                    && this.resolved_guild_access(&current_guild).has(crate::chat::message_policy::MANAGE_MESSAGES);
                if let Some(state) = this
                    .message_ui
                    .moderation
                    .as_mut()
                    .filter(|state| state.instance == instance)
                {
                    state.history_busy = false;
                    if !allowed {
                        state.history.clear();
                        state.history_cursor = None;
                        state.history_error = true;
                        cx.notify();
                        return;
                    }
                    match result {
                        Ok(page) => {
                            state.history_cursor = (!page.next_cursor.is_empty()).then_some(page.next_cursor);
                            let mut seen: std::collections::HashSet<_> =
                                state.history.iter().map(|message| message.id.clone()).collect();
                            for hit in page.messages {
                                if let Ok(raw) = serde_json::to_value(hit.message) {
                                    if let Ok(message) = serde_json::from_value::<Message>(raw) {
                                        if seen.insert(message.id.clone()) {
                                            state.history.push(message);
                                        }
                                    }
                                }
                            }
                        }
                        Err(_) => state.history_error = true,
                    }
                }
                cx.notify();
            },
            cx,
        );
        cx.notify();
    }

    pub(super) fn message_moderation_layer(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        self.message_ui.moderation.as_ref()?;
        self.member_moderation_sheet(window, cx)
    }
}
