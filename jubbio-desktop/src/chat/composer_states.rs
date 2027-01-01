use crate::{app_api::DMParticipant, home::{Fetch, HomeView}, i18n::{format, tr}, theme::{alpha, tw, Theme}, ui::{Button, ButtonSize, ButtonVariant}};
use gpui::{div, prelude::*, px, AnyElement, Context, FontWeight};
use std::time::{Duration, Instant};

enum Restriction<'a> {
    /// A sanction that stops sending (`RestrictedMessageNotice`).
    Moderation(&'static str),
    /// Own timeout in this server: ends at (unix seconds) and the reason.
    Timeout(String, u64),
    Channel(&'static str, &'static str),
    Blocked(&'a DMParticipant, bool),
}

fn dm_privacy(setting: Option<&str>, friend: bool) -> Option<bool> {
    match setting {
        Some("none") => Some(false),
        Some("friends") if !friend => Some(true),
        _ => None,
    }
}

impl HomeView {
    pub(crate) fn record_dm_send_denial(&mut self, channel: &str, code: &str, cx: &mut Context<Self>) {
        let friends_only = match code {
            "DM_FRIENDS_ONLY" => true,
            "DM_NOT_ALLOWED" => false,
            _ => return,
        };
        if self.open_scope().is_some_and(|(guild, open)| guild.is_none() && open == channel)
            && self.direct_participant().is_some()
        {
            self.message_ui.dm_send_denials.insert(channel.to_owned(), friends_only);
            cx.notify();
        }
    }

    pub(crate) fn reset_dm_send_denials(&mut self) {
        self.message_ui.dm_send_denials.clear();
    }

    pub(crate) fn composer_retry_remaining(&self) -> Option<Duration> {
        let (_, channel) = self.open_scope()?;
        self.message_ui.composer_retry.get(&channel)?.checked_duration_since(Instant::now())
    }

    pub(crate) fn start_composer_retry(&mut self, channel: String, delay: Duration, cx: &mut Context<Self>) {
        let deadline = Instant::now() + delay;
        if self.message_ui.composer_retry.get(&channel).is_some_and(|current| *current >= deadline) {
            return;
        }
        self.message_ui.composer_retry.insert(channel.clone(), deadline);
        let generation = self.realtime.generation;
        cx.spawn(async move |this, cx| {
            loop {
                let wait = deadline.saturating_duration_since(Instant::now()).min(Duration::from_secs(1));
                cx.background_executor().timer(wait).await;
                let keep_ticking = this.update(cx, |this, cx| {
                    if this.realtime.generation != generation
                        || this.message_ui.composer_retry.get(&channel) != Some(&deadline)
                    {
                        return false;
                    }
                    let running = Instant::now() < deadline;
                    if !running { this.message_ui.composer_retry.remove(&channel); }
                    if this.open_scope().is_some_and(|(_, open)| open == channel) { cx.notify(); }
                    running
                }).unwrap_or(false);
                if !keep_ticking { break; }
            }
        }).detach();
        cx.notify();
    }

    pub(crate) fn composer_slowmode(&self) -> Option<AnyElement> {
        if self.editing.is_some() || self.reply.is_some() {
            return None;
        }
        let row = div().flex().items_center().gap(px(8.0)).px(px(12.0)).pb(px(4.0)).text_size(px(12.0));
        if let Some(remaining) = self.composer_retry_remaining() {
            let time = duration_text(remaining.as_secs() + u64::from(remaining.subsec_nanos() > 0));
            return Some(row.text_color(Theme::status_warning())
                .child(crate::ui::icon("icons/solar-clock-circle-bold-duotone.svg", 18.0, Theme::status_warning()))
                .child(format("chat.retryAfterMessage", &[("time", &time)]))
                .into_any_element());
        }
        let (guild, channel) = self.open_scope()?;
        let guild = guild?;
        let Fetch::Ready(categories) = &self.server.as_ref()?.channels else { return None };
        let seconds = categories.iter().flat_map(|category| &category.channels)
            .find(|row| row.id == channel)?.slowmode_seconds?.try_into().ok().filter(|seconds: &u64| *seconds > 0)?;
        let exempt = self.guild_permission(&guild, super::message_policy::ADMINISTRATOR) || self.guild_slowmode_exempt(&guild);
        let ink = if exempt { Theme::text_tertiary() } else { Theme::text_secondary() };
        // React: the info icon opens a `HoverCard` (`w-72`, overlay surface) with the title in amber and the
        // sentence with its duration highlighted
        let time = duration_text(seconds);
        let sentence = format("chat.slowmodeDesc", &[("time", &time)]);
        let mut description = div().flex().flex_wrap().items_baseline().text_size(px(12.0)).line_height(px(16.0))
            .text_color(Theme::text_secondary());
        let mut parts = sentence.split(time.as_str()).peekable();
        while let Some(part) = parts.next() {
            description = description.child(part.to_owned());
            if parts.peek().is_some() {
                description = description.child(div().font(crate::theme::inter(FontWeight::MEDIUM)).text_color(tw::amber_400()).child(time.clone()));
            }
        }
        let card = div().flex().flex_col().gap(px(8.0))
            .child(div().flex().items_center().gap(px(8.0)).text_size(px(14.0)).font(crate::theme::inter(FontWeight::SEMIBOLD)).text_color(tw::amber_300())
                .child(crate::ui::icon("icons/solar-clock-circle-bold-duotone.svg", 24.0, tw::amber_300()))
                .child(tr("chat.slowmodeTitle")))
            .child(div().flex().flex_col().gap(px(4.0)).child(description)
                .when(exempt, |card| card.child(div().mt(px(6.0)).text_size(px(12.0)).line_height(px(16.0)).text_color(Theme::text_tertiary())
                    .child(tr("chat.slowmodeExemptDesc")))));
        Some(row.text_color(ink)
            .child(crate::ui::icon("icons/solar-clock-circle-bold-duotone.svg", 18.0, ink))
            .child(tr(if exempt { "chat.slowmodeExempt" } else { "chat.slowmodeActive" }))
            .child(crate::ui::HoverCard::new("slowmode-info", div().child(crate::ui::icon("icons/solar-info-circle-bold-duotone.svg", 16.0, ink)))
                .side(crate::ui::HoverSide::Top).align(crate::ui::HoverAlign::Center).side_offset(8.0)
                .tone(crate::ui::HoverTone::Overlay).width(288.0)
                .child(card))
            .into_any_element())
    }

    pub(crate) fn composer_message_limit(&self) -> usize {
        if self.has_nexus() { 4000 } else { 2000 }
    }

    fn direct_participant(&self) -> Option<&DMParticipant> {
        let channel = self.data()?.dms.get(self.dm.as_ref()?.index)?;
        (!channel.is_group).then_some(channel.participant.as_ref()).flatten()
    }

    fn direct_participant_is_friend(&self, user: i64) -> bool {
        self.data().is_some_and(|data| data.friends.iter().any(|friend| {
            friend.friend_id == user && !friend.is_blocked && !friend.is_blocked_by
        }))
    }

    fn composer_restriction(&self) -> Option<Restriction<'_>> {
        const NO_SEND: Restriction<'static> = Restriction::Channel("chat.noPermissionSend", "chat.noPermissionSendDesc");
        // Discovery has no member scope. Use the same denial for its composer and file drops.
        if self.has_discovery_guest() {
            return Some(Restriction::Channel("chat.noPermissionSend", "discoverGuest.description"));
        }
        if self.has_server_preview() {
            return Some(NO_SEND);
        }
        let (guild, channel) = self.open_scope()?;
        if let Some(kind) = self.moderation_composer_restriction(guild.as_deref(), guild.is_none()) {
            return Some(Restriction::Moderation(kind));
        }
        if let Some(guild) = guild.as_ref() {
            if let Some(timeout) = self.active_guild_timeout(guild) {
                return Some(Restriction::Timeout(guild.clone(), timeout.until));
            }
        }
        if guild.is_some() {
            let state = self.server.as_ref()?;
            if let Some(post) = state.forum.as_ref().and_then(|forum| forum.post.as_ref())
                .filter(|post| post.thread_channel_id == channel)
            {
                if !self.message_channel_permission(crate::permissions::MANAGE_THREADS) {
                    if post.is_locked {
                        return Some(Restriction::Channel("chat.threadLocked", "chat.threadLockedDesc"));
                    }
                    if post.status == crate::rest::types::forum::ItemPostStatus::Closed {
                        return Some(Restriction::Channel("chat.threadClosed", "chat.threadClosedDesc"));
                    }
                }
            }
            if self.message_thread_reply_denied(&channel)
                || (matches!(state.channels, Fetch::Ready(_))
                    && !self.message_channel_permission(super::message_policy::SEND_MESSAGES))
            {
                return Some(NO_SEND);
            }
            return None;
        }
        let participant = self.direct_participant()?;
        let blocked = participant.is_blocked == Some(true) || participant.is_blocked_by_me == Some(true)
            || self.profile_blocked(participant.user_id);
        if blocked || participant.is_blocked_by == Some(true) || participant.is_blocking_me == Some(true) {
            return Some(Restriction::Blocked(participant, blocked));
        }
        let friends_only = self.message_ui.dm_send_denials.get(&channel).copied().or_else(|| dm_privacy(
            participant.allow_direct_messages.as_deref(),
            self.direct_participant_is_friend(participant.user_id),
        ))?;
        Some(Restriction::Channel("chat.dmNotAccepted", if friends_only {
            "chat.dmFriendsOnly"
        } else {
            "chat.dmPrivacyDenied"
        }))
    }

    pub(super) fn own_dm_privacy_banner(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let participant = self.direct_participant()?;
        if matches!(self.composer_restriction(), Some(Restriction::Blocked(..))) { return None; }
        let friends_only = dm_privacy(
            self.data()?.me.allow_direct_messages.as_deref(),
            self.direct_participant_is_friend(participant.user_id),
        )?;
        let description = tr(if friends_only { "chat.dmTheyCannotReplyFriends" } else { "chat.dmTheyCannotReplyNone" });
        Some(restricted_banner_with_icon("icons/solar-info-circle-bold-duotone.svg", "chat.dmTheyCannotReplyTitle", description.to_owned())
            .mb(px(8.0))
            .child(div().flex_none().child(Button::new("composer-privacy", tr("chat.dmPrivacySettingsAction"))
                .variant(ButtonVariant::Destructive)
                .size(ButtonSize::Sm)
                .on_click(cx.listener(|this, _, _, cx| {
                    this.open_settings(cx);
                    this.settings_select_tab(crate::user_settings::Tab::Privacy, cx);
                }))))
            .into_any_element())
    }

    /// Why files cannot be dropped into the open chat, as (title, description); `None` when they can.
    pub(crate) fn file_drop_denial(&self) -> Option<(String, String)> {
        match self.composer_restriction() {
            Some(Restriction::Moderation(kind)) => {
                return Some((crate::i18n::lookup(&format!("moderation.userFacing.{}.title", kind.replace('.', "_"))).unwrap_or_default().to_owned(), tr("moderation.restrictedTitle").to_owned()));
            }
            Some(Restriction::Timeout(..)) => {
                return Some((tr("timeout.modalTitle").to_owned(), tr("timeout.restrictions").to_owned()));
            }
            Some(Restriction::Channel(title, description)) => {
                return Some((tr(title).to_owned(), tr(description).to_owned()));
            }
            Some(Restriction::Blocked(participant, own)) => {
                let display = if participant.display_name.is_empty() { &participant.username } else { &participant.display_name };
                let description = format(if own { "chat.youBlockedUser" } else { "chat.blockedByUser" }, &[("name", display)]);
                return Some((tr("chat.cannotMessageUser").to_owned(), description));
            }
            None => {}
        }
        if !self.message_channel_permission(32768) {
            return Some((
                tr("dragDrop.noAttachPermission").to_owned(),
                tr("dragDrop.noAttachPermissionDesc").to_owned(),
            ));
        }
        None
    }

    pub(crate) fn composer_is_restricted(&self) -> bool {
        self.composer_restriction().is_some()
    }

    pub(crate) fn composer_restricted_banner(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let restriction = self.composer_restriction()?;
        let banner = match restriction {
            Restriction::Moderation(kind) => return Some(self.moderation_notice(kind, cx)),
            Restriction::Timeout(guild, until) => {
                let remaining = until.saturating_sub(chrono::Utc::now().timestamp().max(0) as u64);
                let text = format!("{} · ", crate::i18n::tr("server.timedOut"));
                let time = format!("{} {}", crate::timeout_modal::compact_time(remaining), crate::i18n::tr("server.remaining"));
                return Some(
                    div()
                        .id("composer-timeout")
                        .w_full()
                        .h(px(48.0))
                        .flex()
                        .items_center()
                        .gap(px(12.0))
                        .px(px(8.0))
                        .rounded(px(6.0))
                        .bg(Theme::surface_overlay())
                        .border_1()
                        .border_color(alpha(Theme::border_strong(), 0.7))
                        .cursor_pointer()
                        .hover(|s| s.bg(alpha(Theme::surface_overlay(), 0.8)))
                        .child(
                            div()
                                .size(px(32.0))
                                .flex_none()
                                .flex()
                                .items_center()
                                .justify_center()
                                .rounded(px(10.0))
                                .bg(alpha(tw::red_500(), 0.2))
                                .child(crate::ui::icon("icons/lucide-clock-tooltip.svg", 16.0, tw::red_400())),
                        )
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .flex()
                                .text_size(px(14.0))
                                .text_color(Theme::text_secondary())
                                .child(text)
                                .child(div().text_color(Theme::text_muted()).child(time)),
                        )
                        .on_click(cx.listener(move |this, _, _, cx| this.open_timeout_modal(guild.clone(), cx)))
                        .into_any_element(),
                );
            }
            Restriction::Channel(title, description) => restricted_banner(title, tr(description).to_owned()),
            Restriction::Blocked(participant, own) => {
                let id = participant.user_id;
                let display = if participant.display_name.is_empty() { &participant.username } else { &participant.display_name };
                let description = format(if own { "chat.youBlockedUser" } else { "chat.blockedByUser" }, &[("name", display)]);
                let name = display.clone();
                restricted_banner("chat.cannotMessageUser", description).when(own, |banner| {
                    banner.child(div().flex_none().child(Button::new("composer-unblock", tr("chat.unblock"))
                        .variant(ButtonVariant::Destructive)
                        .size(ButtonSize::Sm)
                        .on_click(cx.listener(move |this, _, _, cx| this.confirm_unblock(id, name.clone(), cx)))))
                })
            }
        };
        Some(banner.into_any_element())
    }

    pub(crate) fn can_read_chat_history(&self) -> bool {
        !self.server.as_ref().is_some_and(|state| matches!(state.channels, Fetch::Ready(_)))
            || self.message_channel_permission(super::message_policy::READ_MESSAGE_HISTORY)
    }
}

