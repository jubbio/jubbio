use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use std::{
    collections::{HashMap, HashSet},
    fs,
    io::{self, Write},
    path::{Path, PathBuf},
};

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub(super) struct Preferences {
    pub join_assurance: u8,
    pub owner_installs_only: bool,
    pub emoji_copy_enabled: bool,
    pub widget_invite: String,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub(crate) struct Role {
    pub id: String,
    pub name: String,
    pub position: i64,
    pub requires_2fa: bool,
    pub slowmode_exempt: bool,
    pub secondary_color: Option<u32>,
    pub fuel_assignment: bool,
    pub grants: Option<Vec<String>>,
}

/// A role form has one owner-only draft shared by the General and Permissions tabs.
/// The tools endpoint accepts settings only, never a role identity or its members.
#[derive(Clone, Debug)]
pub(crate) struct RoleDraft {
    pub(super) base: Role,
    pub value: Role,
    previous_secondary: u32,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum RoleUpdate {
    Fields,
    Settings,
}

impl RoleDraft {
    pub(super) fn new(base: &Role) -> Self {
        Self { base: base.clone(), value: base.clone(), previous_secondary: base.secondary_color.unwrap_or(0x4f5ffa) }
    }

    pub(crate) fn reset(&mut self) {
        self.value = self.base.clone();
        self.previous_secondary = self.base.secondary_color.unwrap_or(0x4f5ffa);
    }

    pub(crate) fn gradient(&mut self, enabled: bool) {
        if let Some(color) = self.value.secondary_color {
            self.previous_secondary = color;
        }
        self.value.secondary_color = enabled.then_some(self.previous_secondary);
    }

    pub(crate) fn toggle_grant(&mut self, id: &str) {
        if self.value.fuel_assignment { return; }
        let grants = self.value.grants.get_or_insert_with(Vec::new);
        if grants.iter().any(|v| v == id) {
            grants.retain(|v| v != id);
        } else if grants.len() < 100 {
            grants.push(id.to_owned());
        }
    }

    fn same_grants(a: &Role, b: &Role) -> bool {
        let left = a.grants.as_deref().unwrap_or_default();
        let right = b.grants.as_deref().unwrap_or_default();
        left.len() == right.len() && left.iter().all(|v| right.contains(v))
    }

    pub(crate) fn dirty(&self) -> bool {
        let (a, b) = (&self.base, &self.value);
        a.requires_2fa != b.requires_2fa
            || a.slowmode_exempt != b.slowmode_exempt
            || a.fuel_assignment != b.fuel_assignment
            || a.secondary_color != b.secondary_color
            || !Self::same_grants(a, b)
    }

    /// Retain edited fields when the server pushes another change (e.g. a reorder).
    pub(super) fn synchronize(&mut self, source: &Role) {
        if source == &self.base || self.base.id != source.id { return; }
        let mut merged = source.clone();
        let (a, b) = (&self.base, &self.value);
        if a.requires_2fa != b.requires_2fa { merged.requires_2fa = b.requires_2fa; }
        if a.slowmode_exempt != b.slowmode_exempt { merged.slowmode_exempt = b.slowmode_exempt; }
        if a.fuel_assignment != b.fuel_assignment { merged.fuel_assignment = b.fuel_assignment; }
        if a.secondary_color != b.secondary_color { merged.secondary_color = b.secondary_color; }
        if !Self::same_grants(a, b) { merged.grants.clone_from(&b.grants); }
        self.base = source.clone();
        self.value = merged;
    }

    pub(crate) fn payload(&self) -> serde_json::Value {
        let v = &self.value;
        serde_json::json!({
            "requires_2fa": v.requires_2fa,
            "slowmode_exempt": v.slowmode_exempt,
            "secondary_color": v.secondary_color,
            "fuel_assignment": v.fuel_assignment,
            "grants": v.grants,
        })
    }

    pub(crate) fn steps(draft: Option<&Self>, fields: bool) -> Vec<RoleUpdate> {
        use RoleUpdate::*;
        match draft.filter(|d| d.dirty()) {
            None => fields.then_some(Fields).into_iter().collect(),
            Some(_) if !fields => vec![Settings],
            Some(d) if d.base.fuel_assignment && !d.value.fuel_assignment => vec![Settings, Fields],
            Some(_) => vec![Fields, Settings],
        }
    }

    pub(crate) fn acknowledge(&mut self) {
        self.base = self.value.clone();
    }
}

#[derive(Deserialize)]
pub(super) struct Tools {
    #[serde(default)]
    pub rooms: Vec<Room>,
    pub owner: bool,
    pub roles: Vec<Role>,
    pub settings: Preferences,
    pub assignable: HashMap<String, bool>,
    pub slowmode_exempt: bool,
}

#[derive(Clone, Debug, Default)]
pub(super) struct Safety {
    pub default: bool,
    pub bits: u64,
}

pub(super) fn numeric(s: &str) -> bool {
    s.bytes().all(|b| b.is_ascii_digit()) && s.parse::<i64>().is_ok_and(|n| n > 0)
}

pub(crate) fn show_role_grants(bits: u64) -> bool {
    bits & (crate::permissions::MANAGE_ROLES | crate::permissions::ADMINISTRATOR) == 0
}

// Mirrors the server's powerfulRole mask. The server checks again inside
// its write transaction, including role order and who owns the guild.
impl Safety {
    pub fn blocked_bits(&self) -> impl Iterator<Item = u64> + '_ {
        [3, 5, 41, 4, 46, 2, 1, 13, 40, 22, 23, 24, 33, 38, 42, 45, 47, 19]
            .into_iter()
            .map(|bit| 1u64 << bit)
            .filter(|mask| self.bits & mask != 0)
    }
    pub fn ordinary(&self) -> bool {
        !self.default && self.blocked_bits().next().is_none()
    }
}

#[derive(Debug, Deserialize, Clone)]
pub(crate) struct Room {
    pub id: String,
    pub name: String,
    #[serde(rename = "type")]
    pub kind: String,
    #[serde(default)]
    pub is_nsfw: bool,
    pub admitted: bool,
    #[serde(default)]
    pub admission_ms: Option<u64>,
}

impl Tools {
    pub fn role(&self, id: &str) -> Option<&Role> {
        self.roles.iter().find(|r| r.id == id)
    }
    fn can_delegate_role(&self, role: &Role) -> bool {
        !self.owner && numeric(&role.id) && self.assignable.get(&role.id) == Some(&true)
            && role.position > 0 && role.name != "all" && !role.fuel_assignment
    }

    pub fn has_grant_roles(&self) -> bool {
        self.roles.iter().any(|role| self.can_delegate_role(role))
    }

    pub fn can_grant(&self, id: &str, actor: i64, member: i64) -> bool {
        member > 0 && actor > 0 && member != actor
            && self.role(id).is_some_and(|role| self.can_delegate_role(role))
    }

    pub fn grant_options(&self, role: &Role, safety: &HashMap<String, Safety>) -> (Vec<&Role>, Vec<&'static str>) {
        let grants = role.grants.as_deref().unwrap_or_default();
        let mut has_lower = false;
        let mut has_eligible = false;
        let mut targets = Vec::new();
        for target in &self.roles {
            if target.id == role.id || target.name == "all" {
                continue;
            }
            let lower = target.position > role.position;
            has_lower |= lower;
            let eligible = lower
                && !target.fuel_assignment
                && target.grants.as_deref().unwrap_or_default().is_empty()
                && safety.get(&target.id).is_some_and(Safety::ordinary);
            has_eligible |= eligible;
            // A saved grant must remain removable after a reorder or a permission change.
            if !role.fuel_assignment && (grants.contains(&target.id) || eligible) && safety.contains_key(&target.id) {
                targets.push(target);
            }
        }
        let mut hints = Vec::new();
        if role.fuel_assignment {
            hints.push("guildTools.fuelGrantsDisabled");
        }
        if !has_lower {
            hints.push("guildTools.noLowerRoles");
        } else if !role.fuel_assignment {
            hints.push(if has_eligible { "guildTools.roleHint" } else { "guildTools.noGrantTargets" });
        }
        (targets, hints)
    }

    pub fn validate_role(&self, current: &Role, safety: &HashMap<String, Safety>) -> bool {
        let Some(saved) = self.role(&current.id) else {
            return false;
        };
        let grants = current.grants.as_deref().unwrap_or_default();
        if !self.owner
            || saved.name == "all"
            || saved.position <= 0
            || !numeric(&saved.id)
            || current.secondary_color.is_some_and(|color| color > 0xffffff)
            || grants.len() > 100
        {
            return false;
        }
        if current.fuel_assignment && (!grants.is_empty() || !safety.get(&saved.id).is_some_and(Safety::ordinary)) {
            return false;
        }
        let mut seen = HashSet::new();
        grants.iter().all(|id| {
            seen.insert(id) &&
            numeric(id)
                && self.role(id).is_some_and(|target| {
                    target.position > saved.position && target.name != "all"
                        && !target.fuel_assignment && target.grants.as_deref().unwrap_or_default().is_empty()
                })
                && safety.get(id).is_some_and(Safety::ordinary)
        })
    }
}

pub(crate) fn secondary_rgb(hex: &str) -> Option<u32> {
    let hex = hex.trim();
    let hex = hex.strip_prefix('#').unwrap_or(hex);
    if hex.len() != 6 || !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    u32::from_str_radix(hex, 16).ok()
}

/// Externally tagged JSON ensures an independent change can never send a
/// stale copy of the other tabs. Explicit false, zero and empty values matter.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum PreferenceChange {
    JoinAssurance(u8),
    OwnerInstallsOnly(bool),
    EmojiCopyEnabled(bool),
    WidgetInvite(String),
}

