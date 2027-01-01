//! When a guild's channel list may touch REST. The socket is the source; REST only confirms it.
//! Rules of `hooks/channels/useChannels.ts`, `useGuildAccessSync.ts`, `accessRefreshQueue.ts`,
//! `services/guildAccessState.ts` and `utils/accessChanges.ts`:
//! - entering a guild: no data fetches; stale data or data older than 5 minutes refreshes silently;
//! - access events mark the guild stale and refresh it right away only while it is open;
//! - bursts collapse into one request, and changes during a request run it once more.
use crate::app_api::ChannelCategory;
use serde_json::Value;
use std::collections::{HashMap, HashSet};
use std::time::{Duration, Instant};

pub const ENTER_MAX_AGE: Duration = Duration::from_secs(5 * 60);
pub const REFRESH_DELAY: Duration = Duration::from_millis(400);

const ACCESS_FIELDS: [&str; 12] = [
    "permissions", "effective_permissions", "permission_overwrites", "allow_permissions",
    "deny_permissions", "is_private", "category_id", "parent_id", "roles", "role_ids", "owner_id",
    "is_owner",
];
const ACCESS_EVENTS: [&str; 17] = [
    "role_created", "role_updated", "role_deleted", "member_role_changed", "member_update",
    "permission_created", "permission_updated", "permission_deleted", "category_permission_updated",
    "channel_created", "channel_updated", "channel_deleted", "category_created", "category_updated",
    "category_deleted", "ownership_transferred", "guild_ownership_transferred",
];
const COSMETIC_CAPABLE: [&str; 4] = ["channel_updated", "category_updated", "role_updated", "member_update"];

/// Unknown payloads still need validation; explicitly cosmetic changes do not.
pub fn has_access_changes(data: &Value) -> bool {
    if data.is_null() || data["permission_updated"] == true || !data["has_access"].is_null() {
        return true;
    }
    match &data["changes"] {
        Value::Object(changes) => changes.keys().any(|key| ACCESS_FIELDS.contains(&key.as_str())),
        Value::Array(changes) => changes.iter().filter_map(Value::as_str).any(|key| ACCESS_FIELDS.contains(&key)),
        _ => true,
    }
}

#[derive(Debug, PartialEq, Eq)]
pub struct AccessHint {
    pub guild: String,
    /// The open guild confirms with the server now. Others wait for the next entry.
    pub revalidate: bool,
}

