//! Live updates from the gateway (web `websocket.worker.ts`; Slint client `realtime/mod.rs`): new,
//! edited and deleted messages in the open channel or conversation, DM order, and presence.
//! The gateway runs on its own thread; this polls its event queue from the UI side.
use crate::app_api::{AppApi, Message, Presence};
use crate::gateway::{Gateway, GatewayEvent};
use crate::home::{Fetch, HomeView};
use gpui::{AppContext, Context};
use std::{collections::HashMap, time::{Duration, Instant}};

const TYPING_TIMEOUT: Duration = Duration::from_secs(10);

mod message_receipts;
use message_receipts::MessageReceipts;

/// Notification envelopes contain a partial message; never insert them into chat history.
fn notification_message(data: &serde_json::Value, mention: bool) -> Option<serde_json::Value> {
    let mut raw = data.get("message").filter(|message| message.is_object()).cloned()
        .unwrap_or_else(|| serde_json::json!({"content": data["message"].as_str().unwrap_or("")}));
    let channel = crate::wire::id(&data["channel_id"])?;
    let id = crate::wire::id(&data["message_id"])
        .or_else(|| crate::wire::id(&raw["id"]))?;
    raw["id"] = id.into();
    raw["channel_id"] = channel.into();
    for key in ["guild_id", "guild_name", "channel_name", "author", "created_at",
        "forum_channel_id", "thread_channel_id", "post_id", "post_title", "suppress_notification"] {
        if let Some(value) = data.get(key).filter(|value| !value.is_null()) {
            raw[key] = value.clone();
        }
    }
    raw["has_mention"] = (mention || data["has_mention"].as_bool().unwrap_or(false)).into();
    Some(raw)
}

fn visible_typing_order(users: &HashMap<String, Instant>, now: Instant) -> Vec<String> {
    let mut users: Vec<_> = users.iter()
        .filter(|(_, at)| now.duration_since(**at) < TYPING_TIMEOUT)
        .collect();
    users.sort_unstable_by(|(left_id, left_at), (right_id, right_at)| {
        left_at.cmp(right_at).then_with(|| left_id.cmp(right_id))
    });
    users.into_iter().map(|(id, _)| id.clone()).collect()
}

pub(crate) struct RealtimeState {
    pub generation: u64,
    pub history_epoch: u64,
    pub task: Option<gpui::Task<()>>,
    auth_task: Option<gpui::Task<()>>,
    typing_task: Option<gpui::Task<()>>,
    pub activation: Option<gpui::Subscription>,
    pub games: crate::activity::games::GameActivityState,
    pub app_notifications: crate::app_notifications::AppNotifications,
    message_receipts: MessageReceipts,
    pub status: crate::gateway::ConnectionStatus,
    pub snapshot_ready: bool,
    pub error: Option<String>,
    pending: Vec<GatewayEvent>,
    leases: std::collections::BTreeMap<&'static str, crate::gateway::SubscriptionLease>,
    refreshing: bool,
    guild: Option<String>,
    channel: Option<(String, String)>,
    thread: Option<(String, String)>,
    dm: Option<String>,
    marker_channel: Option<String>,
}
impl Default for RealtimeState {
    fn default() -> Self {
        Self {
            generation: 0,
            history_epoch: 0,
            task: None,
            auth_task: None,
            typing_task: None,
            activation: None,
            games: Default::default(),
            app_notifications: Default::default(),
            message_receipts: Default::default(),
            status: crate::gateway::ConnectionStatus::Disconnected,
            snapshot_ready: false,
            error: None,
            pending: Vec::new(),
            leases: Default::default(),
            refreshing: false,
            guild: None,
            channel: None,
            thread: None,
            dm: None,
            marker_channel: None,
        }
    }
}

impl HomeView {
    /// Connects the gateway for the signed-in session and starts applying its events.
    pub fn start_gateway(&mut self, cx: &mut Context<Self>) {
        if !self.moderation_can_connect() {
            return;
        }
        self.stop_gateway();
        let Some(session) = self.data().map(|data| data.session.clone()) else {
            return;
        };
        let generation = self.realtime.generation;
        let work = cx.background_spawn(async move { session.access() });
        cx.spawn(async move |this, cx| {
            let result = work.await;
            let _ = this.update(cx, |this, cx| {
                if this.realtime.generation != generation {
                    return;
                }
                match result {
                    Ok(access) => this.connect_gateway(access, cx),
                    Err(error) => {
                        if crate::session_refresh::rejected_refresh(&error) {
                            this.sign_out_expired(cx);
                        } else {
                            this.realtime.error = Some(error.message);
                            cx.notify();
                        }
                    }
                }
            });
        })
        .detach();
    }