impl PreferenceChange {
    pub fn tab(&self) -> &'static str {
        match self {
            Self::JoinAssurance(_) => "community",
            Self::OwnerInstallsOnly(_) => "general",
            Self::EmojiCopyEnabled(_) => "emojis",
            Self::WidgetInvite(_) => "invites",
        }
    }

    pub fn changes(&self, saved: &Preferences) -> bool {
        match self {
            Self::JoinAssurance(level) => *level <= 3 && saved.join_assurance != *level,
            Self::OwnerInstallsOnly(value) => saved.owner_installs_only != *value,
            Self::EmojiCopyEnabled(value) => saved.emoji_copy_enabled != *value,
            Self::WidgetInvite(code) => code != &saved.widget_invite && (code.is_empty() || valid_widget_code(code)),
        }
    }

    pub fn payload(&self, saved: &Preferences) -> Option<serde_json::Value> {
        self.changes(saved).then(|| serde_json::to_value(self).ok()).flatten()
    }
}

pub(super) fn valid_widget_code(code: &str) -> bool {
    (1..=10).contains(&code.len())
        && code
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-'))
}

impl Preferences {
    pub fn valid(&self) -> bool {
        self.join_assurance <= 3 && (self.widget_invite.is_empty() || valid_widget_code(&self.widget_invite))
    }
    pub fn embed(&self, owner: bool, guild: &str) -> Option<String> {
        if !owner || !self.valid() || self.widget_invite.is_empty() || !numeric(guild) {
            return None;
        }
        Some(format!(
            r#"<iframe src="https://jubbio.com/embed/guild/{guild}" title="Jubbio" width="320" height="96" loading="lazy"></iframe>"#
        ))
    }
}