pub fn access_hint(kind: &str, data: &Value, me: Option<&str>) -> Option<AccessHint> {
    if !ACCESS_EVENTS.contains(&kind) {
        return None;
    }
    let text = |value: &Value| value.as_str().map(str::to_owned).or_else(|| value.as_i64().map(|id| id.to_string()));
    let guild = text(&data["guild_id"])?;
    if matches!(kind, "member_role_changed" | "member_update") {
        if let (Some(user), Some(me)) = (text(&data["user_id"]), me) {
            if user != me {
                return None;
            }
        }
    }
    let access = has_access_changes(data);
    if matches!(kind, "member_update" | "role_updated") && !access {
        return None;
    }
    Some(AccessHint { guild, revalidate: access || !COSMETIC_CAPABLE.contains(&kind) })
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Trigger {
    Enter,
    Event { revalidate: bool },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Fetch {
    None,
    /// Keep showing the current list.
    Silent,
    /// Nothing to show yet.
    Blocking,
}

#[derive(Default)]
pub struct GuildChannels {
    lists: HashMap<String, Vec<ChannelCategory>>,
    fetched: HashMap<String, Instant>,
    stale: HashSet<String>,
    // Cosmetic staleness does not hide previews. After an access change
    // only a successful list refresh or READY may confirm the old masks.
    history_unconfirmed: HashSet<String>,
    snapshot_at: Option<Instant>,
    snapshot_epoch: u64,
    revisions: HashMap<String, u64>,
    busy: HashSet<String>,
    dirty: HashSet<String>,
}

impl GuildChannels {
    pub(crate) fn history_loading(&self, guild: &str) -> bool {
        self.busy.contains(guild) || self.history_unconfirmed.contains(guild)
    }

    pub(crate) fn hold_history(&mut self, guild: &str) {
        self.history_unconfirmed.insert(guild.to_owned());
    }

    /// A full READY replaces everything known so far.
    pub fn snapshot_received(&mut self, now: Instant) {
        self.lists.clear();
        self.revisions.clear();
        self.fetched.clear();
        self.stale.clear();
        self.history_unconfirmed.clear();
        self.busy.clear();
        self.dirty.clear();
        self.snapshot_at = Some(now);
        self.snapshot_epoch = self.snapshot_epoch.wrapping_add(1);
    }

    pub fn snapshot_epoch(&self) -> u64 {
        self.snapshot_epoch
    }

    pub fn mark_stale(&mut self, guild: &str) {
        let revision = self.revisions.entry(guild.to_owned()).or_default();
        *revision = revision.wrapping_add(1);
        self.stale.insert(guild.to_owned());
    }

    /// A REST result cannot replace a newer READY or channel access update.
    pub(crate) fn room_revision(&self, guild: &str) -> (u64, u64) {
        (self.snapshot_epoch, self.revisions.get(guild).copied().unwrap_or_default())
    }

    pub fn list(&self, guild: &str) -> Option<&Vec<ChannelCategory>> {
        self.lists.get(guild)
    }

    pub(crate) fn forget(&mut self, guild: &str) {
        self.mark_stale(guild);
        self.lists.remove(guild);
        self.fetched.remove(guild);
        self.stale.remove(guild);
        self.history_unconfirmed.remove(guild);
        self.busy.remove(guild);
        self.dirty.remove(guild);
    }

    pub fn plan(&self, guild: &str, known: bool, trigger: Trigger, now: Instant) -> Fetch {
        if !known {
            return Fetch::Blocking;
        }
        let needed = match trigger {
            Trigger::Event { revalidate } => revalidate,
            Trigger::Enter => {
                let stamp = self.fetched.get(guild).copied().or(self.snapshot_at);
                self.stale.contains(guild) || stamp.is_none_or(|stamp| now.duration_since(stamp) > ENTER_MAX_AGE)
            }
        };
        if needed {
            Fetch::Silent
        } else {
            Fetch::None
        }
    }

    /// False when a request is already scheduled or running; it then runs once more at the end.
    pub fn begin(&mut self, guild: &str) -> bool {
        let free = self.busy.insert(guild.to_owned());
        if !free {
            self.dirty.insert(guild.to_owned());
        }
        free
    }

    /// Stores the result. Returns true when changes arrived meanwhile and it must run again.
    pub fn finish(&mut self, guild: &str, list: Option<Vec<ChannelCategory>>, now: Instant) -> bool {
        self.busy.remove(guild);
        let again = self.dirty.remove(guild);
        if let Some(list) = list {
            self.lists.insert(guild.to_owned(), list);
            self.fetched.insert(guild.to_owned(), now);
            if !again {
                self.stale.remove(guild);
                self.history_unconfirmed.remove(guild);
            }
        }
        again
    }

    /// Cosmetic `channel_updated`: the server list follows without a request.
    pub fn set_permissions(&mut self, guild: &str, channel: &str, mask: u64) {
        let rows = self.lists.get_mut(guild).into_iter().flatten().flat_map(|group| &mut group.channels);
        for row in rows.filter(|row| row.id == channel) {
            row.effective_permissions = Some(mask);
        }
    }

    pub fn apply_update(&mut self, guild: &str, channel: &str, patch: &Value) {
        let rows = self.lists.get_mut(guild).into_iter().flatten().flat_map(|group| &mut group.channels);
        for row in rows.filter(|row| row.id == channel) {
            if let Some(kind @ ("text" | "announcement")) = patch["type"].as_str() {
                row.channel_type = kind.to_owned();
            }
            if let Some(restricted) = patch.get("is_nsfw").or_else(|| patch.get("nsfw")).and_then(Value::as_bool) {
                row.is_nsfw = restricted;
            }
            if let Some(name) = patch["name"].as_str() {
                row.name = name.to_owned();
            }
            if patch.get("topic").is_some() {
                row.topic = patch["topic"].as_str().map(str::to_owned);
            }
            if let Some(avatar) = patch.get("avatar_url") {
                row.avatar_url = avatar.as_str().filter(|url| !url.is_empty()).map(str::to_owned);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn ready(now: Instant) -> GuildChannels {
        let mut sync = GuildChannels::default();
        sync.snapshot_received(now);
        sync
    }

    #[test]
    fn entering_a_fresh_guild_uses_the_socket_data_only() {
        let now = Instant::now();
        let sync = ready(now);
        assert_eq!(sync.plan("1", true, Trigger::Enter, now + Duration::from_secs(60)), Fetch::None);
    }

    #[test]
    fn entering_after_five_minutes_or_when_stale_refreshes_silently() {
        let now = Instant::now();
        let mut sync = ready(now);
        let later = now + ENTER_MAX_AGE + Duration::from_secs(1);
        assert_eq!(sync.plan("1", true, Trigger::Enter, later), Fetch::Silent);
        sync.mark_stale("1");
        assert_eq!(sync.plan("1", true, Trigger::Enter, now), Fetch::Silent);
    }

    #[test]
    fn a_guild_without_data_must_fetch() {
        let now = Instant::now();
        assert_eq!(ready(now).plan("1", false, Trigger::Enter, now), Fetch::Blocking);
    }

    #[test]
    fn a_fetch_restarts_the_five_minute_window_and_clears_stale() {
        let now = Instant::now();
        let mut sync = ready(now);
        sync.mark_stale("1");
        assert!(sync.begin("1"));
        let later = now + ENTER_MAX_AGE * 2;
        assert!(!sync.finish("1", Some(Vec::new()), later));
        assert_eq!(sync.plan("1", true, Trigger::Enter, later), Fetch::None);
    }

    #[test]
    fn events_only_fetch_when_they_can_change_access() {
        let now = Instant::now();
        let sync = ready(now);
        assert_eq!(sync.plan("1", true, Trigger::Event { revalidate: false }, now), Fetch::None);
        assert_eq!(sync.plan("1", true, Trigger::Event { revalidate: true }, now), Fetch::Silent);
    }

    #[test]
    fn requests_during_a_request_collapse_into_one_rerun() {
        let now = Instant::now();
        let mut sync = ready(now);
        assert!(sync.begin("1"));
        assert!(!sync.begin("1"));
        assert!(!sync.begin("1"));
        assert!(sync.finish("1", Some(Vec::new()), now));
        assert!(sync.begin("1"));
        assert!(!sync.finish("1", None, now));
    }

    #[test]
    fn hints_follow_the_web_filters() {
        let me = Some("7");
        let hint = |kind: &str, data: Value| access_hint(kind, &data, me);
        assert_eq!(hint("message_created", json!({"guild_id":"1"})), None);
        assert_eq!(hint("channel_created", json!({})), None);
        assert_eq!(
            hint("channel_created", json!({"guild_id":"1"})),
            Some(AccessHint { guild: "1".into(), revalidate: true })
        );
        // A rename stays stale for the next entry but sends no request now.
        assert_eq!(
            hint("channel_updated", json!({"guild_id":"1","changes":{"name":"x"}})),
            Some(AccessHint { guild: "1".into(), revalidate: false })
        );
        assert_eq!(
            hint("channel_updated", json!({"guild_id":"1","changes":{"parent_id":"2"}})),
            Some(AccessHint { guild: "1".into(), revalidate: true })
        );
        assert_eq!(hint("role_updated", json!({"guild_id":"1","changes":{"color":1}})), None);
        assert_eq!(hint("member_role_changed", json!({"guild_id":"1","user_id":"8"})), None);
        assert!(hint("member_role_changed", json!({"guild_id":"1","user_id":7})).is_some());
    }

    #[test]
    fn announcement_conversion_updates_cached_kind_and_numeric_stage() {
        let now = Instant::now();
        let mut sync = ready(now);
        let list: Vec<ChannelCategory> = serde_json::from_value(json!([
            {"category_id":"0","channels":[{"id":"5","type":5},{"id":"13","type":13}]}
        ])).unwrap();
        assert_eq!(list[0].channels[0].channel_type, "announcement");
        assert_eq!(list[0].channels[1].channel_type, "stage");
        sync.finish("1", Some(list), now);
        for kind in ["text", "announcement"] {
            sync.apply_update("1", "5", &json!({"type":kind}));
            assert_eq!(sync.list("1").unwrap()[0].channels[0].channel_type,kind);
        }
    }

    #[test]
    fn cosmetic_updates_reach_the_server_list() {
        let now = Instant::now();
        let mut sync = ready(now);
        let list: Vec<ChannelCategory> =
            serde_json::from_value(json!([{"category_id":"0","channels":[{"id":"5","name":"eski"}]}])).unwrap();
        sync.begin("1");
        sync.finish("1", Some(list), now);
        sync.apply_update("1", "5", &json!({"name":"yeni","topic":"konu"}));
        let row = &sync.list("1").unwrap()[0].channels[0];
        assert_eq!((row.name.as_str(), row.topic.as_deref()), ("yeni", Some("konu")));
    }
}