    fn connect_gateway(&mut self, access: crate::session_refresh::Access, cx: &mut Context<Self>) {
        if !self.moderation_can_connect() {
            return;
        }
        let base = crate::platform::env_endpoint("JUBBIO_WEBSOCKET_URL", "wss://realtime.jubbio.com/");
        let Ok(url) = crate::gateway::gateway_url(&base, crate::gateway::GATEWAY_ENCODING) else {
            self.realtime.error = Some(crate::i18n::tr("auth.networkError").into());
            cx.notify();
            return;
        };
        let gateway = Gateway::connect_versioned(url, access.token, access.revision);
        let presence = match self.status {
            3 => "idle",
            2 => "dnd",
            4 => "invisible",
            _ => "online",
        };
        gateway.set_presence(presence, None);
        let events = gateway.events();
        let token_events = self.data().and_then(|data| data.session.watch_tokens());
        self.gateway = Some(gateway);
        self.start_token_maintenance(cx);
        self.start_game_activity(cx);
        self.realtime.status = crate::gateway::ConnectionStatus::Connecting;
        let generation = self.realtime.generation;
        self.sync_gateway_subscriptions();
        // the overlay chat widget's channel (when the overlay and the widget are on) is subscribed as soon as there is a gateway
        self.overlay_chat_sync();
        self.realtime.task = Some(cx.spawn(async move |this, cx| loop {
            cx.background_executor().timer(Duration::from_millis(50)).await;
            let tokens_changed = token_events
                .as_ref()
                .is_some_and(|events| events.try_iter().take(32).count() > 0);
            let mut batch = Vec::new();
            let mut ended = false;
            for _ in 0..128 {
                match events.try_recv() {
                    Ok(event) => batch.push(event),
                    Err(std::sync::mpsc::TryRecvError::Empty) => break,
                    Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                        ended = true;
                        break;
                    }
                }
            }
            if batch.is_empty() && !tokens_changed {
                if ended {
                    break;
                }
                continue;
            }
            if this
                .update(cx, |this, cx| {
                    if this.realtime.generation != generation {
                        return false;
                    }
                    if tokens_changed {
                        this.check_session_expiry(cx);
                    }
                    this.apply(batch, cx);
                    true
                })
                .ok()
                != Some(true)
            {
                break;
            }
            if ended {
                break;
            }
        }));
        cx.notify();
    }

    pub(crate) fn stop_gateway(&mut self) {
        self.drop_discovery_guest();
        self.guild_suggestions = Default::default();
        self.guild_admin_tools = Default::default();
        self.guild_shared = None;
        if let Some(settings) = self.settings.as_mut() {
            settings.developer_actions = None;
        }
        self.guild_community = Default::default();
        self.clear_stream_previews(None, None);
        self.guild_actions = Default::default();
        self.guild_access_sync = Default::default();
        self.message_ui.emoji_picker = None;
        self.message_ui.components.cancel_requests();
        self.message_ui.moderation = None;
        self.message_ui.selection.dragging = false;
        self.message_ui.bookmarks_pending.clear();
        self.message_ui.deletes_pending.clear();
        self.open_menu = None;
        self.stores.profiles.cancel_pending();
        self.stores.emoji_requests.clear();
        self.store_oauth = None;
        self.realtime.generation = self.realtime.generation.wrapping_add(1);
        self.clear_command_cache();
        self.rail_drag = Default::default();
        self.realtime.message_receipts.clear();
        self.realtime.task = None;
        self.realtime.games.stop();
        self.realtime.typing_task = None;
        self.typing.clear();
        self.realtime.auth_task = None;
        self.realtime.leases.clear();
        // the overlay chat widget's subscription belongs to the gateway that is going away: it is taken again on the next one
        self.overlay_chat_release();
        if let Some(gateway) = self.gateway.take() {
            gateway.shutdown();
        }
        self.realtime.refreshing = false;
        self.realtime.snapshot_ready = false;
        self.realtime.error = None;
        self.realtime.pending.clear();
        self.realtime.status = crate::gateway::ConnectionStatus::Disconnected;
        self.realtime.guild = None;
        self.realtime.channel = None;
        self.realtime.dm = None;
    }

    /// Scheduled, focus-triggered, HTTP and websocket refreshes share the session coordinator.
    fn start_token_maintenance(&mut self, cx: &mut Context<Self>) {
        let generation = self.realtime.generation;
        self.realtime.auth_task = Some(cx.spawn(async move |this, cx| loop {
            let Ok(Some(session)) = this.update(cx, |this, _| {
                if this.realtime.generation == generation {
                    this.data().map(|data| data.session.clone())
                } else {
                    None
                }
            }) else {
                break;
            };
            cx.background_executor().timer(session.next_refresh_in()).await;
            let work = cx.background_spawn(async move { session.renew_if_due().and_then(|_| session.access()) });
            let result = work.await;
            if this
                .update(cx, |this, cx| {
                    if this.realtime.generation != generation {
                        return false;
                    }
                    this.apply_auth_result(result, cx)
                })
                .ok()
                != Some(true)
            {
                break;
            }
        }));
    }
    pub(crate) fn check_session_expiry(&mut self, cx: &mut Context<Self>) {
        let Some(session) = self.data().map(|data| data.session.clone()) else {
            return;
        };
        let generation = self.realtime.generation;
        let work = cx.background_spawn(async move { session.renew_if_due().and_then(|_| session.access()) });
        cx.spawn(async move |this, cx| {
            let result = work.await;
            let _ = this.update(cx, |this, cx| {
                if this.realtime.generation == generation {
                    this.apply_auth_result(result, cx);
                }
            });
        })
        .detach();
    }
    fn apply_auth_result(
        &mut self,
        result: Result<crate::session_refresh::Access, crate::api::ApiError>,
        cx: &mut Context<Self>,
    ) -> bool {
        match result {
            Ok(access) => {
                if let Some(gateway) = &self.gateway {
                    gateway.update_token(access.token, access.revision);
                }
                true
            }
            Err(error) if crate::session_refresh::rejected_refresh(&error) => {
                self.sign_out_expired(cx);
                false
            }
            // Transport failures retain the account and credentials; the coordinator owns cooldown/retry.
            Err(_) => true,
        }
    }

    /// Navigation owns these intents; the protocol owns replay and acknowledgment.
    pub(crate) fn sync_gateway_subscriptions(&mut self) {
        let Some(gateway) = &self.gateway else {
            return;
        };
        let guild = self
            .server
            .as_ref()
            .and_then(|state| self.data()?.guilds.get(state.guild).map(|guild| guild.id.clone()));
        let channel = guild
            .clone()
            .zip(self.primary_channel());
        let thread = guild.clone().zip(self.thread_split().map(|(_, thread)| thread));
        let dm = if self.server.is_none() {
            self.dm
                .as_ref()
                .and_then(|state| self.data()?.dms.get(state.index).map(|dm| dm.channel_id.clone()))
        } else {
            None
        };
        if self.realtime.channel != channel {
            self.realtime.leases.remove("channel");
        }
        if self.realtime.dm != dm {
            self.realtime.leases.remove("dm");
        }
        if self.realtime.guild != guild {
            self.realtime.leases.remove("guild");
            if let Some(guild) = &guild {
                if let Ok(lease) = gateway.subscribe("GUILD_PRESENCE_SUBSCRIBE", serde_json::json!({"guild_id":guild}))
                {
                    self.realtime.leases.insert("guild", lease);
                }
            }
        }
        if self.realtime.channel != channel {
            if let Some((guild, channel)) = &channel {
                if let Ok(lease) = gateway.subscribe(
                    "CHANNEL_PRESENCE_SUBSCRIBE",
                    serde_json::json!({"guild_id":guild,"channel_id":channel}),
                ) {
                    self.realtime.leases.insert("channel", lease);
                }
            }
        }
        if self.realtime.thread != thread {
            self.realtime.leases.remove("thread");
            if let Some((guild, thread)) = &thread {
                if let Ok(lease) = gateway.subscribe(
                    "CHANNEL_PRESENCE_SUBSCRIBE",
                    serde_json::json!({"guild_id":guild,"channel_id":thread}),
                ) {
                    self.realtime.leases.insert("thread", lease);
                }
            }
        }
        if self.realtime.dm != dm {
            if let Some(dm) = &dm {
                if let Ok(lease) = gateway.subscribe("DM_CHANNEL_SUBSCRIBE", serde_json::json!({"channel_id":dm})) {
                    self.realtime.leases.insert("dm", lease);
                }
            }
        }
        // We only receive command invalidations for the subscribed guild.
        if self.realtime.guild != guild {
            self.clear_command_cache();
        }
        self.realtime.guild = guild;
        self.realtime.channel = channel;
        self.realtime.thread = thread;
        self.realtime.dm = dm;
    }

    /// The open channel's or conversation's messages, when it is `channel`.
    fn open_messages(&mut self, channel: &str) -> Option<&mut crate::chat::messages::ChatHistory> {
        let server_channel = self.server.as_ref().and_then(|state| state.channel.clone());
        if server_channel.as_deref() == Some(channel) {
            return match self.server.as_mut().map(|state| &mut state.messages) {
                Some(Fetch::Ready(rows)) => Some(rows),
                _ => None,
            };
        }
        if self.parked_channel() == Some(channel) {
            return self.parked_messages(channel);
        }
        let dm_channel = self.dm.as_ref().and_then(|state| {
            self.data()
                .and_then(|data| data.dms.get(state.index))
                .map(|dm| dm.channel_id.clone())
        });
        if dm_channel.as_deref() == Some(channel) {
            return match self.dm.as_mut().map(|state| &mut state.messages) {
                Some(Fetch::Ready(rows)) => Some(rows),
                _ => None,
            };
        }
        None
    }

    /// Whether `channel` is the open server channel or conversation.
    fn is_open(&self, channel: &str) -> bool {
        if self.server.as_ref().and_then(|state| state.channel.as_deref()) == Some(channel) {
            return true;
        }
        self.dm
            .as_ref()
            .and_then(|state| self.data().and_then(|data| data.dms.get(state.index)))
            .is_some_and(|dm| dm.channel_id == channel)
    }

    /// A selected voice/app channel does not imply its floating chat is visible.
    pub(crate) fn viewing_message_channel(&self, channel: &str) -> bool {
        self.active_message_channel(channel)
            && self.dm.as_ref().is_none_or(|s| s.messages_list.is_at_bottom(gpui::px(4.0)))
    }

    fn active_message_channel(&self, channel: &str) -> bool {
        if !self.auth.window_active || !self.is_open(channel) {
            return false;
        }
        if self.server.as_ref().is_some_and(|s| s.pagination.around_history || !s.messages_list.is_at_bottom(gpui::px(4.0)))
            || self.dm.as_ref().is_some_and(|s| s.pagination.around_history) {
            return false;
        }
        if self.open_voice_scope().is_some() {
            return self.voice.panel.chat_open;
        }
        if self.app_uses_floating_chat() {
            return self.app_channel.as_ref().is_some_and(|app| app.chat_open);
        }
        true
    }

    fn receive_message_notice(&mut self, message: &Message, raw: &serde_json::Value,
        notification_event: bool, replaying_history: bool, cx: &mut Context<Self>) {
        let Some(me) = self.data().map(|data| data.me.id) else {
            eprintln!("notification: message={} channel={} skipped=no_account", message.id, message.channel_id);
            return;
        };
        if message.author.as_ref().is_some_and(|author| author.id == me)
            || crate::wire::id(&raw["user_id"]).as_deref() == Some(me.to_string().as_str())
            || message.author_id == me.to_string() {
            eprintln!("notification: message={} channel={} skipped=own_message account={me}", message.id, message.channel_id);
            return;
        }
        let channel = &message.channel_id;
        let guild = crate::wire::id(&raw["guild_id"]).filter(|guild| !guild.is_empty() && guild != "0");
        if crate::wire::id(&raw["post_id"]).is_some() {
            if let Some((thread, topic)) = crate::forum_unread::topic_of_event(raw)
                .filter(|(thread, _)| thread == channel)
            {
                self.forum_unread.register(&thread, topic);
            }
        }
        let direct = guild.is_none() && crate::dm_cards::direct_mention(raw, me, notification_event);
        let mention = direct || crate::unread::mentions_me(raw, me);
        let viewing = self.viewing_message_channel(channel);
        let guild_settings = guild.as_deref().and_then(|guild| self.stores.guild_notifications.get(guild));
        let channel_settings = self.stores.channel_notifications.get(channel);
        let default_level = guild.as_ref()
            .and_then(|guild| self.data().and_then(|data| data.guilds.iter().find(|item| &item.id == guild)))
            .and_then(|guild| guild.default_notification_level).unwrap_or(2);
        // A notification envelope has already passed the server's delivery policy.
        // Still honor explicit local overrides, mute and Do Not Disturb.
        let override_level = channel_settings.and_then(|row| row["notification_level"].as_i64())
            .filter(|level| *level >= 0)
            .or_else(|| guild_settings.and_then(|row| row["notification_level"].as_i64()).filter(|level| *level >= 0));
        let level = override_level.unwrap_or(default_level);
        let allowed = self.status != 2
            && !crate::server::mute_state(guild_settings).0
            && !crate::server::mute_state(channel_settings).0
            && if guild.is_none() {
                raw["suppress_notification"] != true
                    && self.dm_notification_settings(channel).allows_message(direct, chrono::Utc::now().timestamp())
            } else {
                (notification_event && override_level.is_none()) || level == 0 || (level == 1 && mention)
            };

        let (add_unread, add_mention, notify) = self.realtime.message_receipts.observe(
            channel, &message.id, mention, viewing, !replaying_history && allowed,
        );
        let decision = if notify { "show" }
            else if viewing { "viewing_channel" }
            else if self.status == 2 { "do_not_disturb" }
            else if crate::server::mute_state(guild_settings).0 || crate::server::mute_state(channel_settings).0 { "muted" }
            else if !allowed { "notification_level" }
            else if replaying_history { "history_replay" }
            else { "already_read_or_notified" };
        eprintln!("notification: message={} channel={channel} decision={decision} account={me} focused={} current={:?} source={} unread={add_unread} mention_upgrade={add_mention}",
            message.id, self.auth.window_active, self.open_scope(), if notification_event { "notification" } else { "message_created" });
        if add_unread {
            self.unread.message(channel, guild.as_deref(), mention);
            if self.inbox.open {
                self.inbox_receive_message(raw.clone(), mention);
            } else {
                let read = self.unread.channel(channel);
                if read.unread == 1 || mention && read.mentions > 1 {
                    if let Some(count) = &mut self.inbox.count { *count += 1; }
                }
                self.inbox_invalidate(cx);
            }
        } else if add_mention {
            self.unread.add_message_mention(channel);
            self.inbox_invalidate(cx);
            // Upgrade the inbox entry without incrementing its unread count again.
            if let Some(row) = self.inbox.rows.iter_mut().find(|row| row.message.as_deref() == Some(message.id.as_str())) {
                row.kind = "mention";
            }
        }
        if mention && (add_unread || add_mention) {
            if let Some(guild) = guild.as_deref() {
                self.resolve_forum_mention_topic(guild, channel, cx);
            }
        }
        if notify {
            if guild.is_none() && self.overlay_direct_notice(message, raw, direct, notification_event, replaying_history, cx) {
                return;
            }
            let author = message.author.as_ref();
            let username = author.map(|author| author.username.clone()).unwrap_or_default();
            let display = author.and_then(|author| author.display_name.clone())
                .unwrap_or_else(|| if username.is_empty() { "Jubbio".into() } else { username.clone() });
            let avatar = author.and_then(|author| author.avatar_url.clone());
            let server = guild.as_ref()
                .and_then(|guild| self.data().and_then(|data| data.guilds.iter().find(|item| &item.id == guild)))
                .map(|guild| guild.name.clone())
                .or_else(|| raw["guild_name"].as_str().map(str::to_owned));
            self.message_banner(message, display, username, server, avatar, (guild, channel.clone()), cx);
        }
    }

    fn typing_change_targets(&self, channel: &str) -> (bool, bool) {
        let server_sidebar = self.server.as_ref().is_some_and(|server| {
            matches!(&server.channels, Fetch::Ready(categories)
                if categories.iter().flat_map(|category| &category.channels).any(|row| row.id == channel))
        });
        let dm_sidebar = self.data().is_some_and(|data| data.dms.iter().any(|dm| dm.channel_id == channel));
        (self.is_open(channel) || server_sidebar, dm_sidebar)
    }

    /// Reads the open channel up to `message`: locally, and on the server so other devices follow.
    pub fn acknowledge(&mut self, guild: Option<String>, channel: String, message: String, cx: &mut Context<Self>) {
        if self.unread.clear(&channel) { self.inbox_invalidate(cx); }
        self.inbox_clear_channel(&channel);
        self.realtime.message_receipts.mark_read(&channel);
        // The unread divider of the next visit starts here; the gateway's echo of our own ACK may be late or missing.
        self.stores.set_read(&channel, &serde_json::json!({
            "guild_id": guild, "last_read_message_id": message, "unread_count": 0, "mention_count": 0,
        }));
        let Some(session) = self.data().map(|data| data.session.clone()) else {
            return;
        };
        let executor = cx.background_executor().clone();
        let work = cx.background_spawn(async move {
            let api = AppApi::for_session(session, 0)?;
            match &guild {
                Some(guild) => {
                    crate::rest::unread::acknowledge_message(&api, guild, &channel, &message, Some(false)).map(|_| ())
                }
                None => {
                    // Retry the exact row already seen, never a newer message.
                    let mut delays = [400, 1200, 3000].into_iter();
                    loop {
                        match crate::rest::unread::acknowledge_dm_message(&api, &channel, Some(&message)) {
                            Ok(_) => break Ok(()),
                            Err(error) => {
                                let Some(delay) = delays.next() else { break Err(error) };
                                if error.status.is_some_and(|s| s < 500 && s != 429) { break Err(error); }
                                executor.timer(error.retry_after.unwrap_or(std::time::Duration::from_millis(delay))).await;
                            }
                        }
                    }
                }
            }
        });
        cx.spawn(async move |_, _| {
            let _ = work.await;
        })
        .detach();
    }

    /// React `useAcknowledgeChannel` runs again when the window becomes visible: what arrived while it was away is
    /// read once the reader is back and the newest message is on screen.
    pub(crate) fn acknowledge_open_channel(&mut self, cx: &mut Context<Self>) {
        let Some((guild, channel)) = self.open_scope() else { return };
        if !self.active_message_channel(&channel) {
            return;
        }
        let (rows, list, around_history) = match (&self.server, &self.dm) {
            (Some(state), _) => (&state.messages, &state.messages_list, state.pagination.around_history),
            (None, Some(state)) => (&state.messages, &state.messages_list, state.pagination.around_history),
            (None, None) => return,
        };
        let Fetch::Ready(rows) = rows else { return };
        if around_history {
            return;
        }
        if guild.is_none() {
            let Some(last) = list.item_count().checked_sub(1).and_then(|ix| list.bounds_for_item(ix)) else { return };
            let viewport = list.viewport_bounds();
            if last.top() >= viewport.bottom() || last.bottom() <= viewport.top() || last.size.height <= gpui::px(0.0) { return; }
        } else if !list.is_at_bottom(gpui::px(4.0)) {
            return;
        }
        let Some(latest) = rows.iter()
            .filter(|row| !row.ephemeral && !row.deferred && row.flags & 64 == 0)
            .filter_map(|row| row.id.parse::<u64>().ok())
            .max()
        else { return };
        let read = self.stores.reads.get(&channel).and_then(|read| read.last_read.as_deref())
            .and_then(|id| id.parse::<u64>().ok());
        if self.unread.channel(&channel).unread > 0 || read.is_none_or(|read| read < latest) {
            self.acknowledge(guild, channel, latest.to_string(), cx);
        }
    }

    /// React `useAppEvents`: leaving a channel forgets its unread divider.
    pub(crate) fn drop_left_message_marker(&mut self) {
        let open = self.open_scope().map(|(_, channel)| channel);
        if self.realtime.marker_channel != open {
            if let Some(left) = std::mem::replace(&mut self.realtime.marker_channel, open) {
                self.stores.clear_new_message_marker(&left);
            }
        }
    }

    fn scroll_down(&self) {
        if let Some(state) = &self.server {
            state.scroll.scroll_to_bottom();
        }
        if let Some(state) = &self.dm {
            state.scroll.scroll_to_bottom();
        }
    }

    pub(crate) fn apply(&mut self, batch: Vec<GatewayEvent>, cx: &mut Context<Self>) {
        self.apply_events(batch, false, cx);
    }

    fn bot_application_deleted(&mut self, data: &serde_json::Value) {
        let Some(app) = data["application_id"].as_str().filter(|id| id.parse::<i64>().is_ok_and(|v| v > 0)) else { return };
        let Some(user) = crate::wire::id(&data["user_id"]).and_then(|id| id.parse::<i64>().ok()).filter(|id| *id > 0) else { return };
        self.bot_commands_deleted(app);
        self.stores.profiles.bot_deleted(user);
        // The targeted DM notification has no guild. Leave conversations intact.
        let Some(guild) = crate::wire::id(&data["guild_id"]) else { return };
        self.stores.profiles.invalidate_member(user, &guild);
        let open = self.server.as_ref().and_then(|s| self.data()?.guilds.get(s.guild))
            .is_some_and(|g| g.id == guild);
        if let Some(state) = self.server.as_mut().filter(|_| open) {
            if let crate::home::Fetch::Ready(rows) = &mut state.members {
                state.member_pages.remove(rows, user);
                crate::members_sidebar::sync_list(&state.members_list, &mut state.members_keys, rows);
            }
        }
        if let Some(settings) = self.server_settings.as_mut().filter(|s| s.guild_id == guild) {
            if let Some(form) = settings.roles.as_mut().and_then(|roles| roles.form.as_mut()) {
                if let Some(rows) = form.members.as_mut() {
                    rows.retain(|m| m.user_id != user);
                }
                if form.remove_member.as_ref().is_some_and(|m| m.user_id == user) {
                    form.remove_member = None;
                }
            }
            if let Some(tab) = settings.members.as_mut() {
                tab.selected.remove(&user);
                tab.initial_members.retain(|m| m.user_id != user);
                if tab.assigner_open == Some(user) { tab.assigner_open = None; }
                if tab.more_roles.as_ref().is_some_and(|m| m.0 == user) { tab.more_roles = None; }
                if tab.remove_role.as_ref().is_some_and(|m| m.0 == user) { tab.remove_role = None; }
                if let Some(targets) = &mut tab.kick {
                    targets.retain(|m| m.user_id != user);
                    if targets.is_empty() { tab.kick = None; }
                }
                if let Some(rows) = tab.members.as_mut() {
                    let before = rows.len();
                    rows.retain(|m| m.user_id != user);
                    tab.total = (tab.total - (before - rows.len()) as i64).max(0);
                }
            }
        }
    }

    fn apply_events(&mut self, batch: Vec<GatewayEvent>, replaying_history: bool, cx: &mut Context<Self>) {
        self.message_ui.permission_cache = None;
        let mut changed = false;
        let mut dm_sidebar_changed = false;
        let voice_revision = self.stores.voice_revision;
        for event in batch {
            // A thread and its channel are both on screen. Each gets its messages as the open chat.
            if let Some(parked) = history_event_channel(&event).filter(|channel| self.parked_channel() == Some(*channel)) {
                let parked = parked.to_owned();
                self.in_pane(Some(&parked), |this| this.apply_events(vec![event], replaying_history, cx));
                changed = true;
                continue;
            }
            if let GatewayEvent::Dispatch { event_type, data } = &event {
                let kind = event_type.to_ascii_lowercase();
                if kind == "bot_application_deleted" || (kind == "member_left" && data["left_by"] == "application_deleted") {
                    self.bot_application_deleted(data);
                    changed = true;
                    if kind == "bot_application_deleted" { continue; }
                }
                if kind == "guild_commands_changed" {
                    if let Some(guild) = crate::wire::id(&data["guild_id"]) {
                        if let Some(app) = data["removed_application_id"].as_str().filter(|id| id.parse::<i64>().is_ok_and(|n| n > 0)) {
                            self.bot_left_command_guild(&guild, app, cx);
                        } else {
                            self.guild_commands_changed(Some(&guild), cx);
                        }
                    }
                    continue;
                }
                if matches!(kind.as_str(), "notification:message" | "notification:mention") {
                    if let Some(raw) = notification_message(data, kind == "notification:mention") {
                        if let Some(message) = parse_realtime_message(&raw) {
                            self.receive_message_notice(&message, &raw, true, replaying_history, cx);
                            dm_sidebar_changed |= message.guild_id.is_empty() || message.guild_id == "0";
                            changed = true;
                        }
                    }
                    continue;
                }
                if self.ss_role_event(&kind, data, cx) { changed = true; }
                if self.ss_emoji_event(&kind, data, cx) { changed = true; }
                if self.ss_invite_event(&kind, data, cx) { changed = true; }
                if self.moderation_member_event(&kind, data, cx) { changed = true; }
                // `user_moderation` banned / sessions_ended of my own account: the session is gone, leave at once
                if self.account_moderation_event(&kind, data, cx) { return; }
                if self.moderation_event(&kind, data, cx) {
                    if !self.moderation_transport_allowed() { return; }
                    continue;
                }
                if kind == "app_resumed" {
                    self.moderation_refresh(cx);
                    if let Some(guild) = self.channel_sidebar_guild() {
                        self.refresh_joined_threads(&guild, cx);
                    }
                }
                if self.changelog_event(&kind, data, cx) { changed = true; }
                if self.nexus_subscription_event(&kind, cx) { changed = true; }
                if self.fuel_inventory_event(&kind, data, cx) { changed = true; }
                if self.message_thread_event(&kind, data, cx) { changed = true; continue; }
            if self.forum_unread_event(&kind, data) { changed = true; }
                if self.forum_live_event(&kind, data, cx) { changed = true; }
                if self.server_tag_event(&kind, data, cx) { changed = true; }
                if self.guild_fuel_event(&kind, data, cx) { changed = true; }
                if self.updater_client_version_event(&kind, cx) { changed = true; }
                if kind == "friend_request_sent" && self.status != 2 {
                    if let Some(account) = self.data().filter(|account| {
                        crate::wire::id(&data["to_user_id"]).as_deref() == Some(account.me.id.to_string().as_str())
                    }) {
                        let name = data["peer"]["display_name"]
                            .as_str()
                            .or_else(|| data["peer"]["username"].as_str())
                            .unwrap_or("Jubbio");
                        let description = crate::i18n::format("tray.friendRequestBody", &[("name", name)]);
                        let title = crate::i18n::tr("tray.friendRequest");
                        if let Some(id) = crate::wire::id(&data["request_id"]) {
                            crate::os::notifications::friend_history(account.me.id, &id, title, &description);
                        }
                        if crate::os::notifications::sound_enabled(&account.me.settings, self.status) {
                            crate::voice::sfx::notification(70.0);
                        }
                        self.desktop_notification(
                            jubbio_ui::DesktopNotification::new(name.to_owned(), description, title),
                            None,
                            cx,
                        );
                    }
                }
                if self.guild_permission_event(&kind, data, cx) { changed = true; }
                self.guild_suggestion_change(&kind, data, cx);
                self.guild_admin_changed(&kind, data, cx);
                self.guild_shared_event(&kind, data, cx);
                if matches!(kind.as_str(), "channel_delete" | "channel_deleted") || data["has_access"] == false {
                    if let Some(channel) = crate::wire::id(&data["channel_id"]).or_else(|| crate::wire::id(&data["id"])) {
                        self.inbox_remove_scope(None, Some(&channel));
                        if let Some(server) = &mut self.server {
                            if server.url_channel.as_ref().is_some_and(|p| p.channel == channel) {
                                server.url_channel = None;
                            }
                        }
                        changed = true;
                    }
                }
            }
            if !replaying_history {
                // The sidebar can update even while the open channel buffers history events.
                if let GatewayEvent::MessageCreated(created) = &event {
                    let channel = &created.channel_id;
                    if let Some(nonce) = &created.nonce {
                        let own = self.data().is_some_and(|data| {
                            created.author_id.as_deref() == Some(data.me.id.to_string().as_str())
                        });
                        if own {
                            self.acknowledge_failed_send(channel, nonce);
                        }
                    }
                    let mut typing_stopped = false;
                    if let Some(author) = &created.author_id {
                        if let Some(users) = self.typing.get_mut(channel) {
                            typing_stopped = users.remove(author).is_some();
                            if users.is_empty() { self.typing.remove(channel); }
                        }
                    }
                    if typing_stopped {
                        let (chat, sidebar) = self.typing_change_targets(channel);
                        changed |= chat;
                        dm_sidebar_changed |= sidebar;
                    }
                    if created.guild_id.as_deref().is_none_or(|id| id.is_empty() || id == "0") {
                        if self.apply_dm_message(&created.raw, channel) {
                            self.bump_dm(channel);
                            dm_sidebar_changed = true;
                        }
                    }
                } else if let GatewayEvent::MessageDeleted(deleted) = &event {
                    dm_sidebar_changed |= self.revert_dm_last_message(&deleted.channel_id, &deleted.message_id, cx);
                }
            }
            let channel = history_event_channel(&event);
            if channel.is_some_and(|channel| self.is_open(channel) && self.open_messages_loading()) {
                // History buffering must only delay the chat row, not live notifications.
                if !replaying_history {
                    if let GatewayEvent::MessageCreated(created) = &event {
                        if let Some(message) = parse_realtime_message(&created.raw) {
                            self.receive_message_notice(&message, &created.raw, false, false, cx);
                            changed = true;
                        }
                    }
                }
                if self.realtime.pending.len() >= 1024 {
                    self.realtime.pending.clear();
                    // Recover a bounded history buffer through the normal channel load after a fresh snapshot.
                    if let Some(gateway) = &self.gateway {
                        gateway.fresh_snapshot();
                    }
                }
                self.realtime.pending.push(event);
                continue;
            }
            match event {
                GatewayEvent::TokenRequired(revision) => {
                    if self.realtime.refreshing {
                        continue;
                    }
                    let Some(session) = self.data().map(|data| data.session.clone()) else {
                        continue;
                    };
                    let work = cx.background_spawn(async move { session.refresh(revision) });
                    self.realtime.refreshing = true;
                    let generation = self.realtime.generation;
                    cx.spawn(async move |this, cx| {
                        let result = work.await;
                        let _ = this.update(cx, |this, cx| {
                            if this.realtime.generation != generation {
                                return;
                            }
                            this.realtime.refreshing = false;
                            if let Some(gateway) = &this.gateway {
                                match result {
                                    Ok(access) => gateway.update_token(access.token, access.revision),
                                    Err(error) => {
                                        let permanent = crate::session_refresh::rejected_refresh(&error);
                                        gateway.token_refresh_failed(revision, permanent);
                                        if permanent {
                                            this.sign_out_expired(cx);
                                        }
                                    }
                                }
                            }
                        });
                    })
                    .detach();
                }
                GatewayEvent::MessageCreated(created) => {
                    // nothing else redraws the overlay window for a message of a channel the main window does not show
                    if created.guild_id.as_deref().is_some_and(|guild| !guild.is_empty() && guild != "0"
                        && self.overlay.prefs.chat.guild_id.as_deref() == Some(guild))
                        && self.overlay_chat_message(&created.raw) {
                        changed = true;
                    }
                    let Some(mut message) = parse_realtime_message(&created.raw) else {
                        continue;
                    };
                    let channel = created.channel_id.clone();
                    if let Some(interaction) = message.interaction_id.as_deref() {
                        self.resolve_deferred_interaction(&channel, interaction);
                    }
                    let me = self.data().map(|data| data.me.id);
                    let own = me.is_some_and(|me| created.author_id.as_deref() == Some(me.to_string().as_str())
                        || message.author.as_ref().is_some_and(|author| author.id == me));
                    if own {
                        self.message_thread_replied(&channel, cx);
                        if let Some(nonce) = &created.nonce {
                            self.remove_pending_message(&channel, nonce);
                        }
                    }
                    // A DM receipt is issued from the laid-out list after insertion.
                    if self.dm.is_none() && self.viewing_message_channel(&channel) {
                        self.acknowledge(
                            created.guild_id.clone().filter(|guild| !guild.is_empty() && guild != "0"),
                            channel.clone(), created.message_id.clone(), cx,
                        );
                    }
                    self.receive_message_notice(&message, &created.raw, false, replaying_history, cx);
                    if self.is_open(&channel) {
                        let pagination = self.server.as_mut().map(|s| &mut s.pagination)
                            .or_else(|| self.dm.as_mut().map(|s| &mut s.pagination));
                        if let Some(page) = pagination {
                            // A pending jump can replace these rows with an older snapshot.
                            if page.jump.is_some() || page.around_history {
                                page.newer_arrived = true;
                            }
                            if page.around_history {
                                changed = true;
                                continue;
                            }
                        }
                    }
                    let mut appended = false;
                    if let Some(rows) = self.open_messages(&channel) {
                        // The reload after a send may already have brought it in.
                        if !rows.iter().any(|row| row.id == message.id) {
                            fill_reply_from_rows(&mut message, rows);
                            let rows = rows.edit();
                            use crate::chat::message_policy::message_order_key;
                            let order = message_order_key(&message);
                            if rows.last().is_none_or(|last| message_order_key(last) <= order) {
                                rows.push(message);
                            } else {
                                let index = rows.partition_point(|row| message_order_key(row) <= order);
                                rows.insert(index, message);
                            }
                            appended = true;
                        }
                    }
                    if appended {
                        self.scroll_down();
                    }
                    changed = true;
                }
                GatewayEvent::MessageUpdated(updated) => {
                    self.chat_reference_changed(&updated.channel_id, &updated.message_id, cx);
                    let last = self.data_mut()
                        .and_then(|data| data.dms.iter_mut().find(|dm| dm.channel_id == updated.channel_id))
                        .and_then(|dm| dm.last_message.as_mut())
                        .filter(|message| message.id == updated.message_id);
                    if let Some(last) = last {
                        if patch_dm_message_preview(last, &updated.raw) {
                            dm_sidebar_changed = true;
                        }
                    }
                    if let Some(rows) = self.open_messages(&updated.channel_id) {
                        if let Some(index) = rows.iter().position(|row| row.id == updated.message_id) {
                            patch_realtime_message(&mut rows.edit()[index], &updated.raw);
                            changed = true;
                        }
                    }
                }
                GatewayEvent::MessageDeleted(deleted) => {
                    self.chat_reference_changed(&deleted.channel_id, &deleted.message_id, cx);
                    changed |= self.message_thread_source_deleted(&deleted.channel_id, &deleted.message_id, cx);
                    changed |= self.overlay.direct.remove(&deleted.channel_id, &deleted.message_id);
                    changed |= self.record_selected_delete(&deleted.channel_id, &deleted.message_id);
                    if self.inbox_delete_message(&deleted.message_id) || self.unread.channel(&deleted.channel_id).unread > 0 {
                        changed = true;
                        self.inbox_invalidate(cx);
                    }
                    if let Some(rows) = self.open_messages(&deleted.channel_id) {
                        if rows.iter().any(|row| row.id == deleted.message_id) {
                            rows.edit().retain(|row| row.id != deleted.message_id);
                            changed = true;
                        }
                        // replies to the deleted message keep their quote, marked as deleted (web useChatMessages)
                        if rows.iter().any(|row| crate::chat::messages::quotes_message(row, &deleted.message_id)) {
                            changed |= crate::chat::messages::mark_quotes_deleted(rows.edit(), &deleted.message_id);
                        }
                    }
                }
                GatewayEvent::PresenceUpdate(update) => {
                    if !self.stores.set_presence(&update.user_id, &update.raw) {
                        continue;
                    }
                    self.check_stale_activity(&update.user_id, &update.raw, cx);
                    if self.data().is_some_and(|d| d.me.id.to_string() == update.user_id) {
                        self.record_profile_activity(cx);
                    }
                    changed |= self.set_presence(&update.user_id, &update.state);
                    self.rebuild_group_members(cx);
                    // the member list of the open server follows the event as it is (the web ignores one without this server's id)
                    let open_guild = self
                        .server
                        .as_ref()
                        .and_then(|state| self.data().and_then(|d| d.guilds.get(state.guild)).map(|guild| (state.guild, guild.id.clone())));
                    if let Some((index, open)) = open_guild {
                        if update.guild_id.as_deref() == Some(open.as_str()) && self.apply_presence_to_members(&update.raw, index, cx) {
                            changed = true;
                        }
                    }
                }
                GatewayEvent::TypingStart(typing) => {
                    let now = Instant::now();
                    let me = self.me_id();
                    let channel = &typing.channel_id;
                    let (chat, sidebar) = self.typing_change_targets(channel);
                    let active = self.is_open(channel);
                    let users = self.typing.entry(channel.clone()).or_default();
                    let before = active.then(|| visible_typing_order(users, now));
                    let mut new_typist = false;
                    for uid in typing.user_ids.into_iter().filter(|uid| Some(uid.as_str()) != me.as_deref()) {
                        new_typist |= users.insert(uid, now).is_none_or(|at| now.duration_since(at) >= TYPING_TIMEOUT);
                    }
                    changed |= (chat && new_typist)
                        || before.is_some_and(|before| before != visible_typing_order(users, now));
                    dm_sidebar_changed |= sidebar && new_typist;
                    if users.is_empty() {
                        self.typing.remove(channel);
                    }
                    if !self.typing.is_empty() && self.realtime.typing_task.is_none() {
                        let generation = self.realtime.generation;
                        self.realtime.typing_task = Some(cx.spawn(async move |this, cx| loop {
                            cx.background_executor().timer(Duration::from_secs(1)).await;
                            let keep = this.update(cx, |this, cx| {
                                if this.realtime.generation != generation { return false; }
                                let now = Instant::now();
                                let mut expired = Vec::new();
                                this.typing.retain(|channel, users| {
                                    let before = users.len();
                                    users.retain(|_, at| now.duration_since(*at) < TYPING_TIMEOUT);
                                    if before != users.len() {
                                        expired.push(channel.clone());
                                    }
                                    !users.is_empty()
                                });
                                let (chat, sidebar) = expired.iter().fold((false, false), |targets, channel| {
                                    let (chat, sidebar) = this.typing_change_targets(channel);
                                    (targets.0 || chat, targets.1 || sidebar)
                                });
                                if sidebar {
                                    this.invalidate_dm_sidebar(cx);
                                }
                                if chat {
                                    cx.notify();
                                }
                                if this.typing.is_empty() { this.realtime.typing_task = None; return false; }
                                true
                            }).unwrap_or(false);
                            if !keep { break; }
                        }));
                    }
                }
                GatewayEvent::Session { data, .. } => {
                    // a restricted account's READY carries only its `moderation` state (realtime-service
                    // `prepareModerationReady`): the restriction page is built from it
                    if data["moderation"].is_object() {
                        self.moderation_ready(&data["moderation"], cx);
                        if !self.moderation_transport_allowed() { return; }
                    }
                    if data["ready_supplemental_version"] != 2
                        && (data.get("guilds").is_some() || data.get("private_channels").is_some())
                    {
                        if self.account_snapshot(&data, &Default::default(), cx) {
                            self.seed_account_stores(&data);
                            self.refresh_inbox(false,cx);
                            self.startup_ready(cx);
                        }
                    }
                    changed = true;
                }
                GatewayEvent::SnapshotReady { core, parts } => {
                    if !self.account_snapshot(&core, &parts, cx) {
                        continue;
                    }
                    let me = self.data().map(|data| data.me.id.to_string());
                    self.seed_account_stores(&core);
                    self.refresh_inbox(false,cx);
                    for (kind, part) in &parts {
                        // Guild rosters and DM calls are fetched independently. A failed
                        // DM lookup marks the whole part as an error even with valid guilds.
                        if part["status"] == "ok" || (kind == "READY_VOICE_STATES" && part["guilds"].is_array()) {
                            self.stores.dispatch(kind, part, me.as_deref());
                        }
                    }
                    self.startup_ready(cx);
                    changed = true;
                }
                GatewayEvent::Dispatch { event_type, data }
                    if event_type.eq_ignore_ascii_case("reaction_added")
                        || event_type.eq_ignore_ascii_case("reaction_removed") =>
                {
                    self.reaction_event(event_type.eq_ignore_ascii_case("reaction_added"), &data, cx);
                }
                GatewayEvent::Dispatch { event_type, data } if event_type.eq_ignore_ascii_case("reaction_error") => {
                    self.reaction_error(&data, cx);
                }
                GatewayEvent::Dispatch { event_type, data } if event_type.eq_ignore_ascii_case("message_create_error") => {
                    if let Some(channel) = crate::wire::id(&data["channel_id"]) {
                        if let Some(code) = data["error_code"].as_str() {
                            self.record_dm_send_denial(&channel, code, cx);
                        }
                        if let Some(delay) = crate::app_api::ApiError::retry_after(&data) {
                            self.start_composer_retry(channel, delay, cx);
                        }
                    }
                }
                GatewayEvent::Dispatch { event_type, data } if event_type.eq_ignore_ascii_case("poll_updated") => {
                    self.group_poll_changed(&data, cx);
                }
                GatewayEvent::Dispatch { event_type, data }
                    if matches!(event_type.to_ascii_lowercase().as_str(), "poll_vote_add" | "poll_vote_remove" | "poll_ended") =>
                {
                    self.apply_poll_event(&event_type.to_ascii_lowercase(), &data, cx);
                }
                // Channel structure changes → reload open server channel list.
                GatewayEvent::Dispatch { event_type, data }
                    if matches!(
                        event_type.to_ascii_lowercase().as_str(),
                        "channel_created"
                            | "channel_updated"
                            | "channel_deleted"
                            | "category_created"
                            | "category_updated"
                            | "category_deleted"
                            | "permission_updated"
                    ) =>
                {
                    let kind = event_type.to_ascii_lowercase();
                    let me = self.data().map(|d| d.me.id.to_string());
                    self.stores.dispatch(&kind, &data, me.as_deref());
                    let event_guild = crate::wire::id(&data["guild_id"]);
                    let _ = event_guild;
                    self.channel_event(&kind, &data, cx);
                    self.settings_channel_event(&kind, &data, cx);
                    changed = true;
                }
                // DM list changes.
                GatewayEvent::Dispatch { event_type, data }
                    if matches!(
                        event_type.to_ascii_lowercase().as_str(),
                        "dm_created" | "dm_unhidden" | "dm_updated" | "dm_deleted"
                    ) =>
                {
                    let kind = event_type.to_ascii_lowercase();
                    self.group_members_event(&kind, &data, cx);
                    match kind.as_str() {
                        "dm_created" | "dm_unhidden" => {
                            // React adds the channel from the event; no list refetch.
                            let mut value = data.clone();
                            if value.get("channel_id").is_none() {
                                value["channel_id"] = value["id"].clone();
                            }
                            // a group is flagged `is_group` or typed 4 / 3; its people may come as `recipients`
                            let me = self.data().map(|data| data.me.id).unwrap_or_default();
                            value["is_group"] = serde_json::json!(crate::realtime_data::is_group_row(&data, me));
                            if let Ok(mut dm) = serde_json::from_value::<crate::app_api::DMChannel>(value) {
                                if dm.participants.is_empty() {
                                    dm.participants = data["recipients"]
                                        .as_array()
                                        .into_iter()
                                        .flatten()
                                        .filter_map(|row| {
                                            let mut row = row.clone();
                                            row["user_id"] = row.get("id").cloned().unwrap_or_default();
                                            serde_json::from_value::<crate::app_api::DMParticipant>(row).ok()
                                        })
                                        .collect();
                                }
                                if dm.last_message_at.is_none() {
                                    dm.last_message_at = Some(dm.created_at.clone());
                                }
                                self.insert_dm(dm, cx);
                            }
                        }
                        "dm_updated" => {
                            let channel_id = crate::wire::id(&data["channel_id"]);
                            if let (Some(cid), Some(home)) = (channel_id, self.data_mut()) {
                                if let Some(dm) = home.dms.iter_mut().find(|d| d.channel_id == cid) {
                                    if let Some(v) = data["name"].as_str() {
                                        dm.name = Some(v.to_owned());
                                    }
                                    if let Some(v) = data["icon"].as_str() {
                                        dm.icon = Some(v.to_owned());
                                    }
                                    if let Some(v) = data["last_message_at"].as_str() {
                                        dm.last_message_at = Some(v.to_owned());
                                    }
                                }
                            }
                        }
                        "dm_deleted" => {
                            if let Some(channel) = crate::wire::id(&data["channel_id"]) {
                                self.remove_dm_card(&channel, cx);
                            }
                        }
                        _ => {}
                    }
                    changed = true;
                }
                // Guild list changes (server rename, avatar, delete).
                GatewayEvent::Dispatch { event_type, data }
                    if matches!(
                        event_type.to_ascii_lowercase().as_str(),
                        "guild_updated" | "guild_delete" | "guild_deleted"
                    ) =>
                {
                    let kind = event_type.to_ascii_lowercase();
                    let gid = crate::wire::id(&data["guild_id"]).or_else(|| crate::wire::id(&data["id"]));
                    if let Some(gid) = gid {
                        if kind != "guild_updated" {
                            self.remove_guild_membership(&gid, cx);
                        } else {
                            let patch = crate::guild_update::fields(&data);
                            self.ss_general_patch(&gid, patch, cx);
                            self.feed_live_event(&gid, patch, cx);
                            if let Some(guilds) = self.data_mut().map(|d| &mut d.guilds) {
                                if let Some(g) = guilds.iter_mut().find(|g| g.id == gid) {
                                    if let Some(v) = patch["name"].as_str() {
                                        g.name = v.to_owned();
                                    }
                                    crate::guild_update::image(&mut g.avatar_url, patch, "avatar_url");
                                    crate::guild_update::image(&mut g.banner_url, patch, "banner_url");
                                    if let Some(v) = patch["member_count"].as_i64() {
                                        g.member_count = Some(v);
                                    }
                                }
                            }
                        }
                    }
                    changed = true;
                }
                // Member kick / ban / moderation affecting the current user → leave guild.
                GatewayEvent::Dispatch { event_type, data }
                    if matches!(
                        event_type.to_ascii_lowercase().as_str(),
                        "member_kick" | "member_ban" | "member_left" | "member_removed" | "guild_member_remove"
                    ) =>
                {
                    let me = self.data().map(|d| d.me.id);
                    let target = crate::wire::id(&data["user_id"])
                        .and_then(|s| s.parse::<i64>().ok())
                        .or_else(|| data["user_id"].as_i64());
                    if me.zip(target).is_some_and(|(me, t)| me == t) {
                        if let Some(gid) = crate::wire::id(&data["guild_id"]).filter(|id| id != "0") {
                            self.remove_guild_membership(&gid, cx);
                        }
                    }
                    let me = self.data().map(|d| d.me.id.to_string());
                    self.stores
                        .dispatch(&event_type.to_ascii_lowercase(), &data, me.as_deref());
                    changed = true;
                }
                // READY supplemental parts that arrive separately when the server did NOT use the
                // v2 snapshot handshake (this server sends READY inline, then the parts as their
                // own events). React applies them to the already-hydrated records
                // (readyHydration.ts `apply`); do the same here. Without this, DM `last_message`
                // previews stay empty because the core private_channels rows omit `last_message`.
                GatewayEvent::Dispatch { event_type, data }
                    if matches!(
                        event_type.as_str(),
                        "READY_DM_PREVIEWS" | "READY_PRESENCES" | "READY_VOICE_STATES"
                    ) =>
                {
                    if data["status"] == "ok" || data["status"].is_null()
                        || (event_type == "READY_VOICE_STATES" && data["guilds"].is_array())
                    {
                        if event_type == "READY_DM_PREVIEWS" {
                            // Merge each row's `last_message` into the matching DM.
                            if let Some(rows) = data["private_channels"].as_array() {
                                let updates: std::collections::HashMap<String, serde_json::Value> = rows
                                    .iter()
                                    .filter(|r| r.get("last_message").is_some())
                                    .filter_map(|r| crate::wire::id(&r["id"]).map(|id| (id, r["last_message"].clone())))
                                    .collect();
                                if let Some(home) = self.data_mut() {
                                    for dm in home.dms.iter_mut() {
                                        if let Some(value) = updates.get(&dm.channel_id) {
                                            match serde_json::from_value::<Option<crate::app_api::DMLastMessage>>(
                                                value.clone(),
                                            ) {
                                                Ok(decoded) => dm.last_message = decoded,
                                                Err(_) => {}
                                            }
                                        }
                                    }
                                }
                            }
                        }
                        let me = self.data().map(|d| d.me.id.to_string());
                        self.stores.dispatch(&event_type, &data, me.as_deref());
                    }
                    changed = true;
                }
                // Friend list changes.
                GatewayEvent::Dispatch { event_type, data }
                    if matches!(
                        event_type.to_ascii_lowercase().as_str(),
                        "friend_added" | "friend_removed"
                    ) =>
                {
                    self.friends_ui.socket_changed();
                    let kind = event_type.to_ascii_lowercase();
                    let me = self.data().map(|d| d.me.id.to_string());
                    self.stores.dispatch(&kind, &data, me.as_deref());
                    let other = me.as_deref().and_then(|me| me.parse::<i64>().ok()).and_then(|me| crate::friend_events::other_user(&data, me));
                    if kind == "friend_removed" {
                        if let (Some(fid), Some(home)) = (other, self.data_mut()) {
                            home.friends.retain(|f| f.friend_id != fid);
                        }
                        if let Some(fid) = other {
                            self.profile_friend_removed(fid, cx);
                        }
                    } else if other.is_some_and(|fid| !self.data().is_some_and(|home| home.friends.iter().any(|f| f.friend_id == fid))) {
                        // `friend_added` only carries ids: the person came with `friend_request_responded`. Only a list that lacks them is loaded.
                        self.reload_friends(cx);
                    }
                    self.refresh_profile_relations(cx);
                    changed = true;
                }
                GatewayEvent::Dispatch { event_type, data } if event_type.eq_ignore_ascii_case("dm_notification_settings_updated") => {
                    if let Ok(update) = serde_json::from_value(data) {
                        self.apply_dm_notification_update(update, cx);
                        changed = true;
                    }
                }
                GatewayEvent::Dispatch { event_type, data } if event_type.eq_ignore_ascii_case("dm_pins_updated") => {
                    if self.data().is_some_and(|d| crate::wire::id(&data["user_id"]) == Some(d.me.id.to_string())) {
                        for value in data["pins"].as_array().into_iter().flatten() {
                            if let Ok(pin) = serde_json::from_value(value.clone()) { self.apply_dm_pin(pin); }
                        }
                        changed = true;
                    }
                }
                GatewayEvent::Dispatch { event_type, data }
                    if matches!(event_type.to_ascii_lowercase().as_str(), "message_pinned" | "message_unpinned" | "pinned" | "unpinned") => {
                    let pinned = matches!(event_type.to_ascii_lowercase().as_str(), "message_pinned" | "pinned");
                    if crate::wire::id(&data["channel_id"]).is_some_and(|channel| self.open_scope().is_some_and(|(_, open)| open == channel)) {
                        if let Some(id) = crate::wire::id(&data["message_id"]).or_else(|| crate::wire::id(&data["id"])) {
                            if let Some(rows) = self.open_rows_mut() { if let Some(row) = rows.iter_mut().find(|row| row.id == id) {
                                row.is_pinned = pinned;
                                row.pin_expires_at = if pinned { crate::app_api::de_opt_timestamp(&data["pin_expires_at"]).ok().flatten() } else { None };
                                row.pinned_at = if pinned { crate::app_api::de_opt_timestamp(&data["pinned_at"]).ok().flatten() } else { None };
                                row.pinned_by = if pinned { crate::wire::id(&data["pinned_by"]) } else { None };
                            } }
                        }
                        if let Some(channel) = crate::wire::id(&data["channel_id"]) {
                            let changed_id = crate::wire::id(&data["message_id"]).or_else(||crate::wire::id(&data["id"]));
                            self.refresh_pin_list(&channel, changed_id.as_deref(), cx);
                        }
                        changed = true;
                    }
                }
                GatewayEvent::Dispatch { event_type, data } if event_type.eq_ignore_ascii_case("dm_receipt_update") => {
                    if let Some(channel) = crate::wire::id(&data["channel_id"]) {
                        self.refresh_pair_receipts(&channel, cx);
                    }
                }
                GatewayEvent::Dispatch { event_type, data } if !event_type.eq_ignore_ascii_case("message_ack") => {
                    let me = self.data().map(|data| data.me.id.to_string());
                    let kind = event_type.to_ascii_lowercase();
                    if kind == "guild_stickers_update" { self.message_ui.sticker_catalog = None; }
                    if matches!(kind.as_str(), "guild_created" | "guild_create") {
                        if let Some(home) = self.data_mut() {
                            crate::realtime_data::add_joined_guild(&mut home.guilds, &data, home.me.id);
                        }
                    }
                    if matches!(kind.as_str(), "interaction_response" | "interaction_followup") {
                        if kind == "interaction_response" { self.composer_command_choices(&data, cx); }
                        self.message_interaction_event(&kind, &data, cx);
                    }
                    if kind.starts_with("friend") || kind.contains("block") {
                        self.friends_ui.socket_changed();
                    }
                    // an accepted request brings the person into the list (the event carries them)
                    if kind == "friend_request_responded" {
                        self.add_accepted_friend(&data);
                    }
                    // The direct op 4 acknowledgement is uppercase. The guild-wide
                    // lowercase broadcast only updates mute/deaf settings.
                    let store_kind = if event_type == "VOICE_STATE_UPDATE" { &event_type } else { &kind };
                    self.stores.dispatch(store_kind, &data, me.as_deref());
                    if kind == "member_role_changed" {
                        let user = crate::wire::uint(&data["user_id"])
                            .or_else(|| crate::wire::uint(&data["member"]["user_id"]))
                            .and_then(|id| i64::try_from(id).ok()).filter(|id| *id > 0);
                        if let (Some(user), Some(guild)) = (user, crate::wire::id(&data["guild_id"])) {
                            self.refresh_member_roles(user, &guild, data["member"]["roles"].as_array().map(Vec::as_slice), cx);
                        }
                    }
                    if matches!(kind.as_str(), "member_update" | "member_updated" | "guild_member_updated")
                        && data["changes"].get("timeout_until").is_some()
                        && me.is_some() && crate::wire::id(&data["user_id"]) == me
                    {
                        self.voice_enforce_moderation(cx);
                    }
                    self.dm_list_group_event(&kind, &data, cx);
                    self.group_members_event(&kind, &data, cx);
                    self.sidebar_socket_event(&kind, &data);
                    if kind.starts_with("friend") || kind.contains("block") { self.refresh_profile_relations(cx); }
                    if kind.starts_with("friend_request_") {
                        if self.inbox.open { self.inbox_sync_friends(); }
                        self.inbox_invalidate(cx);
                    }
                    if kind == "app_notification" {
                        self.app_notification(&data, cx);
                    }
                    if matches!(kind.as_str(), "app_notification" | "community_invite_received" | "invite_deleted" | "inbox_state_updated") {
                        self.inbox_invalidate(cx);
                    }
                    self.on_voice_event(&kind, &data, cx);
                    self.dm_call_event(&kind, &data, cx);
                    if kind == "user_updated" {
                        self.update_self_profile_from_socket(&data);
                        self.update_people_from_socket(&data);
                        self.invalidate_home_panes(cx);
                        self.reset_dm_send_denials();
                    }
                    // The member list follows joins, leaves and role changes of the open server.
                    let open_guild = self
                        .server
                        .as_ref()
                        .and_then(|state| self.data().and_then(|d| d.guilds.get(state.guild)))
                        .map(|guild| guild.id.clone());
                    if open_guild.is_some() && crate::wire::id(&data["guild_id"]) == open_guild
                        && (kind.starts_with("member_") || matches!(kind.as_str(),
                            "role_updated" | "role_deleted" | "role_update" | "role_delete"))
                    {
                        if kind == "member_role_changed" {
                            self.apply_member_role_event(&data);
                        } else if matches!(kind.as_str(), "role_updated" | "role_update") {
                            self.apply_member_role_metadata(&data);
                        }
                        // Re-check the channel's visibility filter even after updating a known row.
                        self.refresh_members_soon(cx);
                    }
                    changed = true;
                }
                GatewayEvent::Dispatch { event_type, data } if event_type.eq_ignore_ascii_case("message_ack") => {
                    let mine = self.data().map(|data| data.me.id.to_string());
                    if data["user_id"]
                        .as_str()
                        .map(str::to_owned)
                        .or_else(|| data["user_id"].as_i64().map(|id| id.to_string()))
                        == mine
                    {
                        if let Some(channel) = data["channel_id"].as_str() {
                            self.inbox_clear_channel(channel);
                            if self.unread.clear(channel) {
                                changed = true;
                                self.inbox_invalidate(cx);
                            }
                            self.stores.set_read(channel, &data);
                        }
                    }
                }
                GatewayEvent::Status(status) => {
                    if status == crate::gateway::ConnectionStatus::Connected && self.realtime.status != status {
            self.message_ui.tools.thread_index = Default::default();
                        self.guild_commands_changed(None, cx);
                    }
                    let connection_changed = self.realtime.status != status;
                    self.realtime.status = status;
                    if status != crate::gateway::ConnectionStatus::Connected { self.sync_conversation(false, cx); }
                    if status != crate::gateway::ConnectionStatus::Connected {
                        if self.guild_shared.is_some() {
                            self.close_shared(cx);
                        }
                        if let Some(settings) = self.settings.as_mut() {
                            settings.developer_actions = None;
                            settings.sharing = Default::default();
                        }
                        self.profile_suggestions.reset_views();
                    }
                    if connection_changed {
                        self.guild_suggestion_change("connection", &serde_json::Value::Null, cx);
                        self.guild_admin_changed("connection", &serde_json::Value::Null, cx);
                    }
                    if status == crate::gateway::ConnectionStatus::Connecting {
                        self.realtime.error = None;
                    }
                    changed = true;
                }
                GatewayEvent::Diagnostic(text) => {
                    eprintln!("gateway: {text}");
                    changed |= self.voice_join_refused(&text, cx);
                }
                GatewayEvent::Error(text) => {
                    self.realtime.error = Some(text);
                    // the gateway stops for good on 1008 "account restricted": read the status
                    self.moderation_refresh(cx);
                    changed = true;
                }
                _ => {}
            }
        }
        if self.stores.voice_revision != voice_revision {
            if let Some(panes) = &self.panes { panes.invalidate_rail(cx); }
        }
        if dm_sidebar_changed {
            self.invalidate_dm_sidebar(cx);
        }
        if changed || dm_sidebar_changed {
            self.schedule_startup_save(cx);
        }
        if changed {
            cx.notify();
        }
    }

    fn seed_account_stores(&mut self, core: &serde_json::Value) {
        self.stores.snapshot(core);
        self.unread.seed(core);
        if let Some(states) = core["read_states"].as_array() {
            let mut seen = std::collections::HashSet::with_capacity(states.len());
            for row in states {
                if let Some(channel) = crate::wire::id(&row["channel_id"]).filter(|id| !id.is_empty()) {
                    self.stores.set_read(&channel, row);
                    seen.insert(channel);
                }
            }
            self.stores.reads.retain(|id, _| seen.contains(id));
        }
    }

    fn account_snapshot(
        &mut self,
        core: &serde_json::Value,
        parts: &std::collections::BTreeMap<String, serde_json::Value>,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some(data) = self.data() else { return false };
        let guild = self
            .server
            .as_ref()
            .and_then(|state| data.guilds.get(state.guild))
            .map(|guild| guild.id.clone());
        let dm = self
            .dm
            .as_ref()
            .and_then(|state| data.dms.get(state.index))
            .map(|dm| dm.channel_id.clone());
        let mut parsed = match crate::realtime_data::snapshot(core, parts, data.me.id) {
            Ok(value) => value,
            Err(error) => {
                eprintln!("{error}");
                if let Some(gateway) = &self.gateway {
                    gateway.fresh_snapshot();
                }
                return false;
            }
        };
        parsed.keep_missing_parts(core, parts, data);
        if let Some(joined) = &parsed.guilds {
            let joined: std::collections::HashSet<_> = joined.iter().map(|row| row.id.as_str()).collect();
            let lost: Vec<_> = data.guilds.iter().filter(|row| !joined.contains(row.id.as_str()))
                .map(|row| row.id.clone()).collect();
            for id in lost {
                self.remove_guild_membership(&id, cx);
            }
        }
        self.store_guild_rows(core);
        if let Some(changelog) = core["changelog"].as_object().cloned().or_else(|| parts.values().find_map(|part| part["changelog"].as_object().cloned())) {
            if let Some(current) = changelog.get("current_version").and_then(|v| v.as_i64()) {
                self.changelog_versions(current, changelog.get("last_seen_version").and_then(|v| v.as_i64()), cx);
            }
        }
        let Some(data) = self.data_mut() else { return false };
        if let Some(rows) = parsed.guilds {
            crate::startup::reconcile(&mut data.guilds, rows, |row| row.id.clone());
        }
        if let Some(mut rows) = parsed.dms {
            // keep_missing_parts must match the original wire rows before filtering.
            rows.retain_mut(|dm| dm.resolve_peer(data.me.id));
            crate::startup::reconcile(&mut data.dms, rows, |row| row.channel_id.clone());
        }
        if let Some(rows) = parsed.friends {
            crate::startup::reconcile(&mut data.friends, rows, |row| row.friend_id);
        }
        let guild_index = guild.and_then(|id| data.guilds.iter().position(|guild| guild.id == id));
        let dm_index = dm.and_then(|id| data.dms.iter().position(|dm| dm.channel_id == id));
        if let Some(state) = self.server.as_mut() {
            if let Some(index) = guild_index {
                state.guild = index;
            } else {
                self.server = None;
            }
        }
        if let Some(state) = self.dm.as_mut() {
            if let Some(index) = dm_index {
                state.index = index;
            } else {
                self.dm = None;
            }
        }
        self.selected = guild_index;
        self.merge_dm_pins();
        self.merge_dm_notifications(cx);
        self.realtime.snapshot_ready = true;
        self.record_profile_activity(cx);
        if self.data().is_some_and(|data| !data.guilds.is_empty()) {
            self.load_guild_tags(true, cx);
        }
        self.moderation_refresh(cx);
        self.ensure_open_profile_sections(cx);
        if core["guilds"].is_array() {
            self.reconcile_ready_rooms(cx);
            self.guild_suggestion_change("connection", &serde_json::Value::Null, cx);
        }
        self.sync_gateway_subscriptions();
        if let Some((parent, thread)) = self.thread_split() {
            // Messages missed while offline are not replayed, in either of the two chats.
            for channel in [parent, thread] {
                self.in_pane(Some(&channel), |this| this.load_channel_messages(channel.clone(), cx));
            }
        } else if let Some(channel) = self.server.as_ref().filter(|state| state.forum.is_none()).and_then(|state| state.channel.clone()) {
            self.open_channel(channel, cx);
        } else if let Some(state) = self.dm.as_mut() {
            // A fresh snapshot has no replay of messages missed while offline.
            // A reader in older history must keep their place and unread marker.
            if matches!(&state.messages, Fetch::Ready(rows) if !rows.is_empty())
                && (state.pagination.around_history || !state.messages_list.is_at_bottom(gpui::px(4.0)))
            {
                state.pagination.around_history = true;
                state.pagination.newer_arrived = true;
                self.load_newer_messages(cx);
            } else {
                let index = state.index;
                self.open_dm_history(index, true, cx);
            }
        }
        true
    }

    fn open_messages_loading(&self) -> bool {
        self.server
            .as_ref()
            .is_some_and(|state| matches!(state.messages, Fetch::Loading))
            || self
                .dm
                .as_ref()
                .is_some_and(|state| matches!(state.messages, Fetch::Loading))
    }
    pub(crate) fn replay_pending_messages(&mut self, channel: &str, cx: &mut Context<Self>) {
        self.restore_local_interaction_messages(channel);
        let pending = std::mem::take(&mut self.realtime.pending)
            .into_iter()
            .filter(|event| history_event_channel(event) == Some(channel))
            .collect();
        self.apply_events(pending, true, cx);
    }

    /// Reloads the member list shortly after presence or membership changes, once per burst.
    pub(crate) fn refresh_members_soon(&mut self, cx: &mut Context<Self>) {
        if self.members_stale {
            return;
        }
        self.members_stale = true;
        let generation = self.realtime.generation;
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(Duration::from_secs(3)).await;
            let _ = this.update(cx, |this, cx| {
                if this.realtime.generation != generation {
                    return;
                }
                this.members_stale = false;
                let Some((index, channel)) = this
                    .server
                    .as_ref()
                    .and_then(|state| this.primary_channel().map(|channel| (state.guild, channel)))
                else {
                    return;
                };
                if let Some(state) = this.server.as_mut() {
                    state.members_target = match &state.members {
                        crate::home::Fetch::Ready(rows) => rows.iter().filter(|line| matches!(line, crate::server::Line::Member(_))).count(),
                        _ => 0,
                    };
                }
                this.load_members(index, channel, cx);
            });
        })
        .detach();
    }

    /// `handleMessageCreatedEvent` for a DM: the card's preview (`last_message`) and time (`last_message_at`, only when newer) come
    /// from the event (`dmLastMessageFromEvent`). A message of a conversation that is not known yet is kept until it is added.
    fn apply_dm_message(&mut self, raw: &serde_json::Value, channel: &str) -> bool {
        let preview = dm_last_message_from_event(raw);
        let stamp = event_time(raw);
        let known = self.data().is_some_and(|data| data.dms.iter().any(|dm| dm.channel_id == channel));
        if crate::gateway::event_logging() {
            eprintln!("DM: message of {channel}: the card is {}", if known { "known, its preview is set from the event" } else { "NOT in the list, the preview waits for dm_created / dm_unhidden" });
        }
        if !known {
            // React keeps these only for messages with an author, newest wins, at most 50
            if raw.get("author").is_some() || raw.get("author_id").is_some() || raw.get("user_id").is_some() {
                self.pending_dm_previews.retain(|(waiting, _)| waiting != channel);
                self.pending_dm_previews.push((channel.to_owned(), preview));
                if self.pending_dm_previews.len() > 50 {
                    self.pending_dm_previews.remove(0);
                }
            }
            return false;
        }
        if let Some(dm) = self.data_mut().and_then(|data| data.dms.iter_mut().find(|dm| dm.channel_id == channel)) {
            if dm.last_message.as_ref().is_some_and(|current| {
                let old_time = crate::wire::id(&current.created_at)
                    .map_or(0, |value| crate::dm_cards::to_ms(&value));
                old_time > crate::dm_cards::to_ms(&stamp)
            }) {
                return false;
            }
            dm.last_message = Some(preview);
            let newer = dm.last_message_at.as_deref().map_or(true, |old| crate::dm_cards::to_ms(&stamp) > crate::dm_cards::to_ms(old));
            if newer {
                dm.last_message_at = Some(stamp);
            }
            return true;
        }
        false
    }

    /// Mark the sidebar preview immediately, then fetch the latest remaining DM message.
    fn revert_dm_last_message(&mut self, channel: &str, deleted: &str, cx: &mut Context<Self>) -> bool {
        let Some(message) = self.data_mut()
            .and_then(|data| data.dms.iter_mut().find(|dm| dm.channel_id == channel))
            .and_then(|dm| dm.last_message.as_mut())
            .filter(|message| message.id == deleted && message.message_type != crate::dm_cards::DELETED_PREVIEW)
        else {
            self.pending_dm_previews.retain(|(id, preview)| id != channel || preview.id != deleted);
            return false;
        };
        message.message_type = crate::dm_cards::DELETED_PREVIEW.to_owned();
        message.content.clear();
        message.has_attachments = Some(false);

        let (channel, deleted) = (channel.to_owned(), deleted.to_owned());
        let (request_channel, request_deleted) = (channel.clone(), deleted.clone());
        self.run_in_background(
            move |api| {
                // two, because the server may still list the deleted one
                let query = crate::app_api::MessageQuery { limit: Some(2), ..Default::default() };
                let page = api.list_dm_messages(&request_channel, &query)?;
                Ok(previous_message(page.messages, &request_deleted))
            },
            move |this, result, cx| {
                let Ok(previous) = result else { return };
                let Some(dm) = this.data_mut().and_then(|data| data.dms.iter_mut().find(|dm| dm.channel_id == channel)) else { return };
                if dm.last_message.as_ref().is_none_or(|message| message.id != deleted || message.message_type != crate::dm_cards::DELETED_PREVIEW) {
                    return;
                }
                match previous {
                    Some(message) => {
                        if !message.created_at.is_empty() {
                            dm.last_message_at = Some(message.created_at.clone());
                        }
                        dm.last_message = Some(dm_last_message_from_message(&message));
                    }
                    None => dm.last_message = None,
                }
                this.invalidate_dm_sidebar(cx);
            },
            cx,
        );
        true
    }

    /// `user_updated` of somebody else (a friend, a DM contact): what changed (`changes`, e.g. `allow_direct_messages`) is applied to
    /// the DM cards' people and the friend list, so the composer of an open DM follows a changed "who may message me" setting.
    fn update_people_from_socket(&mut self, event: &serde_json::Value) {
        let Some(user) = crate::wire::id(&event["userId"]).or_else(|| crate::wire::id(&event["user_id"])).or_else(|| crate::wire::id(&event["id"])).and_then(|id| id.parse::<i64>().ok()) else {
            return;
        };
        let patch = event.get("changes").filter(|changes| changes.is_object()).unwrap_or(event);
        let effects = crate::name_style::update_effects(user, patch);
        if let Some(data) = self.data_mut() {
            if data.me.id == user {
                if let Some(effects) = effects {
                    let [mini, avatar, profile] = effects.names().map(|id| id.map(str::to_owned));
                    data.me.mini_background = mini;
                    data.me.avatar_effect = avatar;
                    data.me.profile_effect = profile;
                }
            } else {
                apply_user_patch(&mut data.dms, &mut data.friends, user, patch);
            }
        }
    }

    fn bump_dm(&mut self, channel: &str) {
        let Some(position) = self
            .data()
            .and_then(|data| data.dms.iter().position(|dm| dm.channel_id == channel))
        else {
            return;
        };
        if position == 0 {
            return;
        }
        if let Some(data) = self.data_mut() {
            let dm = data.dms.remove(position);
            data.dms.insert(0, dm);
        }
        if let Some(state) = self.dm.as_mut() {
            if state.index == position {
                state.index = 0;
            } else if state.index < position {
                state.index += 1;
            }
        }
    }

    fn set_presence(&mut self, user: &str, state: &str) -> bool {
        let Ok(user) = user.parse::<i64>() else { return false };
        let status = if state == "invisible" { "offline" } else { state }.to_owned();
        let Some(data) = self.data_mut() else { return false };
        let mut changed = false;
        for friend in data.friends.iter_mut().filter(|friend| friend.friend_id == user) {
            friend.presence = Some(Presence {
                status: status.clone(),
                ..friend.presence.clone().unwrap_or_default()
            });
            changed = true;
        }
        for dm in data.dms.iter_mut() {
            for participant in dm
                .participant
                .iter_mut()
                .chain(dm.participants.iter_mut())
                .filter(|participant| participant.user_id == user)
            {
                participant.presence = Some(Presence {
                    status: status.clone(),
                    ..participant.presence.clone().unwrap_or_default()
                });
                changed = true;
            }
        }
        changed
    }
}

