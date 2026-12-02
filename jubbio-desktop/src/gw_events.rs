//! Account state for the gateway events that have no screen yet (calls, friend counters and notes, forum settings,
//! voice room health, invites, bots and applications, subscription gifts, client version…). Each event lands in a
//! store field exactly as the backend sends it, so the day a screen is wired to it nothing has to be parsed again.
//! The payload shapes are the ones in `backend_events_corpus.json`.
use crate::gw_stores::GatewayStores;
use crate::wire::{id, merge, uint};
use serde_json::{json, Value};
use std::collections::{HashMap, HashSet};

type Entities = HashMap<String, Value>;

/// How many rows of a log-like list are kept.
const KEEP: usize = 100;

#[derive(Default)]
pub(crate) struct EventState {
    /// DM / group calls by call id: `state` is ringing, joining, active, declined, ended or missed.
    pub calls: Entities,
    pub pending_requests_count: Option<u64>,
    pub sent_requests_count: Option<u64>,
    /// friend id → the note (`None` after it was deleted).
    pub friend_notes: HashMap<String, Option<String>>,
    pub friend_favorites: HashSet<String>,
    /// voice channel id → room state (`open`, `closed`).
    pub voice_rooms: Entities,
    /// The server moved *me* to another voice channel: target channel and the new LiveKit credentials.
    pub voice_move: Option<Value>,
    pub forum_notifications: Vec<Value>,
    pub forum_settings: Entities,
    pub forum_tags: Entities,
    pub gifts: Vec<Value>,
    /// platform → `{min, latest, url, msg}` of the last `client_version_updated`.
    pub client_version: Entities,
    pub changelog_version: Option<u64>,
    /// Bot / application changes of the accounts I own: `{name, data}`.
    pub developer_events: Vec<Value>,
    /// guild id → invite id → invite.
    pub guild_invites: HashMap<String, Entities>,
    /// Guilds whose row must be (re)loaded: created, restored or joined by an application.
    pub guild_refresh: HashSet<String>,
    /// Guilds whose member list changed (join, leave, removal, role or profile change).
    pub members_dirty: HashSet<String>,
    /// `user_moderation` of my own account.
    pub account_moderation: Option<Value>,
}

fn push_capped(list: &mut Vec<Value>, value: Value) {
    list.push(value);
    if list.len() > KEEP {
        list.remove(0);
    }
}

fn merge_entry(map: &mut Entities, key: &str, data: &Value) {
    if data.is_object() {
        merge(map.entry(key.to_owned()).or_insert_with(|| json!({})), data);
    }
}

