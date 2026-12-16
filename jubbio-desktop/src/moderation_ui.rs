//! `moderationStore.ts`, `RestrictedMessageNotice.tsx`, `AccountRestrictions.tsx` (dialog + blocking page):
//! the account's sanctions, the composer notice and the appeal form.
use crate::{
    home::HomeView,
    input::{Edited, TextInput},
    rest::moderation::{ModerationStatus, Sanction, SanctionStatus},
    theme::{alpha, tw, Theme},
    ui::{icon, Dialog, SimpleTooltip},
};
use gpui::{div, prelude::*, px, AnyElement, Context, Entity, FontWeight, SharedString};
use std::collections::HashSet;

mod security;
pub(crate) use crate::rest::moderation::RestrictionKind as Action;

pub(crate) struct ModerationState {
    status: Option<ModerationStatus>,
    loading: bool,
    show_on_refresh: bool,
    startup_pending: bool,
    transport_blocked: bool,
    refresh_timer: Option<gpui::Task<()>>,
    /// Server clock minus ours, seconds.
    offset: i64,
    pub(crate) dialog_open: bool,
    appeal: Entity<TextInput>,
    appeal_busy: bool,
    appeal_error: bool,
    details: HashSet<String>,
    security: security::Security,
    /// When the status was last reloaded because the window came back (throttled to a minute).
    last_focus_refresh: Option<std::time::Instant>,
}

fn kind_of(value: &impl serde::Serialize) -> String {
    serde_json::to_value(value).ok().and_then(|v| v.as_str().map(str::to_owned)).unwrap_or_default()
}

fn restrictions_of(sanction: &Sanction) -> Vec<String> {
    let mut seen = Vec::new();
    for restriction in &sanction.restrictions {
        let name = kind_of(restriction);
        if !seen.contains(&name) {
            seen.push(name);
        }
    }
    seen
}

fn is_blocking(action: &Action) -> bool {
    matches!(action, Action::AccountSuspend | Action::AccountClose)
}

fn scope_matches(sanction: &Sanction, guild: Option<&str>) -> bool {
    sanction.guild_id.is_none() || sanction.guild_id.as_deref() == guild
}

fn deny_action(active: impl Iterator<Item = Action>, action: Action) -> Option<Action> {
    use Action::*;
    let writes = matches!(action, MessageSend | MessageReact | DmSend | FriendRequest | VoiceSpeak |
        VoiceCamera | VoiceStream | GuildCreate | GuildJoin | ProfileEdit | AppUse | AppManage |
        BotManage | PaymentPurchase);
    let voice = matches!(action, VoiceJoin | VoiceSpeak | VoiceCamera | VoiceStream);
    active.filter(|kind| is_blocking(kind) || *kind == action
        || (*kind == AccountReadOnly && writes) || (*kind == VoiceJoin && voice))
        .min_by_key(|kind| match kind { AccountClose => 0, AccountSuspend => 1, AccountReadOnly => 2, _ => 3 })
}

fn user_facing(kind: &str, part: &str) -> String {
    crate::i18n::lookup(&format!("moderation.userFacing.{}.{part}", kind.replace('.', "_"))).unwrap_or_default().to_owned()
}

/// `formatDuration`: minutes as "1 yıl 2 ay 3 gün 4 saat 5 dk".
fn duration_text(minutes: i64) -> String {
    let tr = |key: &str, count: i64| crate::i18n::format(key, &[("count", &count.to_string())]);
    if minutes <= 0 {
        return crate::i18n::tr("moderation.expired").to_owned();
    }
    let (years, months, days, hours, mins) =
        (minutes / (60 * 24 * 365), minutes % (60 * 24 * 365) / (60 * 24 * 30), minutes % (60 * 24 * 30) / (60 * 24), minutes % (60 * 24) / 60, minutes % 60);
    let mut parts = Vec::new();
    if years > 0 { parts.push(tr("moderation.time.years", years)); }
    if months > 0 { parts.push(tr("moderation.time.months", months)); }
    if days > 0 { parts.push(tr("moderation.time.days", days)); }
    if hours > 0 { parts.push(tr("moderation.time.hours", hours)); }
    if mins > 0 && years == 0 && months == 0 { parts.push(tr("moderation.time.minutes", mins)); }
    if parts.is_empty() { tr("moderation.time.minutes", 1) } else { parts.join(" ") }
}

impl HomeView {
    fn moderation_state(&mut self, cx: &mut Context<Self>) -> &mut ModerationState {
        if self.moderation.is_none() {
            let appeal = cx.new(|cx| {
                TextInput::new(crate::i18n::tr("moderation.appealPlaceholder"), false, cx)
                    .with_multiline()
                    .with_max_len(4000)
                    .with_text_size(13.0)
                    .with_placeholder_alpha(1.0)
            });
            cx.subscribe(&appeal, |_, _, _: &Edited, cx| cx.notify()).detach();
            self.moderation = Some(ModerationState {
                status: None,
                loading: false,
                show_on_refresh: false,
                startup_pending: false,
                transport_blocked: false,
                refresh_timer: None,
                offset: 0,
                dialog_open: false,
                appeal,
                appeal_busy: false,
                appeal_error: false,
                details: HashSet::new(),
                security: security::Security::new(cx),
                last_focus_refresh: None,
            });
        }
        self.moderation.as_mut().unwrap()
    }

    /// `refresh()`: the account's status; also on a `moderation_updated` event.
    pub(crate) fn moderation_start(&mut self, cx: &mut Context<Self>) {
        self.moderation_state(cx).startup_pending = true;
        self.moderation_refresh(cx);
    }

    pub(crate) fn moderation_rest_denied(&mut self, show_dialog: bool, cx: &mut Context<Self>) {
        if self.data().is_none() { return; }
        self.moderation_state(cx).show_on_refresh |= show_dialog;
        self.moderation_refresh(cx);
    }