/// A changed profile of `user` in every place the lists hold it: the person of each DM and the metadata of the friend.
pub(crate) fn apply_user_patch(dms: &mut [crate::app_api::DMChannel], friends: &mut [crate::app_api::Friend], user: i64, patch: &serde_json::Value) {
    for dm in dms.iter_mut() {
        for person in dm.participant.iter_mut().chain(dm.participants.iter_mut()).filter(|person| person.user_id == user) {
            crate::profile_store::overlay_identity(person, patch);
        }
    }
    for friend in friends.iter_mut().filter(|friend| friend.friend_id == user) {
        if let Some(status) = crate::profile_store::custom_status_patch(patch, friend.custom_status.as_ref()) {
            friend.custom_status = (!status.is_null()).then_some(status);
        }
        let meta = &mut friend.friend_metadata;
        for (key, target) in [("username", &mut meta.username), ("display_name", &mut meta.display_name)] {
            if let Some(value) = patch.get(key).and_then(|value| value.as_str()) {
                *target = value.to_owned();
            }
        }
        for (key, target) in [
            ("avatar_url", &mut meta.avatar_url),
            ("banner_url", &mut meta.banner_url),
            ("bio", &mut meta.bio),
            ("pronouns", &mut meta.pronouns),
            ("profile_theme", &mut meta.profile_theme),
            ("allow_direct_messages", &mut meta.allow_direct_messages),
        ] {
            if let Some(value) = patch.get(key).filter(|value| value.is_null() || value.is_string()) {
                *target = value.as_str().map(str::to_owned);
            }
        }
    }
}