impl GatewayStores {
    /// The events nothing else in `dispatch` claims.
    pub(crate) fn dispatch_extra(&mut self, kind: &str, data: &Value, me: Option<&str>) {
        let guild = id(&data["guild_id"]);
        let user = id(&data["user_id"]);
        match kind {
            // ---- read state ----
            "channel_unread_update" | "read_state_updated" | "read_state_update" => {
                if let Some(channel) = id(&data["channel_id"]) {
                    self.set_read(&channel, data);
                }
            }
            "presence_batch_update" => {
                for update in data["updates"].as_array().into_iter().flatten() {
                    if let Some(user) = id(&update["userId"]).or_else(|| id(&update["user_id"])) {
                        self.set_presence(&user, update);
                    }
                }
            }
            // ---- account ----
            "user_moderation" => self.extra.account_moderation = Some(data.clone()),
            "subscription_updated" => {
                let row = self.subscription.get_or_insert_with(|| json!({}));
                for key in ["status", "eventType"] {
                    if let Some(value) = data.get(key) {
                        row[key] = value.clone();
                    }
                }
            }
            "subscription_gift_received" | "subscription_gift_delivered" => {
                push_capped(&mut self.extra.gifts, json!({"kind": kind, "data": data}));
                // the gift also changes my subscription
                let row = self.subscription.get_or_insert_with(|| json!({}));
                if let Some(status) = data.get("status") {
                    row["status"] = status.clone();
                }
            }
            "client_version_updated" => {
                let platform = data["platform"].as_str().unwrap_or("").to_owned();
                self.extra.client_version.insert(platform, data.clone());
            }
            "changelog_updated" => self.extra.changelog_version = uint(&data["current_version"]),
            "bot_created" | "bot_updated" | "bot_deleted" | "bot_deactivated" | "application_created"
            | "application_updated" | "application_deleted" | "application_deactivated"
            | "application_bot_settings_updated" | "guild_join" | "guild_leave" => {
                push_capped(&mut self.extra.developer_events, json!({"name": kind, "data": data}));
                if kind == "guild_join" {
                    self.extra.guild_refresh.extend(guild);
                }
            }
            // ---- friends ----
            "pending_count_updated" => self.extra.pending_requests_count = uint(&data["pending_requests_count"]),
            "sent_count_updated" => self.extra.sent_requests_count = uint(&data["sent_requests_count"]),
            "friend_note_updated" => {
                if let Some(friend) = id(&data["friend_id"]) {
                    let removed = matches!(data["action"].as_str(), Some("deleted" | "removed"));
                    let note = (!removed).then(|| data["note"].as_str().map(str::to_owned)).flatten();
                    self.extra.friend_notes.insert(friend, note);
                }
            }
            "friend_favorite_updated" => {
                if let Some(friend) = id(&data["friend_id"]) {
                    if data["is_favorite"] == true {
                        self.extra.friend_favorites.insert(friend);
                    } else {
                        self.extra.friend_favorites.remove(&friend);
                    }
                }
            }
            "friend_removed" => {
                // either side of the row can be me
                for friend in [id(&data["friend_id"]), id(&data["user_id"])].into_iter().flatten() {
                    if Some(friend.as_str()) != me {
                        self.extra.friend_notes.remove(&friend);
                        self.extra.friend_favorites.remove(&friend);
                    }
                }
            }
            // ---- calls ----
            "call_incoming" | "call_accepted" | "call_participant_joined" | "call_user_joining" | "call_declined"
            | "call_ended" | "call_missed" | "call_user_left" | "call_user_joined" => {
                let Some(call) = id(&data["call_id"]) else { return };
                let state = match kind {
                    "call_incoming" => "ringing",
                    "call_user_joining" => "joining",
                    "call_accepted" | "call_participant_joined" | "call_user_joined" => "active",
                    "call_declined" => "declined",
                    "call_ended" => "ended",
                    "call_missed" => "missed",
                    _ => data["status"].as_str().unwrap_or("active"),
                };
                merge_entry(&mut self.extra.calls, &call, data);
                if let Some(row) = self.extra.calls.get_mut(&call) {
                    row["state"] = json!(state);
                    if matches!(kind, "call_participant_joined" | "call_user_joined" | "call_accepted") {
                        if let Some(joined) = user.clone() {
                            let list = row["joined"].as_array().cloned().unwrap_or_default();
                            if !list.iter().any(|value| id(value).as_deref() == Some(joined.as_str())) {
                                let mut list = list;
                                list.push(json!(joined));
                                row["joined"] = Value::Array(list);
                            }
                        }
                    }
                    if kind == "call_user_left" {
                        if let Some(left) = id(&data["left_user_id"]).or(user) {
                            if let Some(list) = row["joined"].as_array_mut() {
                                list.retain(|value| id(value).as_deref() != Some(left.as_str()));
                            }
                        }
                    }
                }
            }
            // ---- voice ----
            "voice_user_muted" | "voice_user_unmuted" | "voice_user_deafened" | "voice_user_undeafened" => {
                if let Some((guild, user)) = guild.zip(user) {
                    let field = if kind.contains("deaf") { "self_deaf" } else { "self_mute" };
                    let on = matches!(kind, "voice_user_muted" | "voice_user_deafened");
                    if let Some(row) = self.voice_states.get_mut(&guild).and_then(|voices| voices.get_mut(&user)) {
                        row[field] = json!(on);
                    }
                }
            }
            "voice_quality_changed" | "voice_connection_lost" | "voice_connection_restored" | "voice_volume_changed" => {
                if let Some((guild, user)) = guild.zip(user) {
                    if let Some(row) = self.voice_states.get_mut(&guild).and_then(|voices| voices.get_mut(&user)) {
                        match kind {
                            "voice_quality_changed" => row["quality"] = data["quality"].clone(),
                            "voice_volume_changed" => row["volume"] = data["volume"].clone(),
                            "voice_connection_lost" => row["connection"] = json!("lost"),
                            _ => row["connection"] = json!("connected"),
                        }
                    }
                }
            }
            "voice_room_created" => {
                if let Some(channel) = id(&data["channel_id"]) {
                    merge_entry(&mut self.extra.voice_rooms, &channel, data);
                    if let Some(row) = self.extra.voice_rooms.get_mut(&channel) {
                        row["open"] = json!(true);
                    }
                }
            }
            "voice_room_deleted" | "voice_room_closed" => {
                if let Some(channel) = id(&data["channel_id"]) {
                    self.extra.voice_rooms.remove(&channel);
                    // nobody is in a closed room any more
                    if let Some(guild) = guild {
                        if let Some(voices) = self.voice_states.get_mut(&guild) {
                            let gone: Vec<String> = voices
                                .iter()
                                .filter(|(_, row)| id(&row["channel_id"]).as_deref() == Some(channel.as_str()))
                                .map(|(user, _)| user.clone())
                                .collect();
                            for user in &gone {
                                voices.remove(user);
                            }
                            if let Some(order) = self.voice_order.get_mut(&guild) {
                                order.retain(|user| !gone.contains(user));
                            }
                        }
                    }
                }
            }
            "voice_user_moved_self" => self.extra.voice_move = Some(data.clone()),
            // ---- forum ----
            "forum_post_voted" | "forum_post_reply_count" => {
                if let Some((channel, post)) = id(&data["channel_id"]).zip(id(&data["post_id"])) {
                    merge_entry(self.forum_threads.entry(channel).or_default(), &post, data);
                }
            }
            "forum_subscriber_notification" => push_capped(&mut self.extra.forum_notifications, data.clone()),
            "forum_settings_updated" => {
                if let Some(channel) = id(&data["channel_id"]) {
                    merge_entry(&mut self.extra.forum_settings, &channel, &data["changes"]);
                }
            }
            "forum_tags_updated" => {
                if let Some(channel) = id(&data["channel_id"]) {
                    self.extra.forum_tags.insert(channel, data["tags"].clone());
                }
            }
            // ---- guilds ----
            "guild_created" | "guild_restored" => {
                if let Some(guild) = id(&data["guild"]["id"]).or(guild) {
                    if kind == "guild_restored" {
                        merge_entry(&mut self.guild_details, &guild, &data["guild"]);
                    }
                    self.extra.guild_refresh.insert(guild);
                }
            }
            "guild_ownership_transferred" | "ownership_transferred" => {
                if let Some(guild) = guild {
                    if let Some(owner) = id(&data["new_owner_id"]) {
                        merge_entry(&mut self.guild_details, &guild, &json!({"owner_id": owner}));
                    }
                }
            }
            "avatar_uploaded" | "avatar_deleted" | "banner_uploaded" | "banner_deleted" => {
                if let Some(guild) = guild {
                    let field = if kind.starts_with("avatar") { "avatar_url" } else { "banner_url" };
                    let url = if kind.ends_with("uploaded") { data["file_url"].clone() } else { Value::Null };
                    merge_entry(&mut self.guild_details, &guild, &json!({ field: url }));
                }
            }
            "invite_created" | "invite_updated" => {
                if let Some((guild, invite)) = guild.zip(id(&data["invite"]["id"])) {
                    merge_entry(self.extra.guild_invites.entry(guild).or_default(), &invite, &data["invite"]);
                }
            }
            "invite_used" | "invite_deleted" => {
                if let Some((guild, invite)) = guild.zip(id(&data["invite_id"])) {
                    let invites = self.extra.guild_invites.entry(guild).or_default();
                    if kind == "invite_deleted" {
                        invites.remove(&invite);
                    } else if let Some(row) = invites.get_mut(&invite) {
                        row["uses"] = json!(uint(&row["uses"]).unwrap_or(0) + 1);
                    }
                }
            }
            "member_joined" | "member_left" | "member_removed" | "member_update" | "member_role_changed" => {
                if let Some(guild) = guild {
                    self.extra.members_dirty.insert(guild);
                }
            }
            _ => {}
        }
    }