    pub(crate) fn moderation_refresh(&mut self, cx: &mut Context<Self>) {
        let Some(session) = self.data().map(|data| data.session.clone()) else { return };
        let state = self.moderation_state(cx);
        if state.loading {
            return;
        }
        state.loading = true;
        let owner = state.appeal.clone();
        let prefetched = self.startup.moderation.take();
        let work = cx.background_spawn(async move {
            if let Some(rx) = prefetched {
                if let Ok(result) = rx.recv().await { return result; }
            }
            let api = crate::app_api::AppApi::for_session(session, 0)?;
            crate::rest::moderation::get_moderation_status(&api)
        });
        cx.spawn(async move |this, cx| {
            let result = work.await;
            let _ = this.update(cx, |this, cx| {
                let Some(state) = this.moderation.as_mut().filter(|state| state.appeal == owner) else { return };
                state.loading = false;
                if let Ok(status) = result {
                    this.moderation_apply(status, cx);
                }
                let state = this.moderation_state(cx);
                if std::mem::take(&mut state.startup_pending) && !state.transport_blocked {
                    this.start_gateway(cx);
                }
                let show_dialog = std::mem::take(&mut this.moderation_state(cx).show_on_refresh);
                if show_dialog && this.active_sanctions_iter().next().is_some() && !this.moderation_blocks_current_scope() {
                    this.open_moderation_dialog(cx);
                }
                this.moderation_schedule_expiry(cx);
                cx.notify();
            });
        }).detach();
    }

    fn moderation_apply(&mut self, mut status: ModerationStatus, cx: &mut Context<Self>) {
        let me = self.data().map(|d| d.me.id.to_string());
        if me.as_deref() != Some(status.user_id.as_str()) {
            return;
        }
        let Ok(revision) = status.revision.parse::<u128>() else { return };
        let state = self.moderation_state(cx);
        // never replace a newer revision with an older one
        if let Some(current) = &state.status {
            if revision < current.revision.parse::<u128>().unwrap_or(0) {
                return;
            }
        }
        // The gateway policy snapshot uses an empty guild ID for platform-wide sanctions.
        for sanction in &mut status.sanctions {
            if sanction.guild_id.as_deref() == Some("") {
                sanction.guild_id = None;
            }
        }
        state.offset = chrono::DateTime::parse_from_rfc3339(&status.server_now)
            .map_or(0, |server| server.timestamp() - chrono::Utc::now().timestamp());
        state.status = Some(status);
        self.voice_enforce_moderation(cx);
        if self.moderation_scope_blocked(self.channel_sidebar_guild().as_deref()) {
            self.overlay_close(cx);
        }
        if self.app_channel.as_ref().is_some_and(|app| !self.moderation_allows(Action::AppUse, Some(&app.guild))) {
            self.app_dispose(cx);
        }
        self.moderation_sync_transport(cx);
        self.moderation_schedule_expiry(cx);
        cx.notify();
    }

    pub(crate) fn moderation_can_connect(&self) -> bool {
        self.moderation_transport_allowed() && !self.moderation.as_ref().is_some_and(|state| state.startup_pending)
    }

    pub(crate) fn moderation_transport_allowed(&self) -> bool {
        !self.moderation_scope_blocked(None)
    }

    pub(crate) fn moderation_blocks_current_scope(&self) -> bool {
        self.moderation_scope_blocked(self.channel_sidebar_guild().as_deref())
    }

    pub(crate) fn moderation_requires_guild_check(&self, action: Action) -> bool {
        deny_action(
            self.active_sanctions_iter().filter(|row| row.guild_id.is_some())
                .flat_map(|row| row.restrictions.iter().cloned()),
            action,
        ).is_some()
    }

    fn moderation_scope_blocked(&self, guild: Option<&str>) -> bool {
        self.active_sanctions_iter().any(|row| {
            scope_matches(row, guild) && row.restrictions.iter().any(is_blocking)
        })
    }

    fn moderation_sync_transport(&mut self, cx: &mut Context<Self>) {
        let blocked = !self.moderation_transport_allowed();
        let state = self.moderation_state(cx);
        let was_blocked = std::mem::replace(&mut state.transport_blocked, blocked);
        if blocked && !was_blocked {
            self.stop_gateway();
        } else if !blocked && was_blocked && !state.startup_pending {
            self.start_gateway(cx);
        }
    }

    /// The `moderation` state of a restricted account's READY payload.
    pub(crate) fn moderation_ready(&mut self, value: &serde_json::Value, cx: &mut Context<Self>) {
        let me = self.data().map(|d| d.me.id.to_string());
        match serde_json::from_value::<ModerationStatus>(value.clone()) {
            Ok(status) if Some(status.user_id.as_str()) == me.as_deref() && status.revision.parse::<u128>().is_ok() => {
                self.moderation_apply_gateway_status(status, value, cx);
            }
            _ => self.moderation_refresh(cx),
        }
    }

    fn moderation_apply_gateway_status(&mut self, status: ModerationStatus, wire: &serde_json::Value, cx: &mut Context<Self>) {
        let complete = wire["appeals"].is_array() && wire["server_now"].is_string();
        let already_applied = !complete && self.moderation.as_ref().and_then(|state| state.status.as_ref())
            .is_some_and(|current| current.revision == status.revision);
        if !already_applied {
            self.moderation_apply(status, cx);
        }
        if !complete {
            self.moderation_refresh(cx);
        }
    }

    /// React `voiceModerationAllowed`: no active restriction of the account (or of the voice
    /// session's server; a `dm-call-` room counts as the account) stops `action`. While the status
    /// is not loaded yet the backend stays the authority, so nothing is blocked here.
    pub(crate) fn voice_moderation_allowed(&self, action: &str, guild: Option<&str>) -> bool {
        let guild = guild.filter(|id| !id.starts_with("dm-call-"));
        let action = match action {
            "voice.join" => Action::VoiceJoin,
            "voice.speak" => Action::VoiceSpeak,
            "voice.camera" => Action::VoiceCamera,
            "voice.stream" => Action::VoiceStream,
            _ => return false,
        };
        self.moderation_allows(action, guild)
    }

