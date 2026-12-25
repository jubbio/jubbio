//! Account-scoped profile resources shared by the modal, DM panel and user popover.
//! Empty responses are cached too. In-flight sections are deduplicated independently.
use crate::rest::{badge::UserBadge, connections::UserConnection, friends::MutualFriendItem, guilds::MutualGuildItem};
use std::{
    collections::HashMap,
    time::{Duration, Instant},
};

/// Fill absent fields without discarding rich metadata already held by another source.
pub(crate) fn fill_identity(person: &mut crate::app_api::DMParticipant, fallback: &crate::app_api::DMParticipant) {
    if person.username.is_empty() {
        person.username = fallback.username.clone();
    }
    if person.display_name.is_empty() {
        person.display_name = fallback.display_name.clone();
    }
    macro_rules! fill { ($($field:ident),*) => { $(if person.$field.is_none() { person.$field = fallback.$field.clone(); })* }; }
    fill!(
        avatar_url,
        banner_url,
        profile_theme,
        bio,
        pronouns,
        is_bot,
        application_id,
        muted_until,
        last_read_message_id,
        allow_direct_messages,
        is_blocked,
        is_blocked_by,
        is_blocked_by_me,
        is_blocking_me,
        presence,
        custom_status
    );
}

pub(crate) fn has_status_text(status: Option<&serde_json::Value>) -> bool {
    status.and_then(|value| value["text"].as_str()).is_some_and(|text| !text.is_empty())
}

/// Absence preserves the previous status. An explicit null clears it.
pub(crate) fn custom_status_patch(
    row: &serde_json::Value,
    previous: Option<&serde_json::Value>,
) -> Option<serde_json::Value> {
    use serde_json::{json, Value};
    let text = row.get("custom_status_text");
    let emoji = row.get("custom_status_emoji");
    if text.is_some() || emoji.is_some() {
        let text = text.or_else(|| previous.and_then(|value| value.get("text")));
        if text.is_some_and(Value::is_null) {
            return Some(Value::Null);
        }
        let emoji = emoji.or_else(|| previous.and_then(|value| value.get("emoji")));
        return Some(json!({ "text": text.and_then(Value::as_str).unwrap_or_default(), "emoji": emoji }));
    }
    row.get("custom_status").or_else(|| row.get("customStatus")).cloned()
}