    /// Every field the events above can change, as one comparable text (tests only).
    #[cfg(test)]
    pub(crate) fn fingerprint(&self) -> String {
        let reads: serde_json::Map<String, Value> = self
            .reads
            .iter()
            .map(|(channel, read)| (channel.clone(), json!([read.guild_id, read.last_read, read.unread, read.mentions])))
            .collect();
        let extra = &self.extra;
        let sorted = |set: &HashSet<String>| {
            let mut list: Vec<&String> = set.iter().collect();
            list.sort();
            json!(list)
        };
        json!({
            "presence": self.presence, "users": self.users, "voice_states": self.voice_states, "voice_order": self.voice_order,
            "incoming": self.incoming_requests, "outgoing": self.outgoing_requests, "blocked": self.blocked_users,
            "reads": reads, "unread_guilds": self.unread_guilds, "guild_details": self.guild_details,
            "guild_roles": self.guild_roles, "guild_emojis": self.guild_emojis, "forum_threads": self.forum_threads,
            "subscription": self.subscription, "moderation": self.moderation, "voice_session": self.voice_session,
            "calls": extra.calls, "pending": extra.pending_requests_count, "sent": extra.sent_requests_count,
            "notes": extra.friend_notes, "favorites": sorted(&extra.friend_favorites), "voice_rooms": extra.voice_rooms,
            "voice_move": extra.voice_move, "forum_notifications": extra.forum_notifications,
            "forum_settings": extra.forum_settings, "forum_tags": extra.forum_tags, "gifts": extra.gifts,
            "client_version": extra.client_version, "changelog": extra.changelog_version,
            "developer": extra.developer_events, "invites": extra.guild_invites, "refresh": sorted(&extra.guild_refresh),
            "members_dirty": sorted(&extra.members_dirty), "account_moderation": extra.account_moderation,
        })
        .to_string()
    }
}
