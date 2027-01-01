//! Account-scoped state received from the gateway. Entity values keep the
//! backend fields used by the corresponding web stores, including partial
//! updates and explicit nulls.
use crate::wire::{id, merge, rows, uint};
use serde_json::{json, Value};
use std::collections::{HashMap, HashSet};

type Entities = HashMap<String, Value>;

pub(crate) mod voice;

#[derive(Default, Clone, serde::Serialize, serde::Deserialize)]
pub(crate) struct GatewayStores {
    pub recent_reactions: Vec<String>,
    pub profiles: crate::profile_store::ProfileStore,
    pub guild_positions: Entities,
    pub guild_folders: Entities,
    pub guild_notifications: Entities,
    pub channel_notifications: Entities,
    #[serde(skip)]
    pub channel_notification_pending: HashSet<String>,
    pub pending_applications: HashMap<String, u64>,
    #[serde(skip)]
    pub member_timeouts: HashMap<String, MemberTimeout>,
    pub onboarding: Entities,
    pub onboarding_details: HashMap<String, crate::rest::onboarding::OnboardingData>,
    pub guild_fuel: Entities,
    #[serde(skip)]
    pub sidebar_fuel_requested: HashSet<String>,
    pub soundboard: HashMap<String, Entities>,
    #[serde(skip)]
    pub voice_states: HashMap<String, Entities>,
    #[serde(skip)]
    pub voice_order: HashMap<String,Vec<String>>,
    #[serde(skip)]
    pub voice_revision: u64,
    #[serde(skip)]
    voice_history: voice::History,
    pub server_profiles: Entities,
    pub presence: Entities,
    pub users: Entities,
    pub incoming_requests: Entities,
    pub outgoing_requests: Entities,
    pub blocked_users: Entities,
    pub friendship_revision: Option<String>,
    pub reads: HashMap<String, ChannelRead>,
    pub unread_guilds: Entities,
    #[serde(default)]
    pub fuel_attention: bool,
    pub changelog: Option<Value>,
    pub subscription: Option<Value>,
    /// Guild emoji: guild_id → (emoji_id → emoji data). Mirrors `useGuildEmojisStore`.
    pub guild_emojis: HashMap<String, Entities>,
    #[serde(skip)]
    pub stale_emojis: HashSet<String>,
    #[serde(skip)]
    pub emoji_requests: HashSet<String>,
    /// Guild roles: guild_id → (role_id → role data). Mirrors `useGuildRolesStore`.
    pub guild_roles: HashMap<String, Entities>,
    /// User permissions per guild: guild_id → {bits, is_owner, is_owner_perm}.
    /// Mirrors `permissionsStore`. Populated from API on guild select.
    #[serde(skip)]
    pub permissions: Entities,
    /// First unread message marker per channel: channel_id → message_id.
    /// Mirrors `newMessageMarkerStore`. Set on channel open with unread messages.
    pub new_message_markers: HashMap<String, String>,
    /// Active voice session for the current user. `None` = not in voice.
    /// Mirrors `voiceStore`.
    #[serde(skip)]
    pub voice_session: Option<Value>,
    /// Username display styles (Nexus): user_id → style_id string (None = no style).
    /// Mirrors `nameStyleStore`. Populated from API on demand.
    pub name_styles: HashMap<i64, Option<String>>,
    /// Extended guild details beyond GuildSummary: guild_id → full guild object.
    /// Mirrors `guildDetailsStore`. Populated from GET /guilds/:id on guild page open.
    pub guild_details: Entities,
    /// Forum thread lists: channel_id → (thread_id → thread data).
    /// Mirrors `forumStore`. Updated by forum_thread_* gateway events.
    pub forum_threads: HashMap<String, Entities>,
    #[serde(skip)]
    pub sidebar_forum_subscriptions: HashMap<String, crate::home::Fetch<Vec<crate::rest::forum::SubscribedForumThread>>>,
    /// Moderation state for the current user (sanctions, appeals).
    /// Mirrors `moderationStore`.
    #[serde(skip)]
    pub moderation: Option<Value>,
    /// Bookmarks (saved messages). Mirrors `inboxStore`.
    pub bookmarks: Vec<Value>,
    /// Discovery cache: last-fetched categories and guild pages.
    /// Mirrors `discoveryStore`. Populated from API on discovery page open.
    /// Events without a screen yet (calls, friend counters, forum settings, invites…): see `gw_events.rs`.
    pub extra: crate::gw_events::EventState,
}

