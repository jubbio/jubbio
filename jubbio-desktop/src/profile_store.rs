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
    status.is_some_and(|v| crate::profile_suggestions::has_status(
        v["text"].as_str().unwrap_or_default(), v["emoji"].as_str().unwrap_or_default()))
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
        if text.is_some_and(Value::is_null) && !emoji.and_then(Value::as_str).is_some_and(|e| !e.trim().is_empty()) {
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
    pub install_application_id: Option<String>,
    #[serde(default)]
    pub install_guild_ids: Vec<String>,
}

#[derive(Default, Clone, serde::Serialize, serde::Deserialize)]
pub(crate) struct Profile {
    pub badges: Option<Vec<UserBadge>>,
    // Failed background lookups must not be retried every time a row is drawn.
    #[serde(skip)]
    badge_failure: Option<Instant>,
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
    pub(crate) pending_role_changes: std::collections::HashSet<(i64, String, String)>,
    #[serde(skip)]
    updated: HashMap<(i64, Section), Instant>,
    revision: u64,
}

// Auth's reserved verification badge. A matching icon, name or developer
// badge does not identify a verified bot.
const VERIFIED_BOT_ID: i64 = 2_147_483_646;
const BADGE_TTL: Duration = Duration::from_secs(300);

impl Profile {
    pub(crate) fn display_badges(&self) -> Option<Vec<UserBadge>> {
        self.badges.as_ref().map(|rows| {
            rows.iter().filter(|badge| badge.id != VERIFIED_BOT_ID).cloned().collect()
        })
    }
}

impl ProfileStore {
    /// Gallery only: the same path a live badge answer takes.
    #[cfg(debug_assertions)]
    pub(crate) fn bench_verified_bot(&mut self, user: i64) {
        if let Some(request) = self.reserve(user, Section::Badges) {
            let rows = vec![UserBadge { id: VERIFIED_BOT_ID, ..Default::default() }];
            self.finish(user, Section::Badges, request, Some(Update::Badges(rows)));
        }
    }

    pub(crate) fn verified_bot(&self, user: i64) -> bool {
        // Disk snapshots are not proof of current verification.
        !self.deleted_bots.contains(&user)
            && self.updated.contains_key(&(user, Section::Badges))
            && self.users.get(&user).is_some_and(|profile| {
                profile.badge_failure.is_none()
                    && profile.badges.iter().flatten().any(|badge| badge.id == VERIFIED_BOT_ID)
            })
    }