    /// React `guardVoiceModeration`: when `action` is not allowed the restrictions dialog opens.
    pub(crate) fn guard_voice_moderation(&mut self, action: &str, guild: Option<&str>, cx: &mut Context<Self>) -> bool {
        if self.voice_moderation_allowed(action, guild) {
            return true;
        }
        self.open_moderation_dialog(cx);
        false
    }

    /// React `AccountRestrictions` focus / `app_resumed` listener: a window that is shown again
    /// reloads the status, at most once a minute.
    pub(crate) fn moderation_refresh_on_focus(&mut self, cx: &mut Context<Self>) {
        if self.data().is_none() { return; }
        let now = std::time::Instant::now();
        let state = self.moderation_state(cx);
        if state.last_focus_refresh.is_some_and(|at| now.duration_since(at) < std::time::Duration::from_secs(60)) {
            return;
        }
        state.last_focus_refresh = Some(now);
        self.moderation_refresh(cx);
    }

    /// Applies this account's snapshot, or reloads it when the gateway sends an incomplete update.
    pub(crate) fn moderation_event(&mut self, kind: &str, data: &serde_json::Value, cx: &mut Context<Self>) -> bool {
        if kind == "moderation_action_rejected" {
            self.moderation_refresh(cx);
            return true;
        }
        if kind != "moderation_updated" {
            return false;
        }
        let me = self.data().map(|d| d.me.id.to_string());
        let addressed = crate::wire::id(data.get("user_id").unwrap_or(&data["status"]["user_id"]));
        if me.is_none() || addressed != me {
            return true;
        }
        let snapshot = &data["status"];
        if snapshot["sanctions"].is_array() {
            if let Ok(status) = serde_json::from_value::<ModerationStatus>(snapshot.clone()) {
                if Some(status.user_id.as_str()) == me.as_deref() && status.revision.parse::<u128>().is_ok() {
                    self.moderation_apply_gateway_status(status, snapshot, cx);
                    return true;
                }
            }
        }
        self.moderation_refresh(cx);
        true
    }

    /// React `handleUserModeration`: `{userId, action}` with `banned` or `sessions_ended` for the
    /// signed-in account closes the gateway and signs out.
    pub(crate) fn account_moderation_event(&mut self, kind: &str, data: &serde_json::Value, cx: &mut Context<Self>) -> bool {
        if kind != "user_moderation" {
            return false;
        }
        let me = self.data().map(|d| d.me.id.to_string());
        let target = crate::wire::id(&data["userId"]).or_else(|| crate::wire::id(&data["user_id"]));
        let action = data["action"].as_str().unwrap_or("");
        if me.is_some() && me == target && matches!(action, "ban" | "banned" | "sessions_ended") {
            self.sign_out(cx);
            return true;
        }
        false
    }

    /// Schedules a repaint for the moment the next active sanction runs out, so the header key, the
    /// composer notice and the blocking page follow the clock like React's one-second tick.
    fn moderation_schedule_expiry(&mut self, cx: &mut Context<Self>) {
        let now = self.moderation_now();
        let next = self.active_sanctions_iter()
            .filter_map(|s| s.expires_at.as_deref())
            .filter_map(|v| chrono::DateTime::parse_from_rfc3339(v).ok())
            .map(|d| d.timestamp() - now)
            .filter(|left| *left > 0)
            .min();
        let state = self.moderation_state(cx);
        // A suspended account has no gateway to receive a revocation.
        let wait = match (next, state.transport_blocked) {
            (Some(left), true) => Some((left as u64).min(60)),
            (Some(left), false) => Some(left as u64),
            (None, true) => Some(60),
            (None, false) => None,
        };
        let owner = state.appeal.clone();
        state.refresh_timer = wait.map(|wait| cx.spawn(async move |this, cx| {
            cx.background_executor().timer(std::time::Duration::from_secs(wait)).await;
            let _ = this.update(cx, |this, cx| {
                if this.moderation.as_ref().is_some_and(|state| state.appeal == owner) {
                    this.moderation_sync_transport(cx);
                    this.moderation_schedule_expiry(cx);
                    this.moderation_refresh(cx);
                    cx.notify();
                }
            });
        }));
    }