fn duration_text(seconds: u64) -> String {
    let parts = [
        ("common.time.hours", seconds / 3600),
        ("common.time.minutes", seconds / 60 % 60),
        ("common.time.seconds", seconds % 60),
    ];
    parts.into_iter().filter(|(key, value)| *value > 0 || seconds == 0 && *key == "common.time.seconds")
        .map(|(key, value)| format(key, &[("count", &value.to_string())]))
        .collect::<Vec<_>>().join(" ")
}

pub(super) fn restricted_banner(title: &'static str, description: String) -> gpui::Div {
    restricted_banner_with_icon("icons/solar-lock-bold-duotone.svg", title, description)
}

pub(super) fn restricted_banner_with_icon(icon_path: &'static str, title: &'static str, description: String) -> gpui::Div {
    div().w_full().rounded(px(8.0)).border_1().border_color(Theme::border_default())
        .bg(alpha(Theme::surface_overlay(), 0.4)).p(px(12.0))
        .flex().flex_row().items_center().gap(px(12.0))
        .child(div().flex_none().child(crate::ui::icon(icon_path, 28.0, Theme::text_tertiary())))
        .child(div().flex_1().min_w_0().flex().flex_col().gap(px(2.0))
            .child(div().text_size(px(14.0)).line_height(px(20.0)).font(crate::theme::inter(FontWeight::MEDIUM))
                .text_color(Theme::text_secondary()).child(tr(title)))
            .child(div().text_size(px(12.0)).line_height(px(16.0)).text_color(Theme::text_tertiary()).child(description)))
}