pub(super) fn duplicate_name(source: &str, suffix: &str, existing: &[String]) -> String {
    let names: HashSet<_> = existing.iter().map(|v| v.trim().to_lowercase()).collect();
    for i in 1..=names.len() + 1 {
        let end = if i == 1 { format!(" {suffix}") } else { format!(" {suffix} {i}") };
        // The browser counts UTF-16 units. Cut only on a Unicode scalar boundary.
        let mut left = 32usize.saturating_sub(end.encode_utf16().count());
        let prefix = source.trim().chars().take_while(|ch| {
            let Some(rest) = left.checked_sub(ch.len_utf16()) else { return false };
            left = rest;
            true
        }).collect::<String>();
        let candidate = format!("{}{}", prefix.trim_end(), end).trim().to_owned();
        if !names.contains(&candidate.to_lowercase()) {
            return candidate;
        }
    }
    unreachable!("at least one unique suffix")
}

#[derive(PartialEq, Eq, Debug)]
pub(super) enum Deadline {
    Permanent,
    Expired,
    Remaining { days: i64, clock: String },
    Invalid,
}

pub(super) fn deadline(value: Option<&str>, now: DateTime<Utc>) -> Deadline {
    let Some(value) = value.filter(|v| !v.is_empty()) else { return Deadline::Permanent };
    let Ok(ends) = DateTime::parse_from_rfc3339(value) else {
        return Deadline::Invalid;
    };
    countdown(ends.timestamp_millis() - now.timestamp_millis())
}