#[derive(Clone)]
pub(crate) struct MemberTimeout {
    pub until: u64,
    pub reason: Option<String>,
}

#[derive(Default, Clone, serde::Serialize, serde::Deserialize)]
pub(crate) struct ChannelRead {
    pub guild_id: Option<String>,
    pub last_read: Option<String>,
    pub unread: u64,
    pub mentions: u64,
}

impl GatewayStores {
    pub fn snapshot(&mut self, data: &Value) {
        if let Some(guilds) = data["guilds"].as_array() {
            let active: HashSet<_> = guilds.iter().filter_map(|row| id(&row["id"])).collect();
            self.pending_applications.retain(|guild, _| active.contains(guild));
            self.member_timeouts.clear();
            self.onboarding.retain(|guild, _| active.contains(guild));
            self.onboarding_details.retain(|guild, _| active.contains(guild));
            self.guild_fuel.retain(|guild, _| active.contains(guild));
            if !self.voice_states.is_empty() {
                self.voice_revision += 1;
            }
            self.voice_states.clear();
            self.voice_order.clear();
            self.server_profiles.retain(|guild, _| active.contains(guild));
            self.soundboard.retain(|guild, _| active.contains(guild));
            self.guild_notifications.retain(|guild, _| active.contains(guild));
            self.guild_positions.retain(|guild, _| active.contains(guild));
            self.unread_guilds.retain(|guild, _| active.contains(guild));
            self.guild_emojis.retain(|guild, _| active.contains(guild));
            self.stale_emojis.retain(|guild| active.contains(guild));
            self.guild_roles.retain(|guild, _| active.contains(guild));
            self.permissions.retain(|guild, _| active.contains(guild));
            self.guild_details.retain(|guild, _| active.contains(guild));
            for row in guilds {
                let Some(guild) = id(&row["id"]) else {
                    continue;
                };
                if let Some(count) = uint(&row["pending_application_count"]) {
                    self.pending_applications.insert(guild.clone(), count);
                }
                self.set_timeout(&guild, row);
                if row["emojis"].as_array().is_some_and(|list| list.iter().all(|emoji| id(&emoji["id"]).is_some())) {
                    replace(self.guild_emojis.entry(guild.clone()).or_default(), &row["emojis"], "id");
                    self.stale_emojis.remove(&guild);
                    self.emoji_requests.remove(&guild);
                }
                // READY uses roles for the user's assignments and guild_roles for the full catalog.
                let catalog = row.get("guild_roles").filter(|v| v.is_array()).unwrap_or(&row["roles"]);
                if catalog.as_array().is_some_and(|list| list.iter().all(|role| role.get("id").is_some())) {
                    replace(self.guild_roles.entry(guild.clone()).or_default(), catalog, "id");
                }
                if row["onboarding"].is_object() && self.onboarding.get(&guild) != Some(&row["onboarding"]) {
                    self.onboarding.insert(guild.clone(), row["onboarding"].clone());
                } else if row.get("onboarding").is_some_and(Value::is_null) {
                    self.onboarding.remove(&guild);
                }
                if row.get("boost_tier").is_some() || row.get("fuel_level").is_some() {
                    self.update_fuel(&guild, row);
                }
                self.seed_voice(&guild, &row["voice_states"]);
            }
            if let Some(data) = data.as_object() {
                for (key, users) in data {
                    if let Some(guild) = key.strip_prefix("voice_states:") {
                        if active.contains(guild) && !self.voice_states.contains_key(guild) {
                            self.seed_voice(guild, users);
                        }
                    }
                }
            }
        }
        replace(&mut self.guild_positions, &data["user_guild_settings"], "guild_id");
        replace(&mut self.guild_folders, &data["guild_folders"], "id");
        replace(
            &mut self.guild_notifications,
            &data["notification_settings"],
            "guild_id",
        );
        replace(
            &mut self.channel_notifications,
            &data["channel_notification_overrides"],
            "channel_id",
        );
        if data["friendship"].is_object() {
            let friendship = &data["friendship"];
            replace(&mut self.incoming_requests, &friendship["pending_incoming"], "id");
            replace(&mut self.outgoing_requests, &friendship["pending_outgoing"], "id");
            self.friendship_revision = id(&friendship["revision"]);
            for row in rows(&friendship["friends"]) {
                self.update_user(row);
            }
        }
        replace(&mut self.blocked_users, &data["blocked_users"], "id");
        for channel in rows(&data["private_channels"]) {
            for user in rows(&channel["recipients"]) {
                self.update_user(user);
            }
        }
        if let Some(pending) = data["fuel_attention"].as_bool() {
            self.fuel_attention = pending;
        }
        if data["changelog"].is_object() {
            self.changelog = Some(data["changelog"].clone());
        }
        if let Some(subscription) = data.get("subscription").or_else(|| data["user"].get("subscription")) {
            self.subscription = subscription.is_object().then(|| subscription.clone());
        }
    }

