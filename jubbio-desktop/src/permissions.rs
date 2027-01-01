//! React utils/permissions.ts and computePermissions.ts. Masks stay integer throughout.
use serde_json::Value;

pub const ADMINISTRATOR: u64 = 1 << 3;
pub const MANAGE_ROLES: u64 = 1 << 41;
pub const MANAGE_CHANNELS: u64 = 1 << 4;
pub const MANAGE_THREADS: u64 = 1 << 47;
pub const CREATE_INSTANT_INVITE: u64 = 1;
pub const MANAGE_GUILD: u64 = 1 << 5;
pub const USE_EXTERNAL_EMOJIS: u64 = 1 << 17;
pub const USE_EXTERNAL_STICKERS: u64 = 1 << 52;
pub const SEND_STICKERS: u64 = 1 << 51;
pub const VIEW_CHANNEL: u64 = 1 << 10;
pub const CONNECT: u64 = 1 << 20;
pub const USE_ACTIVITIES: u64 = 1 << 39;
pub const MUTE_MEMBERS: u64 = 1 << 22;
pub const MOVE_MEMBERS: u64 = 1 << 24;
pub const SETTINGS_PERMISSIONS: u64 =
    MANAGE_GUILD | (1 << 42) | MANAGE_ROLES | (1 << 4) | (1 << 13) | (1 << 1) | (1 << 2) | (1 << 7) | (1 << 33);
pub const ALL: u64 = i64::MAX as u64;

pub fn mask(value: &Value) -> Option<u64> {
    value.as_u64().or_else(|| value.as_i64().map(|n| n as u64)).or_else(|| {
        let text = value.as_str()?.trim();
        text.parse::<u64>()
            .ok()
            .or_else(|| text.parse::<i64>().ok().map(|n| n as u64))
    })
}

pub fn has(bits: u64, permission: u64) -> bool {
    bits & ADMINISTRATOR != 0 || bits & permission != 0
}


pub fn has_all(bits: u64, permissions: &[u64]) -> bool {
    bits & ADMINISTRATOR != 0 || permissions.iter().all(|p| bits & p != 0)
}