/// The newest of `messages` that is not `deleted`.
pub(crate) fn previous_message(messages: Vec<Message>, deleted: &str) -> Option<Message> {
    messages.into_iter().filter(|message| message.id != deleted).max_by_key(|message| message.id.parse::<u64>().unwrap_or(0))
}

/// A card's preview made of a message the REST history returned.
pub(crate) fn dm_last_message_from_message(message: &Message) -> crate::app_api::DMLastMessage {
    crate::app_api::DMLastMessage {
        id: message.id.clone(),
        content: message.content.clone(),
        message_type: if message.message_type.is_empty() { "default".to_owned() } else { message.message_type.clone() },
        created_at: serde_json::Value::String(message.created_at.clone()),
        has_attachments: Some(!message.attachments.is_empty()),
        author: message.author.clone(),
        mentions: message.mentions.clone(),
    }
}

/// When the message was created, as the card's time wants it (an RFC 3339 text or a unix time); now when the event has none.
fn history_event_channel(event: &GatewayEvent) -> Option<&str> {
    match event {
        GatewayEvent::MessageCreated(event) => Some(&event.channel_id),
        GatewayEvent::MessageUpdated(event) => Some(&event.channel_id),
        GatewayEvent::MessageDeleted(event) => Some(&event.channel_id),
        GatewayEvent::Dispatch { event_type, data }
            if event_type.eq_ignore_ascii_case("interaction_response")
                && crate::wire::uint(&data["type"]) == Some(7) => data["channel_id"].as_str(),
        _ => None,
    }
}