    pub fn set_read(&mut self, channel: &str, data: &Value) -> bool {
        let read = self.reads.entry(channel.to_owned()).or_default();
        let marker = id(&data["last_read_message_id"]).or_else(|| id(&data["message_id"]));
        if let (Some(next), Some(previous)) = (marker.as_deref(), read.last_read.as_deref()) {
            if let (Ok(next), Ok(previous)) = (next.parse::<u64>(), previous.parse::<u64>()) {
                if next < previous {
                    return false;
                }
            }
        }
        if let Some(guild) = id(&data["guild_id"]) {
            read.guild_id = (guild != "0").then_some(guild);
        }
        if let Some(marker) = marker {
            read.last_read = Some(marker);
        }
        if let Some(count) = uint(&data["unread_count"]) {
            read.unread = count;
        } else if let Some(unread) = data["has_unread"].as_bool() {
            read.unread = if unread { read.unread.max(1) } else { 0 };
        }
        if let Some(count) = uint(&data["mention_count"]) {
            read.mentions = count;
        } else if data["has_unread"] == false || data["unread_count"] == 0 {
            read.mentions = 0;
        }
        true
    }

    pub fn set_presence(&mut self, user: &str, data: &Value) -> bool {
        let outer = data;
        let mut normalized = data
            .get("presence")
            .filter(|value| value.is_object())
            .unwrap_or(data)
            .clone();
        for key in [
            "customStatus",
            "custom_status",
            "activities",
            "userId",
            "user_id",
            "mobile_online",
            "epoch",
        ] {
            if let Some(value) = outer.get(key) {
                normalized[key] = value.clone();
            }
        }
        let data = &normalized;
        let old = self.presence.get(user);
        let previous = old.and_then(|row| uint(&row["epoch"])).unwrap_or_default();
        if uint(&data["epoch"]).unwrap_or_default() < previous {
            return false;
        }
        merge_entry(&mut self.presence, user, data);
        if let Some(status) = data["state"].as_str() {
            if let Some(row) = self.presence.get_mut(user) {
                row["status"] = json!(status);
            }
        }
        if let Some(row) = self.presence.get_mut(user) {
            if let Some(custom) = data.get("customStatus").or_else(|| data.get("custom_status")) {
                row["custom_status"] = custom.clone();
                row.as_object_mut().unwrap().remove("customStatus");
            }
            let offline = matches!(row["status"].as_str(), Some("offline" | "invisible"));
            // Missing fields are partial updates. Only an explicit clear or offline state
            // ends a known activity.
            if offline {
                row["activities"] = json!([]);
                row["mobile_online"] = json!(false);
            }
        }
        true
    }

    pub fn update_user(&mut self, data: &Value) {
        let Some(user) = id(&data["id"]).or_else(|| id(&data["user_id"])) else {
            return;
        };
        merge_entry(&mut self.users, &user, data);
        if data["presence"].is_object() {
            self.set_presence(&user, data);
        } else if let Some(status) = data["presence_status"].as_str() {
            self.set_presence(&user, &json!({"status": status}));
        }
    }

    // ---- New-message markers ----

    /// Records the first unread message for `channel` when navigating into it.
    /// Only stores the marker if no marker is already set for this channel.
    pub fn mark_new_messages(&mut self, channel: &str, first_unread_id: &str) {
        self.new_message_markers
            .insert(channel.to_owned(), first_unread_id.to_owned());
    }

    /// Clears the new-message marker after the user has seen the channel.
    pub fn clear_new_message_marker(&mut self, channel: &str) {
        self.new_message_markers.remove(channel);
    }

    // ---- Name styles ----

    /// Caches a user's display style id (or `None` = no style) from the API response.
    pub fn set_name_style(&mut self, user_id: i64, style: Option<String>) {
        self.name_styles.insert(user_id, style);
    }