    /// React `AppHeader` `RestrictionsButton`: a warning triangle while a restriction that does not
    /// block the whole app is active; it opens the restrictions dialog.
    pub(crate) fn moderation_header_button(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let guild = self.channel_sidebar_guild();
        let count = self
            .active_sanctions_iter()
            .filter(|s| !s.restrictions.iter().any(is_blocking) || !scope_matches(s, guild.as_deref()))
            .count();
        if count == 0 {
            return None;
        }
        let label = crate::i18n::format("moderation.viewRestrictions", &[("count", &count.to_string())]);
        Some(
            div()
                .id("moderation-restrictions-button")
                .debug_selector(|| "moderation-restrictions-button".into())
                .size(px(28.0))
                .flex_none()
                .flex()
                .items_center()
                .justify_center()
                .rounded(px(6.0))
                .cursor_pointer()
                .occlude()
                .on_mouse_down(gpui::MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .simple_tooltip_at("moderation-restrictions-tip", [label], crate::ui::Side::Bottom)
                .child(icon("icons/solar-danger-triangle-bold.svg", 20.0, Theme::status_warning()))
                .on_click(cx.listener(|this, _, _, cx| {
                    cx.stop_propagation();
                    this.open_moderation_dialog(cx);
                }))
                .into_any_element(),
        )
    }

    fn moderation_now(&self) -> i64 {
        chrono::Utc::now().timestamp() + self.moderation.as_ref().map_or(0, |s| s.offset)
    }

    fn active_sanctions_iter(&self) -> impl Iterator<Item = &Sanction> {
        let now = self.moderation_now();
        self.moderation.as_ref().and_then(|state| state.status.as_ref()).into_iter()
            .flat_map(|status| &status.sanctions)
            .filter(move |row| row.status == SanctionStatus::Active && row.expires_at.as_deref().is_none_or(|date| {
                chrono::DateTime::parse_from_rfc3339(date).is_ok_and(|expires| expires.timestamp() > now)
            }))
    }

    fn moderation_denial(&self, action: Action, guild: Option<&str>) -> Option<Action> {
        deny_action(self.active_sanctions_iter().filter(|row| scope_matches(row, guild))
            .flat_map(|row| row.restrictions.iter().cloned()), action)
    }

    pub(crate) fn moderation_allows(&self, action: Action, guild: Option<&str>) -> bool {
        self.moderation_denial(action, guild).is_none()
    }

    pub(crate) fn guard_moderation(&mut self, action: Action, guild: Option<&str>, cx: &mut Context<Self>) -> bool {
        if self.moderation_allows(action, guild) {
            return true;
        }
        self.open_moderation_dialog(cx);
        false
    }

    pub(crate) fn guard_message_moderation(&mut self, guild: Option<&str>, cx: &mut Context<Self>) -> bool {
        let action = if guild.is_some() { Action::MessageSend } else { Action::DmSend };
        self.guard_moderation(action, guild, cx) && self.guard_guild_timeout(guild, cx)
    }

    pub(crate) fn moderation_action_notice(&self, action: Action, guild: Option<&str>, cx: &mut Context<Self>) -> Option<AnyElement> {
        self.moderation_denial(action, guild).map(|reason| self.render_moderation_notice(&kind_of(&reason), false, cx))
    }

    /// The restriction that stops the composer (`RestrictedMessageNotice`): account-wide ones first.
    pub(crate) fn moderation_composer_restriction(&self, guild: Option<&str>, dm: bool) -> Option<&'static str> {
        let action = if dm { Action::DmSend } else { Action::MessageSend };
        match self.moderation_denial(action, guild)? {
            Action::AccountClose => Some("account.close"),
            Action::AccountSuspend => Some("account.suspend"),
            Action::AccountReadOnly => Some("account.read_only"),
            Action::DmSend => Some("dm.send"),
            Action::MessageSend => Some("message.send"),
            _ => None,
        }
    }

    /// Whole-account suspension / closure that takes the app over.
    fn moderation_blocking(&self, guild: Option<&str>) -> Vec<Sanction> {
        self.active_sanctions_iter()
            .filter(|s| scope_matches(s, guild) && s.restrictions.iter().any(is_blocking))
            .cloned()
            .collect()
    }

    pub(crate) fn open_moderation_dialog(&mut self, cx: &mut Context<Self>) {
        self.moderation_state(cx).dialog_open = true;
        cx.notify();
    }

    pub(crate) fn close_moderation_dialog(&mut self, cx: &mut Context<Self>) -> bool {
        match self.moderation.as_mut().filter(|s| s.dialog_open) {
            Some(state) => {
                state.dialog_open = false;
                cx.notify();
                true
            }
            None => false,
        }
    }

    /// The composer replacement: a shield, the restriction's title and description, an arrow.
    pub(crate) fn moderation_notice(&self, kind: &'static str, cx: &mut Context<Self>) -> AnyElement {
        self.render_moderation_notice(kind, true, cx)
    }