fn countdown(remaining: i64) -> Deadline {
    if remaining <= 0 {
        return Deadline::Expired;
    }
    let seconds = (remaining + 999) / 1000;
    Deadline::Remaining {
        days: seconds / 86400,
        clock: format!("{:02}:{:02}:{:02}", seconds / 3600 % 24, seconds / 60 % 60, seconds % 60),
    }
}

pub(super) fn link(guild: &str, channel: &str) -> Option<String> {
    (numeric(guild) && numeric(channel)).then(|| format!("https://jubbio.com/app/server/{guild}/{channel}"))
}

#[derive(Clone, Default, Serialize, Deserialize)]
pub(super) struct Pins(HashMap<String, HashSet<String>>);

impl Pins {
    fn path(base: &Path, user: i64, guild: &str) -> io::Result<PathBuf> {
        if user <= 0 || !numeric(guild) {
            return Err(io::ErrorKind::InvalidInput.into());
        }
        Ok(base.join(format!("channel-pins-{user}-{guild}.json")))
    }
    pub fn load(base: &Path, user: i64, guild: &str) -> Self {
        let Ok(path) = Self::path(base, user, guild) else {
            return Self::default();
        };
        if !path.symlink_metadata().is_ok_and(|m| m.is_file() && m.len() <= 131072) {
            return Self::default();
        }
        fs::read(path)
            .ok()
            .and_then(|v| serde_json::from_slice(&v).ok())
            .unwrap_or_default()
    }
    pub fn has(&self, category: &str, channel: &str) -> bool {
        self.0.get(category).is_some_and(|ids| ids.contains(channel))
    }
    pub fn reorder<T>(&self, category: &str, items: &mut [(usize, &T)], id: impl Fn(&T) -> &str) {
        if let Some(pins) = self.0.get(category) {
            items.sort_by_key(|(_, row)| !pins.contains(id(row)));
        }
    }
    pub fn toggle(&mut self, base: &Path, user: i64, guild: &str, category: &str, channel: &str) -> io::Result<()> {
        if !numeric(channel) || category != "0" && !numeric(category) {
            return Err(io::ErrorKind::InvalidInput.into());
        }
        let path = Self::path(base, user, guild)?;
        let mut changed = self.clone();
        let set = changed.0.entry(category.to_string()).or_default();
        if !set.remove(channel) {
            set.insert(channel.to_string());
        }
        if set.is_empty() {
            changed.0.remove(category);
        }
        let bytes = serde_json::to_vec(&changed)?;
        if bytes.len() > 131072 {
            return Err(io::ErrorKind::InvalidInput.into());
        }
        fs::create_dir_all(base)?;
        let temp = path.with_extension(format!("{}.{}.tmp", std::process::id(), Utc::now().timestamp_micros()));
        let mut output = fs::OpenOptions::new().create_new(true).write(true).open(&temp)?;
        let result = output.write_all(&bytes);
        drop(output);
        if let Err(e) = result.and_then(|_| fs::rename(&temp, &path)) {
            let _ = fs::remove_file(temp);
            return Err(e);
        }
        *self = changed;
        Ok(())
    }
}

// Match the color already chosen by the native member list. Never choose
// another role just because it has a secondary color.
pub(super) fn color_role<'a>(
    ids: &'a [String],
    catalog: &HashMap<String, serde_json::Value>,
    ink: Option<u32>,
) -> Option<(&'a str, u32)> {
    fn number(value: &serde_json::Value) -> Option<u64> {
        value.as_u64().or_else(|| value.as_str()?.parse().ok())
    }
    let (id, first, _) = ids
        .iter()
        .filter_map(|id| {
            let role = catalog.get(id)?;
            let first = number(&role["color"])
                .or_else(|| u64::from_str_radix(role["color"].as_str()?.strip_prefix('#')?, 16).ok())
                .filter(|v| (1..=0xffffff).contains(v))? as u32;
            let rank = number(&role["position"]).filter(|v| *v > 0).unwrap_or(u64::MAX);
            Some((id.as_str(), first, rank))
        })
        .min_by_key(|(id, _, rank)| (*rank, id.len(), *id))?;
    ink.is_none_or(|value| value == first).then_some((id, first))
}

#[cfg(test)]
#[path = "model_tests.rs"]
mod tests;