    /// Returns `None` when not cached yet (call the API); `Some(None)` = user has no style.
    pub fn name_style(&self, user_id: i64) -> Option<Option<&str>> {
        self.name_styles.get(&user_id).map(|opt| opt.as_deref())
    }

    // ---- Bookmarks ----

    pub fn add_bookmark(&mut self, item: Value) {
        let id_val = id(&item["message_id"]).or_else(|| id(&item["id"]));
        if let Some(mid) = id_val {
            if !self.bookmarks.iter().any(|b| id(&b["message_id"]).or_else(|| id(&b["id"])).as_deref() == Some(mid.as_str())) {
                self.bookmarks.insert(0, item);
            }
        }
    }


    pub fn remove_guild(&mut self, guild: &str) {
        self.guild_positions.remove(guild);
        self.guild_notifications.remove(guild);
        self.pending_applications.remove(guild);
        self.member_timeouts.remove(guild);
        self.onboarding.remove(guild);
        self.onboarding_details.remove(guild);
        self.guild_fuel.remove(guild);
        self.soundboard.remove(guild);
        self.voice_states.remove(guild);
        self.voice_order.remove(guild);
        self.server_profiles.remove(guild);
        self.unread_guilds.remove(guild);
        self.guild_emojis.remove(guild);
        self.stale_emojis.remove(guild);
        self.emoji_requests.remove(guild);
        self.guild_roles.remove(guild);
        self.permissions.remove(guild);
        self.guild_details.remove(guild);
        self.forum_threads.retain(|_, threads| {
            // Forum threads belong to channels, which belong to guilds. The gw_stores
            // does not have a channel→guild map, so we use the guild field inside thread data.
            threads.values().next().and_then(|t| crate::wire::id(&t["guild_id"])).as_deref() != Some(guild)
        });
        self.reads.retain(|channel, row| {
            let keep = row.guild_id.as_deref() != Some(guild);
            if !keep {
                self.channel_notifications.remove(channel);
            }
            keep
        });
    }


    fn set_timeout(&mut self, guild: &str, data: &Value) {
        if let Some(until) = data.get("timeout_until") {
            let expires = uint(until).or_else(|| {
                let parsed = chrono::DateTime::parse_from_rfc3339(until.as_str()?).ok()?;
                u64::try_from(parsed.timestamp()).ok()
            });
            if let Some(mut until) = expires.filter(|n| *n > 0) {
                if until > 9_999_999_999 {
                    until /= 1000;
                }
                let reason = data["timeout_reason"].as_str().map(str::to_owned);
                self.member_timeouts
                    .insert(guild.to_owned(), MemberTimeout { until, reason });
            } else {
                self.member_timeouts.remove(guild);
            }
        }
    }

    fn update_fuel(&mut self, guild: &str, data: &Value) {
        let entry = self.guild_fuel.entry(guild.to_owned()).or_insert_with(|| json!({}));
        for (from, to) in [
            ("boost_tier", "boost_tier"),
            ("new_tier", "boost_tier"),
            ("fuel_level", "fuel_level"),
            ("guild_xp", "guild_xp"),
            ("guild_level", "guild_level"),
            ("boosters_count", "boosters_count"),
        ] {
            if let Some(value) = data.get(from) {
                entry[to] = value.clone();
            }
        }
    }