    fn render_moderation_notice(&self, kind: &str, message: bool, cx: &mut Context<Self>) -> AnyElement {
        let tr = crate::i18n::tr;
        let description = if message && kind == "account.read_only" {
            tr("moderation.readOnlyMessageNotice").to_owned()
        } else {
            user_facing(kind, "description")
        };
        div()
            .id("moderation-notice")
            .w_full()
            .p(px(12.0))
            .flex()
            .items_center()
            .gap(px(12.0))
            .rounded(px(8.0))
            .border_1()
            .border_color(Theme::border_default())
            .bg(alpha(Theme::surface_overlay(), 0.4))
            .cursor_pointer()
            .hover(|s| s.bg(alpha(Theme::surface_overlay(), 0.6)))
            .child(icon("icons/solar-shield-warning-bold-duotone.svg", 28.0, Theme::status_warning()))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .child(
                        div()
                            .text_size(px(14.0))
                            .font(crate::theme::inter(FontWeight::MEDIUM))
                            .text_color(Theme::text_primary())
                            .child(SharedString::from(user_facing(kind, "title"))),
                    )
                    .child(div().text_size(px(12.0)).text_color(Theme::text_secondary()).child(SharedString::from(description))),
            )
            .child(icon("icons/lucide-arrow-right.svg", 20.0, Theme::accent_primary()))
            .on_click(cx.listener(|this, _, _, cx| this.open_moderation_dialog(cx)))
            .into_any_element()
    }

    fn moderation_send_appeal(&mut self, sanction: String, cx: &mut Context<Self>) {
        if self.moderation_pending(&sanction) || !self.active_sanctions_iter().any(|row| row.id == sanction) {
            return;
        }
        let Some(session) = self.data().map(|data| data.session.clone()) else { return };
        let Some(state) = self.moderation.as_mut().filter(|s| !s.appeal_busy) else { return };
        let body = state.appeal.read(cx).text().trim().to_owned();
        if body.chars().count() < 3 {
            return;
        }
        state.appeal_busy = true;
        state.appeal_error = false;
        let input = state.appeal.clone();
        cx.notify();
        let work = cx.background_spawn(async move {
            let api = crate::app_api::AppApi::for_session(session, 0)?;
            crate::rest::moderation::submit_appeal(&api, &sanction, &body)
        });
        cx.spawn(async move |this, cx| {
            let result = work.await;
            let _ = this.update(cx, |this, cx| {
                let Some(state) = this.moderation.as_mut().filter(|state| state.appeal == input) else { return };
                state.appeal_busy = false;
                state.appeal_error = result.is_err();
                if let Ok(appeal) = result {
                    if let Some(status) = state.status.as_mut() {
                        status.appeals.retain(|entry| entry.id != appeal.id);
                        status.appeals.push(appeal);
                    }
                    input.update(cx, |input, cx| input.set_text("", cx));
                    this.moderation_refresh(cx);
                }
                cx.notify();
            });
        }).detach();
    }

    /// One sanction as a card: title, expandable description, reason, scope / time pills, past answers, appeal.
    fn moderation_card(&self, sanction: &Sanction, cx: &mut Context<Self>) -> AnyElement {
        let tr = crate::i18n::tr;
        let state = self.moderation.as_ref().unwrap();
        let now = self.moderation_now();
        let kinds = restrictions_of(sanction);
        let open = state.details.contains(&sanction.id);
        let appeals: Vec<_> = state
            .status
            .as_ref()
            .map(|s| s.appeals.iter().filter(|a| a.sanction_id == sanction.id).cloned().collect())
            .unwrap_or_default();
        let remaining = sanction.expires_at.as_deref().and_then(|v| chrono::DateTime::parse_from_rfc3339(v).ok()).map(|d| {
            let minutes = ((d.timestamp() - now).max(0) + 59) / 60;
            format!("{} {}", duration_text(minutes), crate::i18n::tr("moderation.remaining_short"))
        });
        let pill = |path: &'static str, text: String| {
            div()
                .flex()
                .items_center()
                .gap(px(6.0))
                .px(px(10.0))
                .py(px(4.0))
                .rounded_full()
                .bg(alpha(Theme::surface_overlay(), 0.6))
                .text_size(px(11.0))
                .font(crate::theme::inter(FontWeight::MEDIUM))
                .text_color(Theme::text_secondary())
                .child(icon(path, 12.0, Theme::text_secondary()))
                .child(SharedString::from(text))
        };
        let id = sanction.id.clone();
        let reason = if sanction.reason == "MODERATION_LEGACY_DISABLED" {
            tr("moderation.legacyReason").to_owned()
        } else {
            sanction.reason.clone()
        };
        let mut card = div()
            .flex()
            .flex_col()
            .gap(px(16.0))
            .child(
                div()
                    .p(px(12.0))
                    .rounded(px(14.0))
                    .bg(alpha(Theme::surface_overlay(), 0.4))
                    .border_1()
                    .border_color(Theme::border_subtle())
                    .flex()
                    .flex_col()
                    .gap(px(10.0))
                    .child(
                        div()
                            .text_size(px(14.0))
                            .font(crate::theme::inter(FontWeight::SEMIBOLD))
                            .text_color(Theme::text_primary())
                            .child(SharedString::from(kinds.iter().map(|k| user_facing(k, "title")).collect::<Vec<_>>().join(", "))),
                    )
                    .when(open, |c| {
                        c.child(div().flex().flex_col().gap(px(6.0)).text_size(px(13.0)).line_height(px(20.0)).text_color(Theme::text_secondary()).children(
                            kinds.iter().map(|k| SharedString::from(user_facing(k, "description"))),
                        ))
                    })
                    .child(
                        div()
                            .id(SharedString::from(format!("moderation-details-{id}")))
                            .flex()
                            .items_center()
                            .gap(px(4.0))
                            .cursor_pointer()
                            .text_size(px(12.0))
                            .font(crate::theme::inter(FontWeight::MEDIUM))
                            .text_color(Theme::accent_primary())
                            .child(icon(
                                if open { "icons/solar-alt-arrow-up-bold.svg" } else { "icons/solar-alt-arrow-down-bold.svg" },
                                14.0,
                                Theme::accent_primary(),
                            ))
                            .child(if open {
                                crate::i18n::tr("moderation.hideDetails")
                            } else {
                                crate::i18n::tr("admin.viewDetails")
                            })
                            .on_click(cx.listener({
                                let id = id.clone();
                                move |this, _, _, cx| {
                                    if let Some(state) = this.moderation.as_mut() {
                                        if !state.details.remove(&id) {
                                            state.details.insert(id.clone());
                                        }
                                    }
                                    cx.notify();
                                }
                            })),
                    )
                    .child(
                        div()
                            .pt(px(4.0))
                            .border_t_1()
                            .border_color(alpha(Theme::border_subtle(), 0.5))
                            .child(
                                div()
                                    .mb(px(4.0))
                                    .text_size(px(11.0))
                                    .font(crate::theme::inter(FontWeight::MEDIUM))
                                    .text_color(Theme::text_muted())
                                    .child(crate::i18n::tr("moderation.reasonLabel")),
                            )
                            .child(div().text_size(px(13.0)).line_height(px(20.0)).text_color(Theme::text_primary()).child(SharedString::from(reason))),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_wrap()
                            .items_center()
                            .gap(px(8.0))
                            .child(if sanction.guild_id.is_some() {
                                pill("icons/lucide-server.svg", tr("moderation.communityScopeLabel").to_owned())
                            } else {
                                pill("icons/solar-global-bold-duotone.svg", tr("moderation.platformScope").to_owned())
                            })
                            .child(pill(
                                "icons/lucide-clock-tooltip.svg",
                                remaining.unwrap_or_else(|| tr("moderation.permanent").to_owned()),
                            )),
                    ),
            );
        for answer in appeals.iter().filter(|a| a.response.as_deref().is_some_and(|r| !r.is_empty())) {
            card = card.child(
                div()
                    .px(px(16.0))
                    .py(px(12.0))
                    .rounded(px(14.0))
                    .bg(alpha(Theme::surface_overlay(), 0.5))
                    .border_1()
                    .border_color(Theme::border_subtle())
                    .child(
                        div()
                            .mb(px(6.0))
                            .text_size(px(11.0))
                            .font(crate::theme::inter(FontWeight::SEMIBOLD))
                            .text_color(Theme::text_muted())
                            .child(SharedString::from(
                                crate::i18n::lookup(&format!("moderation.status.{}", answer.status)).unwrap_or_default().to_uppercase(),
                            )),
                    )
                    .child(
                        div()
                            .text_size(px(13.0))
                            .line_height(px(20.0))
                            .text_color(Theme::text_primary())
                            .child(SharedString::from(answer.response.clone().unwrap_or_default())),
                    ),
            );
        }
        card.into_any_element()
    }

    fn moderation_pending(&self, sanction: &str) -> bool {
        self.moderation
            .as_ref()
            .and_then(|state| state.status.as_ref())
            .is_some_and(|status| status.appeals.iter().any(|a| a.sanction_id == sanction && matches!(a.status.as_str(), "open" | "in_review")))
    }

    /// The appeal form of one sanction (the send key lives in the footer, like React's `SubmitButton`).
    fn moderation_appeal_section(&self, sanction: &str, cx: &mut Context<Self>) -> AnyElement {
        let tr = crate::i18n::tr;
        let state = self.moderation.as_ref().unwrap();
        if self.moderation_pending(sanction) {
            return div()
                .px(px(16.0))
                .py(px(12.0))
                .flex()
                .items_center()
                .gap(px(8.0))
                .rounded(px(14.0))
                .bg(alpha(Theme::status_warning(), 0.1))
                .border_1()
                .border_color(alpha(Theme::status_warning(), 0.2))
                .child(icon("icons/lucide-clock-tooltip.svg", 16.0, Theme::status_warning()))
                .child(
                    div()
                        .text_size(px(13.0))
                        .font(crate::theme::inter(FontWeight::MEDIUM))
                        .text_color(Theme::status_warning())
                        .child(tr("moderation.appealPending")),
                )
                .into_any_element();
        }
        let length = state.appeal.read(cx).text().chars().count();
        div()
            .flex()
            .flex_col()
            .gap(px(10.0))
            .child(
                div()
                    .text_size(px(12.0))
                    .font(crate::theme::inter(FontWeight::MEDIUM))
                    .text_color(Theme::text_secondary())
                    .child(tr("moderation.appealLabel")),
            )
            .child(
                div()
                    .min_h(px(84.0))
                    .px(px(14.0))
                    .py(px(4.0))
                    .rounded(px(10.0))
                    .bg(alpha(Theme::surface_overlay(), 0.4))
                    .border_1()
                    .border_color(Theme::border_subtle())
                    .child(state.appeal.clone()),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(if state.appeal_error {
                        div().text_size(px(11.0)).font(crate::theme::inter(FontWeight::MEDIUM)).text_color(tw::red_400()).child(tr("moderation.failed"))
                    } else {
                        div().text_size(px(11.0)).text_color(alpha(Theme::text_muted(), 0.7)).child(tr("moderation.appealHint"))
                    })
                    .child(
                        div()
                            .text_size(px(11.0))
                            .font(crate::theme::tabular(crate::theme::inter(FontWeight::MEDIUM)))
                            .text_color(if length > 3800 { tw::amber_400() } else { alpha(Theme::text_muted(), 0.6) })
                            .child(SharedString::from(format!("{length}/4000"))),
                    ),
            )
            .into_any_element()
    }

    /// `SubmitButton` of the appeal: disabled below three characters or while sending.
    fn moderation_appeal_button(&self, sanction: String, cx: &mut Context<Self>) -> crate::ui::Button {
        let state = self.moderation.as_ref().unwrap();
        let short = state.appeal.read(cx).text().trim().chars().count() < 3;
        let button = crate::ui::Button::new("moderation-send-appeal", crate::i18n::tr("moderation.sendAppeal"))
            .icon("icons/solar-plain-bold-duotone.svg")
            .disabled(short || state.appeal_busy);
        if short || state.appeal_busy {
            button
        } else {
            button.on_click(cx.listener(move |this, _, _, cx| this.moderation_send_appeal(sanction.clone(), cx)))
        }
    }

    /// A square outline key of the footer.
    fn moderation_footer_key(id: &'static str, content: impl IntoElement) -> gpui::Stateful<gpui::Div> {
        div()
            .id(id)
            .size(px(36.0))
            .flex_none()
            .flex()
            .items_center()
            .justify_center()
            .rounded(px(10.0))
            .border_1()
            .border_color(Theme::border_default())
            .bg(alpha(Theme::surface_inset(), 0.3))
            .cursor_pointer()
            .hover(|s| s.bg(Theme::interactive_muted()))
            .child(content)
    }

    /// The dialog behind the composer notice, and the blocking page for suspended / closed accounts.
    pub(crate) fn moderation_layer(&mut self, window: &mut gpui::Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        let guild = self.channel_sidebar_guild();
        let blocking = self.moderation_blocking(guild.as_deref());
        // React: the dialog closes by itself once no sanction is active any more
        if self.active_sanctions_iter().next().is_none() {
            if let Some(state) = self.moderation.as_mut().filter(|s| s.dialog_open) {
                state.dialog_open = false;
            }
        }
        let dialog = self.moderation.as_ref().is_some_and(|s| s.dialog_open);
        let tr = crate::i18n::tr;
        if !blocking.is_empty() {
            // the devices, the 2FA status and the security dialogs of the page
            self.moderation_security_start(cx);
            let close = blocking.iter().any(|s| s.restrictions.contains(&Action::AccountClose));
            let kind = if close { "account.close" } else { "account.suspend" };
            // `canAppeal`: a blocking sanction without a pending appeal
            let target = blocking.iter().find(|s| !self.moderation_pending(&s.id)).map(|s| s.id.clone());
            let first = blocking[0].id.clone();
            let mut content = div().flex().flex_col().gap(px(12.0));
            for sanction in &blocking {
                content = content.child(self.moderation_card(sanction, cx));
            }
            content = content.child(self.moderation_appeal_section(target.as_deref().unwrap_or(&first), cx));
            let (security_shown, export_error, loading) = {
                let state = self.moderation.as_ref().unwrap();
                (state.security.shown, state.security.export_error, state.loading)
            };
            if export_error {
                content = content.child(div().text_size(px(11.0)).font(crate::theme::inter(FontWeight::MEDIUM)).text_color(Theme::destructive()).child(tr("moderation.failed")));
            }
            if security_shown {
                content = content.child(self.moderation_security_section(window, cx));
            }
            let refresh = Self::moderation_footer_key(
                "moderation-refresh",
                if loading {
                    crate::ui::spinner("moderation-refresh-spin", 16.0, Theme::text_secondary()).into_any_element()
                } else {
                    icon("icons/lucide-refresh-cw.svg", 16.0, Theme::text_secondary()).into_any_element()
                },
            );
            let refresh = if loading {
                refresh.opacity(0.5).cursor_not_allowed()
            } else {
                refresh.on_click(cx.listener(|this, _, _, cx| this.moderation_refresh(cx)))
            };
            let actions = Self::moderation_footer_key(
                "moderation-actions",
                div()
                    .relative()
                    .child(crate::ui::anchor::probe("moderation-actions"))
                    .child(icon("icons/lucide-more-horizontal.svg", 16.0, Theme::text_secondary())),
            )
            .debug_selector(|| "moderation-actions".into())
            .on_click(cx.listener(|this, _, window, cx| this.moderation_actions_menu(window, cx)));
            let page = div()
                .id("moderation-blocking")
                .debug_selector(|| "moderation-blocking".into())
                .absolute()
                .inset_0()
                .occlude()
                .bg(Theme::surface_base())
                .flex()
                .items_center()
                .justify_center()
                .p(px(16.0))
                .child(
                    div()
                        .w(px(576.0))
                        .max_w_full()
                        .max_h_full()
                        .flex()
                        .flex_col()
                        .overflow_hidden()
                        .rounded(px(10.0))
                        .border_1()
                        .border_color(Theme::border_default())
                        .bg(alpha(Theme::surface_raised(), 0.95))
                        .child(
                            div()
                                .px(px(20.0))
                                .pt(px(20.0))
                                .pb(px(16.0))
                                .child(
                                    div()
                                        .text_size(px(18.0))
                                        .font(crate::theme::inter(FontWeight::SEMIBOLD))
                                        .text_color(Theme::text_primary())
                                        .child(SharedString::from(user_facing(kind, "title"))),
                                )
                                .child(
                                    div()
                                        .mt(px(4.0))
                                        .text_size(px(14.0))
                                        .text_color(Theme::text_secondary())
                                        .child(SharedString::from(user_facing(kind, "description"))),
                                ),
                        )
                        .child(
                            div()
                                .id("moderation-blocking-scroll")
                                .flex_1()
                                .min_h_0()
                                .overflow_y_scroll()
                                .px(px(20.0))
                                .pb(px(20.0))
                                .child(content),
                        )
                        .child(
                            div()
                                .px(px(20.0))
                                .py(px(16.0))
                                .border_t_1()
                                .border_color(Theme::border_subtle())
                                .bg(alpha(Theme::surface_base(), 0.5))
                                .flex()
                                .items_center()
                                .justify_between()
                                .gap(px(12.0))
                                .child(refresh)
                                .children(target.map(|id| {
                                    div().flex_1().min_w_0()
                                        .debug_selector(|| "moderation-appeal-slot".into())
                                        .child(self.moderation_appeal_button(id, cx).full_width())
                                }))
                                .child(actions),
                        ),
                );
            let mut layers = div().absolute().inset_0().child(gpui::deferred(page).with_priority(245));
            if self.settings.as_ref().is_some_and(|state| state.hidden && state.modal.is_some()) {
                layers = layers.child(self.settings_modal_element(cx));
            }
            layers = layers.children(self.moderation_cancel_dialog(cx));
            layers = layers.children(self.open_menu.as_ref()
                .filter(|open| matches!(open.owner, crate::menus::Owner::Restriction))
                .map(|open| open.menu.clone()));
            return Some(layers.into_any_element());
        }
        if !dialog {
            return None;
        }
        let rows: Vec<_> = self.active_sanctions_iter().cloned().collect();
        if rows.is_empty() {
            if let Some(state) = self.moderation.as_mut() {
                state.dialog_open = false;
            }
            return None;
        }
        // `canAppealDialog`: the first sanction without a pending appeal
        let target = rows.iter().find(|s| !self.moderation_pending(&s.id)).map(|s| s.id.clone());
        let first = rows[0].id.clone();
        let mut body = div().p(px(20.0)).flex().flex_col().gap(px(20.0));
        for sanction in &rows {
            body = body.child(self.moderation_card(sanction, cx));
        }
        body = body.child(self.moderation_appeal_section(target.as_deref().unwrap_or(&first), cx));
        let close = cx.entity();
        let footer = target.map(|id| {
            div()
                .px(px(20.0))
                .py(px(16.0))
                .border_t_1()
                .border_color(Theme::border_subtle())
                .bg(alpha(Theme::surface_base(), 0.5))
                .flex()
                .justify_end()
                .child(self.moderation_appeal_button(id, cx))
        });
        Some(
            Dialog::new("moderation-dialog")
                .priority(268)
                .max_width(512.0)
                .on_dismiss(move |_, cx| {
                    close.update(cx, |this, cx| {
                        this.close_moderation_dialog(cx);
                    })
                })
                .child(
                    div()
                        .px(px(20.0))
                        .py(px(16.0))
                        .border_b_1()
                        .border_color(Theme::border_subtle())
                        .text_size(px(18.0))
                        .font(crate::theme::inter(FontWeight::SEMIBOLD))
                        .text_color(Theme::text_primary())
                        .child(tr("moderation.title")),
                )
                .child(div().id("moderation-dialog-scroll").max_h(px(self.viewport_h * 0.5)).overflow_y_scroll().child(body))
                .children(footer)
                .into_any_element(),
        )
    }
}