/// Explicit nulls from a partial socket update clear a field; absent fields preserve it.
pub(crate) fn overlay_identity(person: &mut crate::app_api::DMParticipant, user: &serde_json::Value) {
    for (key, target) in [
        ("username", &mut person.username),
        ("display_name", &mut person.display_name),
    ] {
        if let Some(value) = user.get(key).and_then(|value| value.as_str()) {
            *target = value.to_owned();
        }
    }
    for (key, target) in [
        ("avatar_url", &mut person.avatar_url),
        ("banner_url", &mut person.banner_url),
        ("bio", &mut person.bio),
        ("pronouns", &mut person.pronouns),
        ("profile_theme", &mut person.profile_theme),
        ("allow_direct_messages", &mut person.allow_direct_messages),
    ] {
        if let Some(value) = user.get(key) {
            if value.is_null() || value.is_string() {
                *target = value.as_str().map(str::to_owned);
            }
        }
    }
    for (key, target) in [
        ("is_bot", &mut person.is_bot),
        ("is_blocked", &mut person.is_blocked),
        ("is_blocked_by", &mut person.is_blocked_by),
        ("is_blocked_by_me", &mut person.is_blocked_by_me),
        ("is_blocking_me", &mut person.is_blocking_me),
    ] {
        if let Some(value) = user.get(key).and_then(|value| value.as_bool()) {
            *target = Some(value);
        }
    }
    if let Some(value) = user.get("application_id") {
        person.application_id = crate::wire::id(value);
    }
    if let Some(value) = custom_status_patch(user, person.custom_status.as_ref()) {
        person.custom_status = (!value.is_null()).then_some(value);
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(crate) enum Section {
    Badges,
    Friends,
    Guilds,
    Connections,
    Note,
    MemberDetails(String),
    Bot(Option<String>),
}

pub(crate) enum Update {
    Badges(Vec<UserBadge>),
    Friends(Vec<MutualFriendItem>, i64),
    Guilds(Vec<MutualGuildItem>, i64),
    Connections(Vec<UserConnection>),
    Note(Option<String>),
    MemberDetail(String, Box<crate::rest::guilds::GuildMemberDetail>),
    Bot(Option<String>, BotProfile),
}

#[derive(serde::Deserialize)]
pub(crate) struct BotProfile {
    pub commands: Vec<crate::rest::developer::SlashCommand>,
    pub guild_id: Option<String>,
    pub client_id: Option<String>,
    #[serde(default)]
    pub install_guild_ids: Vec<String>,
}

#[derive(Default, Clone, serde::Serialize, serde::Deserialize)]
pub(crate) struct Profile {
    pub badges: Option<Vec<UserBadge>>,
    pub friends: Option<(Vec<MutualFriendItem>, i64)>,
    pub guilds: Option<(Vec<MutualGuildItem>, i64)>,
    pub connections: Option<Vec<UserConnection>>,
    pub note: Option<Option<String>>,
    pub note_revision: u64,
    pub dates: HashMap<String, (Option<String>, Option<String>)>,
    pub member_details: HashMap<String, serde_json::Value>,
    pub group_member_details: HashMap<String, serde_json::Value>,
    // Viewer-specific installation rights must never be restored from disk.
    #[serde(skip)]
    pub bots: HashMap<Option<String>, std::sync::Arc<BotProfile>>,
}

#[derive(Default, Clone, serde::Serialize, serde::Deserialize)]
pub(crate) struct ProfileStore {
    pub users: HashMap<i64, Profile>,
    #[serde(skip)]
    pub deleted_bots: std::collections::HashSet<i64>,
    #[serde(skip)]
    pending: HashMap<(i64, Section), u64>,
    #[serde(skip)]
    updated: HashMap<(i64, Section), Instant>,
    revision: u64,
}

impl ProfileStore {
    pub(crate) fn bot_deleted(&mut self, user: i64) {
        self.deleted_bots.insert(user);
        self.pending.retain(|(id, section), _| *id != user || !matches!(section, Section::Bot(_)));
        self.updated.retain(|(id, section), _| *id != user || !matches!(section, Section::Bot(_)));
        if let Some(profile) = self.users.get_mut(&user) {
            profile.bots.clear();
        }
    }

    pub fn cancel_pending(&mut self) {
        self.pending.clear();
    }

    pub(crate) fn invalidate_bot_installs(&mut self) {
        self.pending.retain(|(_, s), _| !matches!(s, Section::Bot(_)));
        self.updated.retain(|(_, s), _| !matches!(s, Section::Bot(_)));
        for profile in self.users.values_mut() {
            profile.bots.clear();
        }
    }
    pub fn invalidate_member(&mut self, user: i64, guild: &str) {
        let key = (user, Section::MemberDetails(guild.to_owned()));
        self.pending.remove(&key);
        self.updated.remove(&key);
        if let Some(profile) = self.users.get_mut(&user) {
            profile.member_details.remove(guild);
        }
    }

    /// Expire the fetch while keeping the new, guild-scoped value visible on an open card.
    pub fn member_profile_changed(&mut self, user: i64, guild: &str, patch: &serde_json::Value) {
        self.invalidate_member(user, guild);
        let Some(profile) = self.users.get_mut(&user) else { return };
        let Some(value) = patch.get("pronouns") else { return };
        // A reset broadcasts the effective account value with the override bit cleared.
        let overridden = patch["flags"].as_u64().unwrap_or_default() & (1 << 5) != 0;
        let mut detail = serde_json::json!({ "pronouns": value });
        if overridden {
            detail["server_profile"] = serde_json::json!({ "pronouns": value });
        }
        profile.member_details.insert(guild.to_owned(), detail);
    }

    pub fn invalidate_relations(&mut self) {
        self.updated
            .retain(|(_, section), _| !matches!(section, Section::Friends | Section::Guilds));
        self.pending
            .retain(|(_, section), _| !matches!(section, Section::Friends | Section::Guilds));
    }

    pub fn remove(&mut self, user: i64) {
        self.users.remove(&user);
        self.pending.retain(|(id, _), _| *id != user);
        self.updated.retain(|(id, _), _| *id != user);
    }
    pub fn loading(&self, user: i64, section: &Section) -> bool {
        self.pending.contains_key(&(user, section.clone()))
    }

    pub fn reserve(&mut self, user: i64, section: Section) -> Option<u64> {
        if matches!(&section, Section::Bot(_)) && self.deleted_bots.contains(&user) {
            return None;
        }
        let ttl = if matches!(&section, Section::Bot(_)) { 15 } else { 300 };
        let key = (user, section);
        if self.pending.contains_key(&key)
            || self
                .updated
                .get(&key)
                .is_some_and(|time| time.elapsed() < Duration::from_secs(ttl))
        {
            return None;
        }
        self.revision = self.revision.wrapping_add(1);
        self.pending.insert(key, self.revision);
        Some(self.revision)
    }

    pub fn finish(&mut self, user: i64, section: Section, revision: u64, update: Option<Update>) {
        let key = (user, section);
        if self.pending.get(&key) != Some(&revision) {
            return;
        }
        self.pending.remove(&key);
        if let Section::Bot(scope) = &key.1 {
            if let Some(profile) = self.users.get_mut(&user) {
                profile.bots.remove(scope);
            }
        }
        let Some(update) = update else {
            return;
        };
        self.updated.insert(key, Instant::now());
        let profile = self.users.entry(user).or_default();
        match update {
            Update::Badges(rows) => profile.badges = Some(rows),
            Update::Friends(rows, count) => {
                let count = count.max(rows.len() as i64);
                profile.friends = Some((rows, count));
            }
            Update::Guilds(rows, count) => profile.guilds = Some((rows, count)),
            Update::Connections(rows) => profile.connections = Some(rows),
            Update::Bot(scope, profile_data) => {
                profile.bots.insert(scope, std::sync::Arc::new(profile_data));
            }
            Update::Note(note) => {
                profile.note = Some(note);
                profile.note_revision = revision;
            }
            Update::MemberDetail(guild, detail) => {
                if let Ok(identity) = serde_json::to_value(detail.as_ref()) {
                    profile.member_details.insert(guild.clone(), identity);
                }
                profile.dates.insert(guild, (detail.guild_joined_at, detail.account_created_at));
            }
        }
    }

    pub fn save_note(&mut self, user: i64, note: Option<String>) {
        self.revision = self.revision.wrapping_add(1);
        let key = (user, Section::Note);
        self.pending.remove(&key); // a pre-save GET must not overwrite a successful write
        self.updated.insert(key, Instant::now());
        let profile = self.users.entry(user).or_default();
        profile.note = Some(note);
        profile.note_revision = self.revision;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app_api::DMParticipant;
    use serde_json::json;

    #[test]
    fn missing_fields_fall_back_to_the_dm_but_explicit_clears_are_preserved() {
        let mut person = DMParticipant { user_id: 77, bio: Some(String::new()), ..Default::default() };
        let dm = DMParticipant { user_id: 77, username: "peer".into(), profile_theme: Some("red|blue".into()),
            bio: Some("old bio".into()), is_bot: Some(true), ..Default::default() };
        fill_identity(&mut person, &dm);
        assert_eq!(person.username, "peer");
        assert_eq!(person.bio.as_deref(), Some(""));
        assert_eq!(person.profile_theme.as_deref(), Some("red|blue"));
        assert_eq!(person.is_bot, Some(true));
    }

    #[test]
    fn partial_socket_updates_keep_missing_fields_and_honour_nulls() {
        let mut person = DMParticipant { user_id: 77, bio: Some("old".into()), pronouns: Some("o".into()), profile_theme: Some("theme".into()), ..Default::default() };
        overlay_identity(&mut person, &json!({"display_name":"New name"}));
        assert_eq!(person.bio.as_deref(), Some("old"));
        assert_eq!(person.pronouns.as_deref(), Some("o"));
        overlay_identity(&mut person, &json!({"pronouns":"they/them"}));
        assert_eq!(person.pronouns.as_deref(), Some("they/them"));
        overlay_identity(&mut person, &json!({"bio":"new", "profile_theme":null, "pronouns":null}));
        assert!(person.pronouns.is_none());
        assert_eq!(person.bio.as_deref(), Some("new"));
        assert!(person.profile_theme.is_none());
    }

    #[test]
    fn pronouns_updates_are_scoped_and_reset_allows_new_account_values() {
        let mut store = ProfileStore::default();
        store.users.entry(7).or_default().member_details.insert("b".into(), json!({"pronouns":"other"}));
        store.member_profile_changed(7, "a", &json!({"flags":32, "pronouns":"they/them"}));
        assert_eq!(store.users[&7].member_details["a"]["server_profile"]["pronouns"], "they/them");
        assert_eq!(store.users[&7].member_details["b"]["pronouns"], "other");
        store.member_profile_changed(7, "a", &json!({"flags":0, "pronouns":"o"}));
        assert!(store.users[&7].member_details["a"].get("server_profile").is_none());
        assert_eq!(store.users[&7].member_details["a"]["pronouns"], "o");
        assert!(store.reserve(7, Section::MemberDetails("a".into())).is_some());
    }

    #[test]
    fn empty_results_are_known_and_pending_requests_are_shared() {
        let mut store = ProfileStore::default();
        let request = store.reserve(77, Section::Badges).unwrap();
        assert!(store.reserve(77, Section::Badges).is_none());
        assert!(store.reserve(77, Section::Friends).is_some());
        store.finish(77, Section::Badges, request, Some(Update::Badges(Vec::new())));
        assert!(store.users[&77].badges.as_ref().unwrap().is_empty());
        assert!(store.reserve(77, Section::Badges).is_none());
        assert!(store.reserve(78, Section::Badges).is_some());
    }

    #[test]
    fn reconnect_cancels_pending_work_without_accepting_its_late_response() {
        let mut store = ProfileStore::default();
        let old = store.reserve(77, Section::Badges).unwrap();
        store.cancel_pending();
        let new = store.reserve(77, Section::Badges).unwrap();
        store.finish(77, Section::Badges, old, Some(Update::Badges(Vec::new())));
        assert!(!store.users.contains_key(&77));
        assert!(store.loading(77, &Section::Badges));
        store.finish(77, Section::Badges, new, Some(Update::Badges(Vec::new())));
        assert!(store.users[&77].badges.is_some());
    }

    #[test]
    fn an_old_note_read_cannot_undo_a_successful_write() {
        let mut store = ProfileStore::default();
        let old = store.reserve(77, Section::Note).unwrap();
        store.save_note(77, Some("saved note".into()));
        store.finish(77, Section::Note, old, Some(Update::Note(Some("old note".into()))));
        assert_eq!(store.users[&77].note.as_ref().unwrap().as_deref(), Some("saved note"));
    }

    #[test]
    fn failed_requests_can_retry_without_losing_cached_data() {
        let mut store = ProfileStore::default();
        let first = store.reserve(77, Section::Badges).unwrap();
        store.finish(77, Section::Badges, first, None);
        let retry = store.reserve(77, Section::Badges).unwrap();
        store.finish(77, Section::Badges, retry, Some(Update::Badges(Vec::new())));
        store.updated.insert((77, Section::Badges), Instant::now() - Duration::from_secs(301));
        let refresh = store.reserve(77, Section::Badges).unwrap();
        store.finish(77, Section::Badges, refresh, None);
        assert!(store.users[&77].badges.is_some());
    }
}