    pub fn dispatch(&mut self, kind: &str, data: &Value, me: Option<&str>) {
        let guild = id(&data["guild_id"]);
        let user = id(&data["user_id"]);
        match kind {
            "READY_PRESENCES" => {
                for row in rows(&data["users"]) {
                    if let Some(user) = id(&row["id"]) {
                        self.update_user(row);
                        self.set_presence(&user, row);
                    }
                }
            }
            "READY_VOICE_STATES" => {
                for row in rows(&data["guilds"]) {
                    if let Some(guild) = id(&row["id"]) {
                        self.seed_voice(&guild, &row["voice_states"]);
                    }
                }
            }
            "guild_application_created"
            | "guild_application_count_changed"
            | "guild_application_approved"
            | "guild_application_rejected" => {
                if let Some((guild, count)) = guild.zip(uint(&data["pending_total"])) {
                    self.pending_applications.insert(guild, count);
                }
            }
            "guild_notification_settings_updated" => {
                if let Some(guild) = guild {
                    merge_entry(&mut self.guild_notifications, &guild, &data["settings"]);
                }
            }
            "guild_unread_update" => {
                if let Some(guild) = guild {
                    merge_entry(&mut self.unread_guilds, &guild, data);
                }
                // the per-channel counts ride along
                for channel in data["channels"].as_array().into_iter().flatten() {
                    if let Some(channel_id) = id(&channel["channel_id"]) {
                        self.set_read(&channel_id, channel);
                    }
                }
            }
            "guild_fuel_update" | "guild_boost_tier_change" => {
                if let Some(guild) = guild {
                    self.update_fuel(&guild, data);
                }
            }
            "voice_user_left" | "voice_user_moved" | "voice_user_joined" | "voice_state_update" | "VOICE_STATE_UPDATE" | "voice_track_update" | "voice_app_update" => {
                if let Some((guild, user)) = guild.zip(user) {
                    let local_confirmation = kind == "VOICE_STATE_UPDATE" && me == Some(user.as_str());
                    self.voice_event(kind, data, guild, user, local_confirmation);
                }
            }
            "member_update" | "member_updated" | "guild_member_updated" => {
                if let Some((guild, user)) = guild.zip(user) {
                    let patch = &data["changes"];
                    if patch["server_profile"].is_object() {
                        if let Ok(id) = user.parse() {
                            self.profiles.member_profile_changed(id, &guild, &patch["server_profile"]);
                        }
                    }
                    if me == Some(user.as_str()) {
                        self.set_timeout(&guild, patch);
                        merge_entry(&mut self.server_profiles, &guild, &patch["server_profile"]);
                    }
                }
            }
            "onboarding_member_updated" | "channel_prefs_updated" => {
                if let Some(guild) = guild {
                    let patch = &data["data"];
                    let summary = self.onboarding.get(&guild);
                    let old_revision = summary.and_then(|row| uint(&row["revision"]));
                    if old_revision
                        .zip(uint(&patch["revision"]))
                        .is_some_and(|(old, new)| old > new)
                    {
                        return;
                    }
                    if kind == "onboarding_member_updated" || summary.is_none_or(|row| row["enabled"] != true) {
                        merge_entry(&mut self.onboarding, &guild, patch);
                    }
                }
            }
            "guild_soundboard_sound_create" | "guild_soundboard_sound_update" => {
                if let Some((guild, sound)) = guild.zip(id(&data["sound"]["id"])) {
                    merge_entry(self.soundboard.entry(guild).or_default(), &sound, &data["sound"]);
                }
            }
            "guild_soundboard_sound_delete" => {
                if let Some((guild, sound)) = guild.zip(id(&data["sound_id"])) {
                    if let Some(sounds) = self.soundboard.get_mut(&guild) {
                        sounds.remove(&sound);
                    }
                }
            }
            "friend_request_sent" => {
                if let Some((me, peer)) = me.zip(id(&data["peer"]["id"])) {
                    let requests = if id(&data["from_user_id"]).as_deref() == Some(me) {
                        &mut self.outgoing_requests
                    } else if id(&data["to_user_id"]).as_deref() == Some(me) {
                        &mut self.incoming_requests
                    } else {
                        return;
                    };
                    let mut row = data["peer"].clone();
                    row["request_id"] = data["request_id"].clone();
                    requests.insert(peer, row);
                }
            }
            "friend_request_cancelled" | "friend_request_responded" => {
                if let Some(peer) = id(&data["peer"]["id"]) {
                    self.incoming_requests.remove(&peer);
                    self.outgoing_requests.remove(&peer);
                }
            }
            "user_blocked" | "user_unblocked" if user.as_deref().is_some() && user.as_deref() == me => {
                if let Some(peer) = id(&data["blocked_user_id"]) {
                    if kind == "user_unblocked" {
                        self.blocked_users.remove(&peer);
                    } else {
                        self.blocked_users.insert(peer.clone(), json!({
                            "id": peer, "username": data["blocked_username"], "display_name": data["blocked_display_name"]
                        }));
                    }
                }
            }
            "user_updated" if data["deleted"] == true => self.dispatch("user_deleted", data, me),
            "user_updated" => {
                if let Some(user) = user.or_else(|| id(&data["userId"])).or_else(|| id(&data["id"])) {
                    let patch = data.get("changes").filter(|row| row.is_object()).unwrap_or(data);
                    let previous = self.presence.get(&user).and_then(|row| row.get("custom_status"))
                        .or_else(|| self.users.get(&user).and_then(|row| row.get("custom_status")));
                    let custom = crate::profile_store::custom_status_patch(patch, previous);
                    merge_entry(&mut self.users, &user, patch);
                    if let Some(custom) = custom {
                        if let Some(row) = self.users.get_mut(&user).and_then(Value::as_object_mut) {
                            row.remove("custom_status_text");
                            row.remove("custom_status_emoji");
                            row.remove("customStatus");
                            row.insert("custom_status".into(), custom.clone());
                        }
                        if let Some(row) = self.presence.get_mut(&user) {
                            row["custom_status"] = custom;
                        }
                    }
                }
            }
            "user_deleted" => {
                if let Some(user) = user.or_else(|| id(&data["userId"])).or_else(|| id(&data["id"])) {
                    self.users.remove(&user);
                    if let Ok(id) = user.parse() { self.profiles.remove(id); }
                    self.presence.remove(&user);
                    self.incoming_requests.remove(&user);
                    self.outgoing_requests.remove(&user);
                    self.blocked_users.remove(&user);
                }
            }
            // ---- Guild emojis (mirrors useGuildEmojisStore) ----
            "guild_emoji_create" | "guild_emoji_update" => {
                if let Some((guild, emoji_id)) = guild.zip(
                    id(&data["emoji"]["id"]).or_else(|| id(&data["id"]))
                ) {
                    let emoji_data = if data["emoji"].is_object() { &data["emoji"] } else { data };
                    self.emoji_requests.remove(&guild);
                    merge_entry(self.guild_emojis.entry(guild).or_default(), &emoji_id, emoji_data);
                }
            }
            "guild_emoji_delete" => {
                if let (Some(guild), Some(emoji_id)) = (
                    guild,
                    id(&data["emoji_id"]).or_else(|| id(&data["emoji"]["id"])).or_else(|| id(&data["id"])),
                ) {
                    self.emoji_requests.remove(&guild);
                    if let Some(emojis) = self.guild_emojis.get_mut(&guild) {
                        emojis.remove(&emoji_id);
                    }
                }
            }
            // ---- Guild roles (mirrors useGuildRolesStore) ----
            "role_create" | "role_created" | "role_update" | "role_updated" => {
                if let Some((guild, role_id)) = guild.zip(
                    id(&data["role"]["id"]).or_else(|| id(&data["role_id"]))
                ) {
                    let roles = self.guild_roles.entry(guild).or_default();
                    let role_data = if data["role"].is_object() { &data["role"] } else { data };
                    merge_entry(roles, &role_id, role_data);
                    // `role_updated` carries the changed fields under `changes` and the new `position`
                    if data["changes"].is_object() {
                        merge_entry(roles, &role_id, &data["changes"]);
                        if let Some(position) = data.get("position").filter(|position| position.is_number()) {
                            merge_entry(roles, &role_id, &json!({ "position": position }));
                        }
                    }
                    if let Some(row) = roles.get_mut(&role_id) {
                        row["id"] = json!(role_id);
                    }
                }
            }
            "role_delete" | "role_deleted" => {
                if let (Some(guild), Some(role_id)) = (
                    guild,
                    id(&data["role_id"]).or_else(|| id(&data["role"]["id"])),
                ) {
                    if let Some(roles) = self.guild_roles.get_mut(&guild) {
                        roles.remove(&role_id);
                    }
                }
            }
            // ---- Channel notification overrides ----
            "channel_notification_override_updated" => {
                if let Some(channel) = id(&data["channel_id"]) {
                    merge_entry(&mut self.channel_notifications, &channel, data);
                }
            }
            // ---- Guild member count ----
            "guild_member_count_update" => {
                if let Some(guild) = guild {
                    merge_entry(&mut self.unread_guilds, &guild, data);
                }
            }
            // ---- Forum threads ----
            "forum_thread_created" | "forum_thread_updated" => {
                if let Some((channel, thread)) = id(&data["channel_id"]).zip(id(&data["thread_id"]).or_else(|| id(&data["id"]))) {
                    let tdata = if data["thread"].is_object() { &data["thread"] } else { data };
                    merge_entry(self.forum_threads.entry(channel).or_default(), &thread, tdata);
                }
            }
            "forum_post_created" | "forum_post_updated" => {
                if let Some((channel, post)) = id(&data["channel_id"]).zip(id(&data["post_id"]).or_else(|| id(&data["id"]))) {
                    merge_entry(self.forum_threads.entry(channel).or_default(), &post, data);
                }
            }
            "forum_post_deleted" => {
                if let (Some(channel), Some(post)) = (id(&data["channel_id"]), id(&data["post_id"]).or_else(|| id(&data["id"]))) {
                    if let Some(posts) = self.forum_threads.get_mut(&channel) {
                        posts.remove(&post);
                    }
                }
            }
            "forum_thread_deleted" => {
                if let (Some(channel), Some(thread)) = (id(&data["channel_id"]), id(&data["thread_id"]).or_else(|| id(&data["id"]))) {
                    if let Some(threads) = self.forum_threads.get_mut(&channel) {
                        threads.remove(&thread);
                    }
                }
            }
            // ---- Moderation (current user's sanctions) ----
            "moderation_updated" => {
                if data.is_object() {
                    self.moderation = Some(data.clone());
                }
            }
            // ---- Voice session (current user) ----
            "voice_channel_joined" => {
                self.voice_session = Some(data.clone());
            }
            "voice_channel_left" => {
                self.voice_session = None;
            }
            // ---- Guild details ----
            "guild_updated" => {
                if let Some(guild) = guild {
                    // the gateway sends the changed fields under `changes`
                    merge_entry(&mut self.guild_details, &guild, crate::guild_update::fields(data));
                }
            }
            _ => self.dispatch_extra(kind, data, me),
        }
    }
}