#[cfg(test)]
mod event_tests {
    use super::*;

    #[test]
    fn moderation_policy_covers_each_supported_restriction() {
        use Action::*;
        let writes = [MessageSend, MessageReact, DmSend, FriendRequest, VoiceSpeak, VoiceCamera,
            VoiceStream, GuildCreate, GuildJoin, ProfileEdit, AppUse, AppManage, BotManage, PaymentPurchase];
        for action in writes {
            assert_eq!(deny_action([action.clone()].into_iter(), action.clone()), Some(action.clone()));
            assert_eq!(deny_action([AccountReadOnly].into_iter(), action.clone()), Some(AccountReadOnly));
            assert_eq!(deny_action([AccountWarning].into_iter(), action.clone()), None);
            assert_eq!(deny_action([AccountSuspend, AccountClose].into_iter(), action), Some(AccountClose));
        }
        assert_eq!(deny_action([AccountReadOnly].into_iter(), VoiceJoin), None);
        for action in [VoiceJoin, VoiceSpeak, VoiceCamera, VoiceStream] {
            assert_eq!(deny_action([VoiceJoin].into_iter(), action), Some(VoiceJoin));
        }
        assert_eq!(deny_action([VoiceJoin].into_iter(), DmSend), None);
    }

    #[gpui::test]
    fn moderation_gateway_updates_scope_and_title_bar_dialog(cx: &mut gpui::TestAppContext) {
        use gpui::{px, size, Modifiers};
        use serde_json::json;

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
        cx.simulate_resize(size(px(1280.0), px(800.0)));
        let status = |owner: &str, revision: &str, restrictions: &[&str], expires: Option<&str>| json!({
            "user_id": owner,
            "revision": revision,
            "server_now": "2026-12-01T04:00:00Z",
            "appeals": [],
            "sanctions": [{
                "id": "test",
                "guild_id": "qa-guild",
                "status": "active",
                "restrictions": restrictions,
                "expires_at": expires,
            }],
        });
        view.update(cx, |view, cx| {
            let owner = view.data().unwrap().me.id.to_string();
            view.moderation_ready(&status(&owner, "8", &["voice.join", "message.send"], None), cx);
            assert!(!view.voice_moderation_allowed("voice.speak", Some("qa-guild")));
            assert!(view.voice_moderation_allowed("voice.speak", Some("dm-call-42")));
            assert!(view.moderation_allows(Action::MessageSend, Some("other")));
            assert!(view.moderation_transport_allowed());
            assert_eq!(view.moderation_composer_restriction(Some("qa-guild"), false), Some("message.send"));

            let older = json!({"user_id": owner, "status": status(&owner, "7", &[], None)});
            assert!(view.moderation_event("moderation_updated", &older, cx));
            let other_user = json!({"user_id": "555555555", "status": status(&owner, "9", &[], None)});
            assert!(view.moderation_event("moderation_updated", &other_user, cx));
            assert!(!view.moderation_allows(Action::MessageSend, Some("qa-guild")));
        });
        cx.update(|window, cx| window.draw(cx).clear());
        let button = cx.debug_bounds("moderation-restrictions-button").unwrap();
        let inbox = cx.debug_bounds("inbox-button").unwrap();
        assert!(button.center().x < inbox.center().x);
        cx.simulate_click(button.center(), Modifiers::none());
        view.update(cx, |view, cx| {
            assert!(view.moderation.as_ref().unwrap().dialog_open);
            let owner = view.data().unwrap().me.id.to_string();
            let expired = status(&owner, "9", &["message.send"], Some("2026-12-01T03:59:00Z"));
            assert!(view.moderation_event("moderation_updated", &json!({"user_id": owner, "status": expired}), cx));
            assert!(view.moderation_allows(Action::MessageSend, Some("qa-guild")));
            assert!(view.moderation_header_button(cx).is_none());
            assert!(!view.account_moderation_event("user_moderation", &json!({"userId":"555555555","action":"ban"}), cx));
            assert!(view.account_moderation_event("user_moderation", &json!({"userId":owner,"action":"ban"}), cx));
            assert!(view.data().is_none());
            assert!(view.moderation.is_none());
        });
    }