fn id(value: &Value) -> Option<String> {
    value
        .as_str()
        .filter(|s| !s.is_empty())
        .map(str::to_owned)
        .or_else(|| value.as_u64().map(|n| n.to_string()))
        .or_else(|| value.as_i64().map(|n| n.to_string()))
}
fn rows(value: &Value) -> &[Value] {
    value.as_array().map_or(&[], Vec::as_slice)
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct GuildAccess {
    pub bits: u64,
    /// Actual ownership (leave/transfer), separate from administrator/owner bypass.
    pub owner: bool,
    pub owner_bypass: bool,
}

/// A resolved permission response replaces all flags; omitted booleans revoke old bypasses.
pub fn response_access(row: &Value) -> GuildAccess {
    GuildAccess {
        bits: mask(&row["bits"]).or_else(|| mask(&row["permissions"])).unwrap_or(0),
        owner: row["is_owner"] == true,
        owner_bypass: row["is_owner_perm"] == true || row["isOwnerPerm"] == true || row["owner_bypass"] == true,
    }
}
impl GuildAccess {
    pub fn has(self, permission: u64) -> bool {
        self.owner || self.owner_bypass || has(self.bits, permission)
    }
    pub fn can_settings(self) -> bool {
        self.has(SETTINGS_PERMISSIONS)
    }
    pub fn can_invite(self) -> bool {
        self.has(CREATE_INSTANT_INVITE)
    }
    pub fn can_applications(self) -> bool {
        self.has(MANAGE_GUILD)
    }
}

pub fn guild_access(guild: &Value, user: &str) -> GuildAccess {
    let owner = guild["is_owner"] == true || id(&guild["owner_id"]).as_deref() == Some(user);
    let owner_bypass = guild["is_owner_perm"] == true || guild["isOwnerPerm"] == true || guild["owner_bypass"] == true;
    let definitions = rows(&guild["guild_roles"]);
    let roles: Vec<_> = rows(&guild["roles"]).iter().filter_map(id).collect();
    let everyone = definitions
        .iter()
        .find(|r| matches!(r["name"].as_str(), Some("all" | "@everyone")));
    let mut bits = everyone.and_then(|r| mask(&r["permissions"])).unwrap_or(0);
    for role in definitions {
        if id(&role["id"]).is_some_and(|id| roles.contains(&id)) {
            bits |= mask(&role["permissions"]).unwrap_or(0);
        }
    }
    // READY normally includes role definitions. A permissions-only response is authoritative too.
    if !guild["guild_roles"].is_array() {
        bits = mask(&guild["permissions"]).unwrap_or(bits);
    }
    if owner || owner_bypass || bits & ADMINISTRATOR != 0 {
        bits = ALL;
    }
    GuildAccess {
        bits,
        owner,
        owner_bypass,
    }
}

pub fn apply_overrides(mut bits: u64, row: &Value, everyone: Option<&str>, roles: &[String], user: &str) -> u64 {
    let overrides = rows(&row["permission_overrides"]);
    let apply =
        |bits: u64, rule: &Value| (bits & !mask(&rule["deny"]).unwrap_or(0)) | mask(&rule["allow"]).unwrap_or(0);
    // First matching everyone/member override, exactly like React; role grants/denies aggregate.
    if let Some(rule) = overrides
        .iter()
        .find(|r| r["type"] == "role" && everyone.is_some() && id(&r["role_id"]).as_deref() == everyone)
    {
        bits = apply(bits, rule);
    }
    let (mut allow, mut deny) = (0, 0);
    for rule in overrides {
        if rule["type"] == "role"
            && id(&rule["role_id"]).is_some_and(|id| Some(id.as_str()) != everyone && roles.contains(&id))
        {
            allow |= mask(&rule["allow"]).unwrap_or(0);
            deny |= mask(&rule["deny"]).unwrap_or(0);
        }
    }
    bits = (bits & !deny) | allow;
    if let Some(rule) = overrides
        .iter()
        .find(|r| r["type"] == "member" && id(&r["user_id"]).as_deref() == Some(user))
    {
        bits = apply(bits, rule);
    }
    bits
}

#[cfg(test)]
pub fn channel_permissions(guild: &Value, channel: &Value, category: Option<&Value>, user: &str) -> u64 {
    let access = guild_access(guild, user);
    if access.owner || access.owner_bypass || has(access.bits, ADMINISTRATOR) {
        return ALL;
    }
    let roles: Vec<_> = rows(&guild["roles"]).iter().filter_map(id).collect();
    let everyone = rows(&guild["guild_roles"])
        .iter()
        .find(|r| matches!(r["name"].as_str(), Some("all" | "@everyone")))
        .and_then(|r| id(&r["id"]));
    let base = category.map_or(access.bits, |cat| {
        apply_overrides(access.bits, cat, everyone.as_deref(), &roles, user)
    });
    apply_overrides(base, channel, everyone.as_deref(), &roles, user)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    fn guild() -> Value {
        json!({"owner_id":"9", "roles":["a","b"],"guild_roles":[{"id":"all","name":"all","permissions":"1025"},{"id":"a","permissions":"8589934592"},{"id":"b","permissions":"2199023255552"}]})
    }
    #[test]
    fn high_bits_and_role_union() {
        let access = guild_access(&guild(), "7");
        assert_eq!(access.bits, 1025 | (1 << 33) | (1 << 41));
        assert!(access.can_settings());
        assert!(access.can_invite());
        assert!(!access.can_applications());
        assert!(has_all(access.bits, &[1, 1 << 33, 1 << 41]));
        assert!([2, 4].into_iter().all(|permission| !has(access.bits, permission)));
    }
    #[test]
    fn owner_and_admin_bypass_denies_but_admin_can_leave() {
        let mut g = guild();
        assert_eq!(guild_access(&g, "9").bits, ALL);
        g["guild_roles"][1]["permissions"] = json!("8");
        let access = guild_access(&g, "7");
        assert_eq!(access.bits, ALL);
        assert!(!access.owner);
        assert_eq!(
            channel_permissions(
                &g,
                &json!({"permission_overrides":[{"type":"member","user_id":7,"deny":"9223372036854775807"}]}),
                None,
                "7"
            ),
            ALL
        );
    }
    #[test]
    fn category_then_everyone_then_role_union_then_member() {
        let g = guild();
        let category = json!({"permission_overrides":[{"type":"role","role_id":"all","deny":1024}]});
        let mut channel = json!({"permission_overrides":[{"type":"role","role_id":"a","allow":1024},{"type":"role","role_id":"b","deny":1024}]});
        assert!(has(
            channel_permissions(&g, &channel, Some(&category), "7"),
            VIEW_CHANNEL
        ));
        channel["permission_overrides"]
            .as_array_mut()
            .unwrap()
            .push(json!({"type":"member","user_id":7,"deny":1024}));
        assert!(!has(
            channel_permissions(&g, &channel, Some(&category), "7"),
            VIEW_CHANNEL
        ));
    }
    #[test]
    fn first_member_override_wins_and_other_members_do_not_apply() {
        let row = json!({"permission_overrides":[{"type":"member","user_id":"8","deny":1},{"type":"member","user_id":"7","deny":1},{"type":"member","user_id":"7","allow":1}]});
        assert_eq!(apply_overrides(1, &row, None, &[], "7"), 0);
    }
    #[test]
    fn malformed_masks_fail_closed_and_never_lose_high_bits() {
        assert_eq!(mask(&json!("1125899906842624")), Some(1 << 50));
        assert_eq!(mask(&json!("-1")), Some(u64::MAX));
        assert_eq!(mask(&json!("18446744073709551615")), Some(u64::MAX));
        for value in [Value::Null, json!("oops"), json!(1.5), json!(true)] {
            assert_eq!(mask(&value), None);
        }
        assert_eq!(guild_access(&json!({}), "7"), GuildAccess::default());
    }
    #[test]
    fn resolved_response_does_not_retain_owner_bypass() {
        let before = response_access(&json!({"permissions":"8","is_owner":true,"isOwnerPerm":true}));
        assert!(before.can_settings());
        let after = response_access(&json!({"permissions":"0"}));
        assert!(!after.owner);
        assert!(!after.owner_bypass);
        assert!(!after.can_invite());
        assert!(!after.can_settings());
    }
    #[test]
    fn every_settings_permission_and_invite_gate() {
        for bit in [1, 2, 4, 16, 32, 128, 8192, 1 << 33, 1 << 41, 1 << 50] {
            let access = GuildAccess {
                bits: bit,
                ..Default::default()
            };
            assert_eq!(access.can_settings(), bit & SETTINGS_PERMISSIONS != 0);
            assert_eq!(access.can_invite(), bit == 1);
            assert_eq!(access.can_applications(), bit == 32);
        }
        let admin = GuildAccess {
            bits: 8,
            ..Default::default()
        };
        assert!(admin.can_settings() && admin.can_invite() && admin.can_applications());
        assert!(!admin.owner);
    }
    #[test]
    fn everyone_first_override_and_member_grant_override_role_deny() {
        let rules = json!({"permission_overrides":[{"type":"role","role_id":"all","deny":1},{"type":"role","role_id":"all","allow":1},{"type":"role","role_id":"a","deny":1},{"type":"member","user_id":"7","allow":1}]});
        assert_eq!(apply_overrides(1, &rules, Some("all"), &["a".to_owned()], "8"), 0);
        assert_eq!(apply_overrides(1, &rules, Some("all"), &["a".to_owned()], "7"), 1);
    }
}