    pub(crate) fn needs_bot_badges(&self, user: i64) -> bool {
        user > 0
            && !self.deleted_bots.contains(&user)
            && !self.loading(user, &Section::Badges)
            && !self.updated.get(&(user, Section::Badges)).is_some_and(|at| at.elapsed() < BADGE_TTL)
            && !self.users.get(&user).and_then(|profile| profile.badge_failure)
                .is_some_and(|at| at.elapsed() < Duration::from_secs(30))
    }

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
        self.pending_role_changes.clear();
    }

    pub(crate) fn invalidate_bot_installs(&mut self) {
        self.pending.retain(|(_, s), _| !matches!(s, Section::Bot(_)));
        self.updated.retain(|(_, s), _| !matches!(s, Section::Bot(_)));
        for profile in self.users.values_mut() {
            profile.bots.clear();
        }
    }

    /// A sidebar mismatch bypasses the TTL but can reuse a GET already in progress.
    pub(crate) fn recheck_member(&mut self, user: i64, guild: &str) {
        self.updated.remove(&(user, Section::MemberDetails(guild.to_owned())));
    }

    fn expire_member(&mut self, user: i64, guild: &str) {
        let key = (user, Section::MemberDetails(guild.to_owned()));
        self.pending.remove(&key);
        self.updated.remove(&key);
    }

    pub fn invalidate_member(&mut self, user: i64, guild: &str) {
        self.expire_member(user, guild);
        if let Some(profile) = self.users.get_mut(&user) {
            profile.member_details.remove(guild);
        }
    }

    pub(crate) fn member_trophies(&self, user: i64, guild: &str) -> Option<&[serde_json::Value]> {
        // The profile may have been restored from disk. Require a member read
        // in this session before showing its server-only awards.
        self.updated.get(&(user, Section::MemberDetails(guild.to_owned())))?;
        let detail = self.users.get(&user)?.member_details.get(guild)?;
        Some(detail["trophies"].as_array()?.as_slice())
    }

    /// A late profile response must not restore a revoked trophy. Keep unrelated
    /// member details, including role chips, visible while the card refreshes.
    pub(crate) fn trophies_changed(&mut self, guild: &str) {
        self.pending.retain(|(_, section), _| !matches!(section, Section::MemberDetails(g) if g == guild));
        self.updated.retain(|(_, section), _| !matches!(section, Section::MemberDetails(g) if g == guild));
        for profile in self.users.values_mut() {
            if let Some(detail) = profile.member_details.get_mut(guild).and_then(serde_json::Value::as_object_mut) {
                detail.remove("trophies");
            }
        }
    }

    /// A role event can race an older member GET. Keep the rest of the card visible
    /// and only replace the chips immediately when the whole snapshot resolves.
    pub(crate) fn member_roles_changed(
        &mut self,
        user: i64,
        guild: &str,
        snapshot: Option<&[serde_json::Value]>,
        catalog: Option<&HashMap<String, serde_json::Value>>,
    ) {
        self.expire_member(user, guild);
        let Some(detail) = self.users.get_mut(&user).and_then(|p| p.member_details.get_mut(guild)) else { return };
        let Some(snapshot) = snapshot else { return };
        let mut roles = Vec::with_capacity(snapshot.len());
        for entry in snapshot {
            let Some(id) = member_role_id(entry) else { return };
            if entry["name"].is_string() {
                roles.push(entry.clone());
                continue;
            }
            let Some(role) = catalog.and_then(|rows| rows.get(&id))
                .or_else(|| detail["roles"].as_array()?.iter().find(|row| member_role_id(row).as_ref() == Some(&id)))
            else { return };
            let Some(name) = role["name"].as_str() else { return };
            roles.push(serde_json::json!({"id": id, "name": name, "color": role["color"]}));
        }
        detail["roles"] = serde_json::Value::Array(roles);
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

    /// Drop the old public snapshot immediately. The settings response can
    /// include private metadata and must never be copied into a viewer cache.
    pub(crate) fn invalidate_connections(&mut self, user: i64) {
        let key = (user, Section::Connections);
        self.pending.remove(&key);
        self.updated.remove(&key);
        if let Some(profile) = self.users.get_mut(&user) {
            profile.connections = Some(Vec::new());
        }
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
        self.pending_role_changes.retain(|(id, _, _)| *id != user);
        self.updated.retain(|(id, _), _| *id != user);
    }
    pub fn loading(&self, user: i64, section: &Section) -> bool {
        self.pending.contains_key(&(user, section.clone()))
    }

    pub fn reserve(&mut self, user: i64, section: Section) -> Option<u64> {
        if matches!(&section, Section::Bot(_)) && self.deleted_bots.contains(&user) {
            return None;
        }
        let ttl = if matches!(&section, Section::Bot(_)) { 15 } else { BADGE_TTL.as_secs() };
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
            if key.1 == Section::Badges {
                self.users.entry(user).or_default().badge_failure = Some(Instant::now());
            }
            return;
        };
        self.updated.insert(key, Instant::now());
        let profile = self.users.entry(user).or_default();
        match update {
            Update::Badges(rows) => {
                profile.badge_failure = None;
                profile.badges = Some(rows);
            }
            Update::Friends(rows, count) => {
                let count = count.max(rows.len() as i64);
                profile.friends = Some((rows, count));
            }
            // The backend ranks the viewed person's servers first, then by member
            // count. Ownership is not exposed in this payload. Preserve wire order.
            Update::Guilds(rows, count) => {
                let count = count.max(rows.len() as i64);
                profile.guilds = Some((rows, count));
            }
            Update::Connections(rows) => profile.connections = Some(rows.into_iter().filter(|row| row.is_visible).collect()),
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

pub(crate) fn member_role_id(row: &serde_json::Value) -> Option<String> {
    crate::wire::id(row.get("id").filter(|id| !id.is_null()).or_else(|| row.get("role_id")).unwrap_or(row))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app_api::DMParticipant;
    use serde_json::json;

    #[test]
    fn trophies_are_scoped_to_live_membership_and_revocation_discards_stale_requests() {
        let mut store = ProfileStore::default();
        let section = Section::MemberDetails("a".into());
        let detail = json!({"roles":[{"name":"Member"}],"trophies":[{"id":"91","name":"Cup","kind":"placement","level":2}]});
        store.users.entry(7).or_default().member_details.insert("a".into(), detail);
        assert!(store.member_trophies(7, "a").is_none());
        store.updated.insert((7, section.clone()), Instant::now());
        let awards = store.member_trophies(7, "a").unwrap();
        let award: crate::rest::guilds::MemberTrophy = serde_json::from_value(awards[0].clone()).unwrap();
        assert_eq!(award.level, 2);
        assert!(store.member_trophies(7, "b").is_none());
        assert!(store.member_trophies(8, "a").is_none());
        store.pending.insert((7, section.clone()), 10);
        store.trophies_changed("b");
        assert!(store.member_trophies(7, "a").is_some());
        store.trophies_changed("a");
        assert!(!store.pending.contains_key(&(7, section)));
        assert!(store.member_trophies(7, "a").is_none());
        assert_eq!(store.users[&7].member_details["a"]["roles"][0]["name"], "Member");
    }

    #[test]
    fn fuel_role_refresh_bypasses_the_profile_ttl_and_rejects_old_responses() {
        let mut store = ProfileStore::default();
        let section = Section::MemberDetails("a".into());
        let old_detail = || Update::MemberDetail("a".into(), Box::default());
        let first = store.reserve(7, section.clone()).unwrap();
        store.finish(7, section.clone(), first, Some(old_detail()));
        assert!(store.reserve(7, section.clone()).is_none());
        store.users.get_mut(&7).unwrap().member_details.insert("b".into(), json!({"roles":[]}));
        store.users.entry(8).or_default().member_details.insert("a".into(), json!({"roles":[]}));

        // Placement succeeded, but the next GET started before the automatic grant arrived.
        store.member_roles_changed(7, "a", None, None);
        let early = store.reserve(7, section.clone()).unwrap();
        let catalog = HashMap::from([("42".into(), json!({"name":"Fuel","color":123}))]);
        store.member_roles_changed(7, "a", Some(&[json!("42")]), Some(&catalog));
        let fresh = store.reserve(7, section.clone()).unwrap();
        store.finish(7, section.clone(), early, Some(old_detail()));
        assert!(store.loading(7, &section));
        assert_eq!(store.users[&7].member_details["a"]["roles"], json!([{"id":"42","name":"Fuel","color":123}]));
        assert_eq!(store.users[&7].member_details["b"]["roles"], json!([]));
        assert_eq!(store.users[&8].member_details["a"]["roles"], json!([]));
        store.finish(7, section.clone(), fresh, None);
        assert!(store.reserve(7, section).is_some());
    }

    #[test]
    fn sidebar_role_recheck_bypasses_ttl_but_shares_an_inflight_request() {
        let mut store = ProfileStore::default();
        let section = Section::MemberDetails("a".into());
        let first = store.reserve(7, section.clone()).unwrap();
        store.finish(7, section.clone(), first, Some(Update::MemberDetail("a".into(), Box::default())));
        store.recheck_member(7, "a");
        assert!(store.reserve(7, section.clone()).is_some());
        store.recheck_member(7, "a");
        assert!(store.reserve(7, section).is_none());
    }

    #[test]
    fn member_role_snapshots_distinguish_incomplete_updates_from_last_role_removal() {
        let mut store = ProfileStore::default();
        store.users.entry(7).or_default().member_details.insert("a".into(), json!({"pronouns":"o"}));
        let grant = json!({"role_id":42,"name":"Fuel","color":123});
        store.member_roles_changed(7, "a", Some(&[grant]), None);
        store.member_roles_changed(7, "a", Some(&[json!("42"), json!({})]), None);
        assert_eq!(member_role_id(&store.users[&7].member_details["a"]["roles"][0]).as_deref(), Some("42"));
        store.member_roles_changed(7, "a", Some(&[]), None);
        assert_eq!(store.users[&7].member_details["a"], json!({"roles":[], "pronouns":"o"}));
    }

    #[test]
    fn private_connections_and_outdated_public_requests_are_never_shown() {
        let mut store = ProfileStore::default();
        let public = UserConnection { is_visible: true, id: "visible".into(), ..Default::default() };
        let hidden = UserConnection { is_visible: false, id: "hidden".into(), ..Default::default() };
        let first = store.reserve(7, Section::Connections).unwrap();
        store.finish(7, Section::Connections, first, Some(Update::Connections(vec![public.clone(), hidden])));
        let rows = store.users[&7].connections.as_ref().unwrap();
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].id, "visible");
        store.invalidate_connections(7);
        let obsolete = store.reserve(7, Section::Connections).unwrap();
        store.invalidate_connections(7);
        store.finish(7, Section::Connections, obsolete, Some(Update::Connections(vec![public])));
        assert!(store.users[&7].connections.as_ref().unwrap().is_empty());
        assert!(store.reserve(7, Section::Connections).is_some());
    }

    #[test]
    fn mutual_guilds_keep_server_side_ownership_before_popularity() {
        let mut store = ProfileStore::default();
        let revision = store.reserve(7, Section::Guilds).unwrap();
        let guild = |id: &str, count| crate::rest::guilds::MutualGuildItem {
            id: id.into(), member_count: Some(count), ..Default::default()
        };
        let rows = vec![guild("owner", 2), guild("large", 90), guild("small", 20)];
        store.finish(7, Section::Guilds, revision, Some(Update::Guilds(rows, 12)));
        let (rows, total) = store.users[&7].guilds.as_ref().unwrap();
        assert_eq!(*total, 12);
        assert_eq!(rows.iter().map(|r| r.id.as_str()).collect::<Vec<_>>(), ["owner", "large", "small"]);
    }

    #[test]
    fn a_status_patch_can_keep_just_an_emoji_and_explicitly_clear_it() {
        let emoji = custom_status_patch(&json!({"custom_status_text":null,"custom_status_emoji":"🌻"}), None);
        assert!(has_status_text(emoji.as_ref()));
        let text = custom_status_patch(&json!({"custom_status_text":"hello"}), emoji.as_ref()).unwrap();
        assert_eq!(text["emoji"], "🌻");
        let cleared = custom_status_patch(&json!({"custom_status":null}), Some(&text));
        assert!(!has_status_text(cleared.as_ref()));
    }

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
    fn bot_check_is_unique_and_only_live_auth_results_can_grant_it() {
        let mut store = ProfileStore::default();
        let rows = vec![
            UserBadge { id: 42, icon_url: Some("/badges/verified-bot.svg".into()), ..Default::default() },
            UserBadge { id: VERIFIED_BOT_ID, ..Default::default() },
        ];
        store.users.entry(77).or_default().badges = Some(rows.clone());
        assert!(!store.verified_bot(77));
        assert!(store.needs_bot_badges(77));
        let request = store.reserve(77, Section::Badges).unwrap();
        assert!(!store.needs_bot_badges(77));
        store.finish(77, Section::Badges, request, Some(Update::Badges(rows)));
        assert!(store.verified_bot(77));
        assert!(!store.verified_bot(78));
        assert!(!store.needs_bot_badges(77));
        let visible = store.users[&77].display_badges().unwrap();
        assert_eq!(visible.len(), 1);
        assert_eq!(visible[0].id, 42);
        store.updated.clear();
        let request = store.reserve(77, Section::Badges).unwrap();
        store.finish(77, Section::Badges, request, None);
        assert!(!store.verified_bot(77));
        assert!(!store.needs_bot_badges(77));
        let retry = store.reserve(77, Section::Badges).unwrap();
        store.finish(77, Section::Badges, retry, Some(Update::Badges(visible)));
        assert!(!store.verified_bot(77));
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