    /// The `moderation_updated` payload of the gateway (`status` + `user_id`) reads as a status.
    #[test]
    fn moderation_updated_payload_reads_as_status() {
        let data = serde_json::json!({
            "event_id": "d1081770", "user_id": "145",
            "status": {
                "sanctions": [
                    {"expires_at": "2026-12-02T04:25:06.838Z", "guild_id": null, "id": "7a98", "reason": "test",
                     "remaining_seconds": 86400.0, "restrictions": ["account.warning"], "status": "active",
                     "created_at": "2026-12-01T04:25:06.972Z"},
                    {"guild_id": null, "id": "3e77", "reason": "llll", "remaining_seconds": 0.0,
                     "restrictions": ["account.close"], "status": "revoked",
                     "created_at": "2026-10-19T18:43:42.392Z", "expires_at": "2026-10-20T18:43:42.109Z"}
                ],
                "server_now": "2026-12-01T04:25:06.991Z", "user_id": "145", "appeals": [],
                "is_bot": false, "owned_bot_user_ids": [], "restricted": false, "revision": "3"
            }
        });
        let status: ModerationStatus = serde_json::from_value(data["status"].clone()).unwrap();
        assert_eq!(status.user_id, "145");
        assert_eq!(status.revision, "3");
        assert_eq!(status.sanctions.len(), 2);
        assert_eq!(kind_of(&status.sanctions[0].status), "active");
        assert_eq!(restrictions_of(&status.sanctions[0]), vec!["account.warning".to_owned()]);
        assert_eq!(restrictions_of(&status.sanctions[1]), vec!["account.close".to_owned()]);
    }
}