fn event_time(raw: &serde_json::Value) -> String {
    match &raw["created_at"] {
        serde_json::Value::String(text) if !text.is_empty() => text.clone(),
        serde_json::Value::Number(number) => number.as_f64().map_or_else(now_text, |time| {
            // seconds or milliseconds, like `created_at < 1e12 ? created_at * 1000 : created_at`
            let ms = if time < 1e12 { time * 1000.0 } else { time };
            (ms as i64).to_string()
        }),
        _ => now_text(),
    }
}

fn now_text() -> String {
    chrono::Utc::now().to_rfc3339()
}

/// `dmLastMessageFromEvent`: the sidebar preview of a DM, built from a realtime `message_created` payload.
pub(crate) fn dm_last_message_from_event(raw: &serde_json::Value) -> crate::app_api::DMLastMessage {
    use crate::app_api::{DMLastMessage, UserMeta};
    let text = |value: &serde_json::Value| value.as_str().filter(|text| !text.is_empty()).map(str::to_owned);
    let author = raw.get("author").filter(|author| author.is_object());
    let from_author = |key: &str| author.and_then(|author| text(&author[key]));
    let username = text(&raw["username"]).or_else(|| from_author("username")).unwrap_or_default();
    let display_name = text(&raw["display_name"]).or_else(|| text(&raw["username"])).or_else(|| from_author("display_name")).or_else(|| from_author("username")).unwrap_or_default();
    let id = crate::wire::id(&raw["user_id"])
        .or_else(|| crate::wire::id(&raw["author_id"]))
        .or_else(|| author.and_then(|author| crate::wire::id(&author["id"])))
        .and_then(|id| id.parse::<i64>().ok())
        .unwrap_or_default();
    let attachments = raw["attachments"].as_array().is_some_and(|rows| !rows.is_empty());
    DMLastMessage {
        id: crate::wire::id(&raw["message_id"]).or_else(|| crate::wire::id(&raw["id"])).unwrap_or_default(),
        content: raw["content"].as_str().filter(|s| !s.is_empty())
            .or_else(|| raw["sticker_items"][0]["name"].as_str()).unwrap_or_default().to_owned(),
        message_type: text(&raw["type"]).unwrap_or_else(|| "default".to_owned()),
        created_at: raw.get("created_at").filter(|value| !value.is_null()).cloned().unwrap_or_else(|| serde_json::json!(chrono::Utc::now().timestamp_millis())),
        has_attachments: Some(raw["has_attachments"].as_bool().unwrap_or(false) || attachments),
        author: Some(UserMeta {
            id,
            username,
            display_name: Some(display_name),
            avatar_url: text(&raw["avatar_url"]).or_else(|| from_author("avatar_url")),
            ..Default::default()
        }),
        mentions: crate::chat::message_policy::message_mentions(raw, &serde_json::Value::Null)
            .unwrap_or(serde_json::Value::Null),
    }
}