fn indexed(data: &Value, key: &str) -> Entities {
    rows(data)
        .iter()
        .filter_map(|row| Some((id(&row[key])?, row.clone())))
        .collect()
}

pub(crate) fn replace(map: &mut Entities, data: &Value, key: &str) {
    let Some(rows) = data.as_array() else { return };
    if map.is_empty() {
        *map = indexed(data, key);
        return;
    }
    let mut incoming: HashMap<_, _> = rows.iter()
        .filter_map(|row| Some((id(&row[key])?, row))).collect();
    map.retain(|id, value| {
        let Some(row) = incoming.remove(id) else { return false };
        if value != row { *value = row.clone(); }
        true
    });
    for (id, row) in incoming {
        map.insert(id, row.clone());
    }
}

fn merge_entry(map: &mut Entities, key: &str, data: &Value) {
    if data.is_object() {
        merge(map.entry(key.to_owned()).or_insert_with(|| json!({})), data);
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn custom_status_profile_updates_replace_stale_presence_and_keep_partial_fields() {
        use serde_json::json;
        let mut store = super::GatewayStores::default();
        assert!(store.set_presence("771", &json!({
            "epoch": 5, "state": "online", "customStatus": {"text": "old", "emoji": "👋"}
        })));
        store.dispatch("user_updated", &json!({
            "userId": "771", "changes": {"custom_status_text": "new"}
        }), None);
        assert_eq!(store.presence["771"]["custom_status"], json!({"text": "new", "emoji": "👋"}));
        store.dispatch("user_updated", &json!({
            "userId": "771", "changes": {"custom_status_emoji": null}
        }), None);
        assert_eq!(store.users["771"]["custom_status"], json!({"text": "new", "emoji": null}));
        store.dispatch("user_updated", &json!({
            "userId": "771", "changes": {"custom_status_text": null, "custom_status_emoji": null}
        }), None);
        assert!(store.presence["771"]["custom_status"].is_null());
        assert!(store.users["771"]["custom_status"].is_null());
        assert!(!store.set_presence("771", &json!({"epoch": 4, "customStatus": {"text": "stale"}})));
        assert!(store.presence["771"]["custom_status"].is_null());

        store.dispatch("user_updated", &json!({
            "userId": "772", "changes": {"custom_status_text": "old", "custom_status_emoji": null}
        }), None);
        store.dispatch("user_updated", &json!({
            "userId": "772", "changes": {"custom_status": {"text": "new", "emoji": "💚"}}
        }), None);
        assert_eq!(
            crate::profile_store::custom_status_patch(&store.users["772"], None),
            Some(json!({"text": "new", "emoji": "💚"}))
        );
    }

    #[test]
    fn voice_order_and_partial_media_updates_match_react() {
        let mut store=super::GatewayStores::default();
        store.snapshot(&serde_json::json!({"guilds":[{"id":"8","voice_states":[{"user_id":"3","channel_id":"c","is_video_enabled":false},{"user_id":"1","channel_id":"c"}]}]}));
        assert_eq!(store.voice_order["8"],vec!["3","1"]);
        store.dispatch("voice_state_update",&serde_json::json!({"guild_id":"8","user_id":"3","is_video_enabled":true,"is_streaming":true}),None);
        assert_eq!(store.voice_states["8"]["3"]["channel_id"],"c");
        assert_eq!(store.voice_states["8"]["3"]["is_video_enabled"],true);
        assert_eq!(store.voice_states["8"]["3"]["is_streaming"],true);
        assert_eq!(store.voice_order["8"],vec!["3","1"]);
        store.dispatch("voice_user_joined",&serde_json::json!({"guild_id":"8","user_id":"9","channel_id":"c"}),None);
        assert_eq!(store.voice_order["8"],vec!["3","1","9"]);
        store.dispatch("voice_user_left",&serde_json::json!({"guild_id":"8","user_id":"3"}),None);
        assert_eq!(store.voice_order["8"],vec!["1","9"]);
    }
    use super::*;

    #[test]
    fn presence_status_activity_and_clears_share_one_accepted_state() {
        let mut store = GatewayStores::default();
        store.update_user(&json!({
            "id":"771", "presence":{"status":"online","epoch":10,
                "activities":[{"type":0,"name":"Game"}]},
            "custom_status":{"text":"hello","emoji":"👋"}
        }));
        assert_eq!(store.presence["771"]["custom_status"]["text"], "hello");
        assert_eq!(store.presence["771"]["activities"][0]["name"], "Game");
        assert!(store.set_presence(
            "771",
            &json!({
                "userId":"771","state":"online","epoch":11,"customStatus":null,"activities":[]
            })
        ));
        assert!(store.presence["771"]["custom_status"].is_null());
        assert_eq!(store.presence["771"]["activities"], json!([]));
        assert!(!store.set_presence(
            "771",
            &json!({
                "status":"online","epoch":9,"customStatus":{"text":"stale"},
                "activities":[{"type":0,"name":"Old"}]
            })
        ));
        assert!(!store.set_presence("771", &json!({"status":"offline"})));
        assert!(store.presence["771"]["custom_status"].is_null());
        store.set_presence(
            "771",
            &json!({
                "userId":"771","state":"invisible","epoch":12,"activities":[{"type":0,"name":"Hidden"}]
            }),
        );
        assert_eq!(store.presence["771"]["activities"], json!([]));
    }

    #[test]
    fn account_snapshot_and_live_changes_follow_the_same_store() {
        let mut store = GatewayStores::default();
        store.snapshot(&json!({
            "guilds": [{
                "id": "8", "pending_application_count": "2", "timeout_until": "1910000000",
                "onboarding": {"enabled": true, "revision": 3},
                "boost_tier": 1, "voice_states": [{"user_id": "771", "channel_id": "9"}]
            }],
            "user_guild_settings": [{"guild_id": "8", "position": "a1"}],
            "channel_notification_overrides": [{"channel_id": "9", "muted": true}],
            "friendship": {"pending_incoming": [{"id": 771, "request_id": "40"}]}
        }));
        assert_eq!(store.guild_positions["8"]["position"], "a1");
        assert_eq!(store.pending_applications["8"], 2);
        assert_eq!(store.member_timeouts["8"].until, 1_910_000_000);
        assert_eq!(store.voice_states["8"]["771"]["channel_id"], "9");
        assert!(store.incoming_requests.contains_key("771"));

        store.dispatch(
            "guild_application_approved",
            &json!({"guild_id":"8","pending_total":1}),
            Some("770"),
        );
        store.dispatch(
            "member_update",
            &json!({"guild_id":"8","user_id":"770","changes":{"timeout_until":null}}),
            Some("770"),
        );
        store.dispatch(
            "voice_state_update",
            &json!({"guild_id":"8","user_id":"771","channel_id":null}),
            Some("770"),
        );
        store.dispatch("friend_request_cancelled", &json!({"peer":{"id":771}}), Some("770"));
        assert_eq!(store.pending_applications["8"], 1);
        assert!(!store.member_timeouts.contains_key("8"));
        assert!(store.voice_states["8"].is_empty());
        assert!(store.incoming_requests.is_empty());

        assert!(store.set_read(
            "9",
            &json!({"guild_id":"8","last_read_message_id":"12","unread_count":"0"})
        ));
        assert!(!store.set_read("9", &json!({"last_read_message_id":"11","unread_count":4})));
        assert_eq!(store.reads["9"].unread, 0);
        store.remove_guild("8");
        assert!(!store.reads.contains_key("9"));
        assert!(!store.channel_notifications.contains_key("9"));
        assert!(!store.guild_fuel.contains_key("8"));
    }
}