/// A `message_created` payload as a `Message`. The gateway sends explicit `null`s (system messages, DMs) for
/// fields the REST responses leave out, and serde's `default` only covers missing keys, so a `null` in a
/// `Vec` / number / string field made the whole message fail to parse and vanish until the channel was reloaded.
/// Retry without the nulls before giving up.
pub(crate) fn parse_realtime_message(raw: &serde_json::Value) -> Option<Message> {
    let mut message = match serde_json::from_value::<Message>(raw.clone()) {
        Ok(message) => Some(message),
        Err(first) => {
            let mut cleaned = raw.clone();
            if let Some(map) = cleaned.as_object_mut() {
                map.retain(|_, value| !value.is_null());
            }
            match serde_json::from_value::<Message>(cleaned) {
                Ok(message) => Some(message),
                Err(error) => {
                    eprintln!("realtime: dropped an unreadable message_created ({first}; {error})");
                    None
                }
            }
        }
    }?;

    // Gateway events carry the id flat as `message_id`; without it every event of one message
    // would look like a different, anonymous message (double unread counts, no popup preview).
    if message.id.is_empty() {
        if let Some(id) = crate::wire::id(&raw["message_id"]) {
            message.id = id;
        }
    }
    if message.channel_id.is_empty() {
        if let Some(channel) = crate::wire::id(&raw["channel_id"]) {
            message.channel_id = channel;
        }
    }
    if let Some(mentions) = crate::chat::message_policy::message_mentions(raw, &message.mentions) {
        message.mentions = mentions;
    }
    fill_author_from_flat_fields(&mut message, raw);
    // Gateway events carry flat reply fields, while the history API and the
    // message renderer use a nested reply_to object.
    let mut reply = message.reply_to.take().and_then(|value| match value {
        serde_json::Value::Object(fields) => Some(fields),
        _ => None,
    }).unwrap_or_default();
    let nested_id = reply.get("id").and_then(crate::wire::id).filter(|id| !id.is_empty());
    let flat_id = crate::wire::id(&raw["reply_to_id"]).filter(|id| !id.is_empty());
    if let Some(id) = nested_id.as_ref().or(flat_id.as_ref()) {
        reply.insert("id".into(), serde_json::Value::String(id.clone()));
        if nested_id.is_none() || flat_id.as_ref().is_none_or(|flat| flat == id) {
            for (field, flat) in [
                ("content", "reply_to_preview"),
                ("author", "reply_to_author"),
                ("mentions", "reply_to_mentions"),
            ] {
                if let Some(value) = raw.get(flat).filter(|value| {
                    !value.is_null() && reply.get(field).is_none_or(serde_json::Value::is_null)
                }) {
                    reply.insert(field.into(), value.clone());
                }
            }
        }
        message.reply_to = Some(serde_json::Value::Object(reply));
    }
    Some(message)
}

/// The message-service sends the sender as flat fields (`user_id`, `username`, `display_name`, `avatar_url`,
/// `color`) with no `author` object. Without this the live row had no role colour (the name was drawn white)
/// until the channel was reloaded from REST.
fn fill_author_from_flat_fields(message: &mut Message, raw: &serde_json::Value) {
    let text = |key: &str| raw[key].as_str().filter(|value| !value.is_empty()).map(str::to_owned);
    let flat_color = raw["color"].as_i64().or_else(|| raw["color"].as_f64().filter(|c| c.fract() == 0.0).map(|c| c as i64));
    let flat_id = crate::wire::id(&raw["user_id"]).and_then(|id| id.parse::<i64>().ok()).filter(|id| *id > 0);
    if message.author_id.is_empty() {
        if let Some(id) = flat_id {
            message.author_id = id.to_string();
        }
    }
    match message.author.as_mut() {
        Some(author) => {
            if author.color.is_none() {
                author.color = flat_color;
            }
            if author.id <= 0 {
                author.id = flat_id.unwrap_or(author.id);
            }
        }
        None => {
            let username = text("username");
            let display_name = text("display_name");
            if flat_id.is_none() && username.is_none() && display_name.is_none() {
                return;
            }
            message.author = Some(crate::app_api::UserMeta {
                id: flat_id.unwrap_or_default(),
                username: username.unwrap_or_default(),
                display_name,
                avatar_url: text("avatar_url"),
                color: flat_color,
                ..Default::default()
            });
        }
    }
}

/// A reply whose event carried only `reply_to_id` (the service had not loaded the quoted row): the quote is
/// taken from the rows already in the channel, so the reply line does not wait for a reload.
pub(crate) fn fill_reply_from_rows(message: &mut Message, rows: &[Message]) {
    let Some(reply) = message.reply_to.as_mut().and_then(serde_json::Value::as_object_mut) else { return };
    let Some(id) = reply.get("id").and_then(crate::wire::id) else { return };
    let has_content = reply.get("content").and_then(serde_json::Value::as_str).is_some_and(|text| !text.is_empty());
    let has_author = reply.get("author").is_some_and(|author| author.is_object());
    if has_content && has_author {
        return;
    }
    let Some(quoted) = rows.iter().find(|row| row.id == id) else { return };
    if !has_content {
        reply.insert("content".into(), serde_json::Value::String(quoted.content.chars().take(80).collect()));
        if !quoted.sticker_items.is_empty() {
            reply.insert("sticker_items".into(), serde_json::json!(quoted.sticker_items));
        }
        if !quoted.mentions.is_null() {
            reply.entry("mentions").or_insert_with(|| quoted.mentions.clone());
        }
    }
    if !has_author {
        if let Some(author) = quoted.author.as_ref() {
            reply.insert("author".into(), serde_json::json!({
                "id": author.id,
                "username": author.username,
                "display_name": author.display_name,
                "avatar_url": author.avatar_url,
            }));
        }
    }
}

fn patch_realtime_message(message: &mut Message, raw: &serde_json::Value) {
    crate::chat::message_policy::patch_message_content(message, raw);
    if let Some(flags) = crate::wire::uint(&raw["flags"]).and_then(|flags| i64::try_from(flags).ok()) {
        message.flags = flags;
    }
    if let Some(pinned) = raw["is_pinned"].as_bool() {
        message.is_pinned = pinned;
        message.pin_expires_at = if pinned { crate::app_api::de_opt_timestamp(&raw["pin_expires_at"]).ok().flatten() } else { None };
    }
    if raw["is_pinned"] == false {
        message.pinned_at = None;
        message.pinned_by = None;
    } else {
        if let Some(value) = raw.get("pinned_at") {
            if let Ok(timestamp) = crate::app_api::de_opt_timestamp(value) {
                message.pinned_at = timestamp;
            }
        }
        if let Some(value) = raw.get("pinned_by") {
            message.pinned_by = crate::wire::id(value);
        }
    }
    if let Some(value) = raw.get("edited_at") {
        if let Ok(timestamp) = crate::app_api::de_opt_timestamp(value) {
            message.edited_at = timestamp;
            message.is_edited = message.edited_at.is_some();
        }
    }
    if let Some(edited) = raw["is_edited"].as_bool() {
        message.is_edited = edited;
    }
}

fn patch_dm_message_preview(preview: &mut crate::app_api::DMLastMessage, raw: &serde_json::Value) -> bool {
    let mut changed = false;
    if let Some(content) = raw.get("content").map(|content| content.as_str().unwrap_or_default())
        .filter(|content| *content != preview.content)
    {
        preview.content = content.to_owned();
        changed = true;
    }
    if let Some(mentions) = crate::chat::message_policy::message_mentions(raw, &preview.mentions)
        .filter(|mentions| *mentions != preview.mentions)
    {
        preview.mentions = mentions;
        changed = true;
    }
    if let Some(has_attachments) = raw["attachments"].as_array().map(|attachments| !attachments.is_empty())
        .filter(|has_attachments| Some(*has_attachments) != preview.has_attachments)
    {
        preview.has_attachments = Some(has_attachments);
        changed = true;
    }
    changed
}

#[cfg(test)]
mod realtime_message_tests {
    use super::parse_realtime_message;

    #[test]
    fn duplicate_dm_preview_updates_do_not_need_a_redraw() {
        let mut preview = crate::app_api::DMLastMessage::default();
        let first = serde_json::json!({"content": "new text", "attachments": [], "mentions": {"users": []}});
        assert!(super::patch_dm_message_preview(&mut preview, &first));
        assert!(!super::patch_dm_message_preview(&mut preview, &first));
        assert_eq!(preview.content, "new text");
    }

    #[test]
    fn live_patch_updates_attachments_and_pins_without_marking_a_text_edit() {
        let mut message = crate::app_api::Message::default();
        super::patch_realtime_message(&mut message, &serde_json::json!({
            "attachments": [{"attachment_id": "8", "thumbnail_url": "https://cdn.example/cover.png"}],
            "is_pinned": true, "pinned_at": 1764200050.0, "pinned_by": "9",
        }));
        assert_eq!(message.attachments[0].id, "8");
        assert_eq!(message.attachments[0].thumbnail_url.as_deref(), Some("https://cdn.example/cover.png"));
        assert!(message.is_pinned);
        assert!(message.pinned_at.is_some());
        assert_eq!(message.pinned_by.as_deref(), Some("9"));
        assert!(!message.is_edited);

        super::patch_realtime_message(&mut message, &serde_json::json!({"is_pinned": false}));
        assert_eq!(message.attachments.len(), 1);
        assert!(!message.is_pinned);
        assert!(message.pinned_at.is_none() && message.pinned_by.is_none());
        super::patch_realtime_message(&mut message, &serde_json::json!({"attachments": []}));
        assert!(message.attachments.is_empty());
    }

    /// A real DM `message_created` of the gateway: numbers as floats, `participants`, an empty `guild_id`.
    #[test]
    fn a_dm_message_created_of_the_gateway_parses_and_makes_a_card_preview() {
        let raw = serde_json::json!({
            "activity_excluded": false,
            "author": {"username": "polatalemdars", "avatar_url": "https://cdn.jubbio.com/a.png", "display_name": "Tester", "id": "145"},
            "content": "bbbbb", "flags": 0.0, "id": "650110094968635392", "nonce": "1795993523946-kh7q7s9wp",
            "participants": ["1", "145"], "user_id": 145.0, "channel_id": "518781410962583552",
            "created_at": 1795993525.0, "expires_at": null, "guild_id": "", "type": "default"
        });
        let message = parse_realtime_message(&raw).expect("the message parses");
        assert_eq!(message.content, "bbbbb");
        let preview = super::dm_last_message_from_event(&raw);
        assert_eq!((preview.id.as_str(), preview.content.as_str()), ("650110094968635392", "bbbbb"));
        assert_eq!(preview.author.unwrap().id, 145);
    }

    /// The gateway sends picture sizes as floats (`533.0`) and leaves strings of attachments / authors / reactions `null`.
    #[test]
    fn float_sizes_and_nested_nulls_do_not_drop_a_message() {
        let raw = serde_json::json!({
            "id": "1", "channel_id": "2", "content": "", "type": "default",
            "author": {"id": 7, "username": null, "color": 255.0},
            "attachments": [{"id": "9", "filename": null, "content_type": null, "url": null, "size": 1024.0, "width": 533.0, "height": 300.0}],
            "reactions": [{"emoji": null, "count": 2.0, "me": false}]
        });
        let message = parse_realtime_message(&raw).expect("the message parses");
        assert_eq!(message.attachments[0].width, Some(533));
        assert_eq!(message.attachments[0].height, Some(300));
        assert_eq!(message.attachments[0].size, 1024);
        assert_eq!(message.attachments[0].filename, "");
        assert_eq!(message.author.unwrap().color, Some(255));
        assert_eq!(message.reactions[0].count, 2);
    }

    #[test]
    fn a_dm_message_event_gives_the_cards_preview() {
        let raw = serde_json::json!({
            "id": "99", "channel_id": "20", "content": "selam", "type": "default", "created_at": 1_800_000_000.0,
            "author": {"id": 7, "username": "ali", "display_name": "Ali", "avatar_url": "a.png"},
            "attachments": [{"id": "1"}], "mentions": {"users": [{"id": "1", "username": "me"}]}
        });
        let preview = super::dm_last_message_from_event(&raw);
        assert_eq!((preview.id.as_str(), preview.content.as_str(), preview.message_type.as_str()), ("99", "selam", "default"));
        assert_eq!(preview.has_attachments, Some(true));
        let author = preview.author.unwrap();
        assert_eq!((author.id, author.username.as_str(), author.display_name.as_deref()), (7, "ali", Some("Ali")));
        assert_eq!(preview.mentions["users"][0]["username"], "me");
        // the card's time: a unix time in seconds becomes milliseconds
        assert_eq!(super::event_time(&raw), "1800000000000");
        assert_eq!(super::event_time(&serde_json::json!({"created_at": "2026-11-29T10:00:00Z"})), "2026-11-29T10:00:00Z");
    }

    /// The backend sends `user_updated { userId, changes: { allow_direct_messages } }` to DM contacts and friends.
    #[test]
    fn a_changed_dm_setting_reaches_the_dm_person_and_the_friend() {
        use crate::app_api::{DMChannel, DMParticipant, Friend};
        let person = |id: i64, allow: &str| DMParticipant { user_id: id, allow_direct_messages: Some(allow.to_owned()), ..Default::default() };
        let mut dms = vec![
            DMChannel { channel_id: "1".into(), participant: Some(person(7, "none")), participants: vec![person(7, "none")], ..Default::default() },
            DMChannel { channel_id: "2".into(), participant: Some(person(8, "none")), ..Default::default() },
        ];
        let mut friends = vec![Friend { friend_id: 7, ..Default::default() }];
        friends[0].friend_metadata.allow_direct_messages = Some("none".into());
        super::apply_user_patch(&mut dms, &mut friends, 7, &serde_json::json!({"allow_direct_messages": "all"}));
        assert_eq!(dms[0].participant.as_ref().unwrap().allow_direct_messages.as_deref(), Some("all"));
        assert_eq!(dms[0].participants[0].allow_direct_messages.as_deref(), Some("all"));
        assert_eq!(friends[0].friend_metadata.allow_direct_messages.as_deref(), Some("all"));
        // somebody else's DM is not touched
        assert_eq!(dms[1].participant.as_ref().unwrap().allow_direct_messages.as_deref(), Some("none"));
        // an explicit null clears the setting, a patch without the key leaves it
        super::apply_user_patch(&mut dms, &mut friends, 7, &serde_json::json!({"display_name": "Yeni"}));
        assert_eq!(dms[0].participant.as_ref().unwrap().allow_direct_messages.as_deref(), Some("all"));
        assert_eq!(dms[0].participant.as_ref().unwrap().display_name, "Yeni");
    }

    #[test]
    fn the_card_goes_back_to_the_message_before_a_deleted_one() {
        let row = |id: &str, content: &str| serde_json::from_value::<crate::app_api::Message>(serde_json::json!({"id": id, "channel_id": "2", "content": content, "created_at": "2026-11-29T10:00:00Z", "author": {"id": 3, "username": "ali"}})).unwrap();
        // the server may still list the deleted one: the newest of the others is the card's message
        let previous = super::previous_message(vec![row("90", "silindi"), row("85", "bir önceki")], "90").unwrap();
        assert_eq!(previous.id, "85");
        let preview = super::dm_last_message_from_message(&previous);
        assert_eq!((preview.id.as_str(), preview.content.as_str(), preview.message_type.as_str()), ("85", "bir önceki", "default"));
        assert_eq!(preview.has_attachments, Some(false));
        assert_eq!(preview.author.unwrap().username, "ali");
        // nothing else left: no preview
        assert!(super::previous_message(vec![row("90", "silindi")], "90").is_none());
        assert!(super::previous_message(Vec::new(), "90").is_none());
    }

    #[test]
    fn flat_event_fields_and_missing_type_still_give_a_preview() {
        let raw = serde_json::json!({"message_id": 5, "channel_id": "3", "user_id": "12", "username": "veli", "content": null});
        let preview = super::dm_last_message_from_event(&raw);
        assert_eq!(preview.id, "5");
        assert_eq!(preview.message_type, "default");
        assert_eq!(preview.content, "");
        let author = preview.author.unwrap();
        assert_eq!((author.id, author.display_name.as_deref()), (12, Some("veli")));
    }

    #[test]
    fn a_flat_message_id_becomes_the_message_id() {
        let raw = serde_json::json!({"message_id": 5.0, "channel_id": "3", "content": "hi", "user_id": "9"});
        let message = parse_realtime_message(&raw).unwrap();
        assert_eq!((message.id.as_str(), message.channel_id.as_str()), ("5", "3"));
    }

    #[test]
    fn null_fields_do_not_drop_a_message() {
        let raw = serde_json::json!({
            "id": "1", "channel_id": "2", "content": "x", "type": "system", "content_type": null,
            "flags": null, "reactions": null, "is_edited": null, "attachments": null,
        });
        assert_eq!(parse_realtime_message(&raw).map(|message| message.id), Some("1".to_owned()));
    }
}
