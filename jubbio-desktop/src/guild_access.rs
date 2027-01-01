//! The shared guild-permission store view. Reading permissions never starts a REST request.
use crate::{
    home::HomeView,
    permissions::{self, GuildAccess},
};
use gpui::Context;
use serde_json::Value;
use std::collections::{HashMap, HashSet};
mod refresh;

#[derive(Default)]
pub(crate) struct Sync {
    revisions: HashMap<String, u64>,
    next_instance: u64,
    pending: HashSet<String>,
    queued: HashSet<String>,
}
impl Sync {
    pub(crate) fn instance(&mut self) -> u64 {
        self.next_instance = self.next_instance.wrapping_add(1);
        self.next_instance
    }
}

impl HomeView {
    pub(crate) fn history_permissions_pending(&self, guild: &str) -> bool {
        self.guild_access_sync.pending.contains(guild)
    }

    pub(crate) fn seed_guild_permissions(&mut self) {
        self.guild_access_sync.revisions.clear();
        self.guild_access_sync.pending.clear();
        self.guild_access_sync.queued.clear();
        self.stores.permissions.clear();
        let Some(user) = self.data().map(|d| d.me.id.to_string()) else {
            return;
        };
        for (id, row) in &self.guild_rows {
            let access = permissions::guild_access(row, &user);
            self.stores.permissions.insert(id.clone(), serde_json::json!({"bits":access.bits.to_string(),"is_owner":access.owner,"owner_bypass":access.owner_bypass}));
        }
    }

    pub(crate) fn guild_permission_event(&mut self, kind: &str, data: &Value, cx: &mut Context<Self>) -> bool {
        if matches!(
            kind,
            "permission_created" | "permission_deleted" | "category_permission_updated"
        ) {
            self.channel_event(kind, data, cx);
            return true;
        }
        let kind = kind.strip_prefix("guild_").unwrap_or(kind);
        let role_event = matches!(
            kind,
            "role_created" | "role_updated" | "role_deleted" | "role_create" | "role_update" | "role_delete"
        );
        let member_event = matches!(kind, "member_role_changed" | "member_update" | "member_updated");
        let ownership = kind == "ownership_transferred";
        let guild_event = matches!(kind, "updated" | "update")
            && ["permissions", "owner_id", "is_owner", "isOwnerPerm", "owner_bypass"]
                .iter()
                .any(|key| {
                    data.get(key).is_some() || data["changes"].get(key).is_some() || data["guild"].get(key).is_some()
                });
        let resolved_event = matches!(kind, "permissions_updated" | "permissions_update");
        if !role_event && !member_event && !ownership && !guild_event && !resolved_event {
            return false;
        }
        let Some(user) = self.data().map(|d| d.me.id.to_string()) else {
            return false;
        };
        let target_user = crate::wire::id(&data["user_id"]).or_else(|| crate::wire::id(&data["member"]["user_id"]));
        if member_event && target_user.as_deref().is_some_and(|id| id != user) {
            return false;
        }
        if (role_event || member_event) && !crate::guild_channels::has_access_changes(data) {
            return false;
        }
        let Some(gid) =
            crate::wire::id(&data["guild_id"]).or_else(|| guild_event.then(|| crate::wire::id(&data["id"])).flatten())
        else {
            return false;
        };
        if !self.data().is_some_and(|d| d.guilds.iter().any(|g| g.id == gid)) {
            return false;
        }
        let revision = self.guild_access_sync.revisions.entry(gid.clone()).or_default();
        *revision = revision.wrapping_add(1);
        let nested = if role_event {
            "role"
        } else if member_event {
            "member"
        } else {
            "guild"
        };
        let patch = data
            .get(nested)
            .filter(|v| v.is_object())
            .or_else(|| data.get("changes").filter(|v| v.is_object()))
            .unwrap_or(data);
        let mut complete = false;
        if let Some(row) = self.guild_rows.get_mut(&gid) {
            if role_event {
                let rid = crate::wire::id(&data["role_id"]).or_else(|| crate::wire::id(&patch["id"]));
                if let (Some(rid), Some(roles)) = (rid, row["guild_roles"].as_array_mut()) {
                    if kind.ends_with("deleted") || kind.ends_with("delete") {
                        roles.retain(|r| crate::wire::id(&r["id"]).as_ref() != Some(&rid));
                        complete = true;
                    } else if let Some(role) = roles
                        .iter_mut()
                        .find(|r| crate::wire::id(&r["id"]).as_ref() == Some(&rid))
                    {
                        crate::wire::merge(role, patch);
                        complete = patch.get("permissions").is_some();
                    } else if patch.get("permissions").is_some() {
                        let mut role = patch.clone();
                        role["id"] = serde_json::json!(rid);
                        roles.push(role);
                        complete = true;
                    }
                }
            } else if member_event {
                if target_user.as_deref() == Some(&user) {
                    if let Some(roles) = patch
                        .get("roles")
                        .or_else(|| patch.get("role_ids"))
                        .filter(|v| v.is_array())
                    {
                        row["roles"] = roles.clone();
                        complete = row["guild_roles"].is_array();
                    }
                }
            } else if ownership {
                if let Some(owner) =
                    crate::wire::id(&data["new_owner_id"]).or_else(|| crate::wire::id(&patch["owner_id"]))
                {
                    row["is_owner"] = Value::Bool(owner == user);
                    row["owner_id"] = Value::String(owner);
                    for key in ["isOwnerPerm", "is_owner_perm", "owner_bypass"] {
                        row[key] = Value::Bool(false);
                    }
                    complete = row["guild_roles"].is_array();
                } else {
                    for key in ["is_owner", "isOwnerPerm", "is_owner_perm", "owner_bypass"] {
                        row[key] = Value::Bool(false);
                    }
                    row["owner_id"] = Value::Null;
                }
            } else {
                for key in [
                    "permissions",
                    "owner_id",
                    "is_owner",
                    "is_owner_perm",
                    "isOwnerPerm",
                    "owner_bypass",
                ] {
                    if let Some(value) = patch.get(key) {
                        row[key] = value.clone();
                    }
                }
                if patch.get("owner_id").is_some() && patch.get("is_owner").is_none() {
                    row["is_owner"] = Value::Bool(crate::wire::id(&patch["owner_id"]).as_deref() == Some(&user));
                }
                if patch["is_owner"] == false && patch.get("owner_id").is_none() {
                    row["owner_id"] = Value::Null;
                }
                if patch.get("owner_id").is_some() || patch.get("is_owner").is_some() {
                    for key in ["isOwnerPerm", "is_owner_perm", "owner_bypass"] {
                        if patch.get(key).is_none() {
                            row[key] = Value::Bool(false);
                        }
                    }
                }
                complete = patch.get("permissions").is_some()
                    || patch.get("owner_id").is_some()
                    || patch.get("is_owner").is_some();
            }
        }
        // An access event invalidates cached grants before any new action can run.
        let mut access = self
            .guild_rows
            .get(&gid)
            .filter(|_| complete)
            .map(|row| permissions::guild_access(row, &user))
            .unwrap_or_else(|| GuildAccess {
                owner: self.guild_rows.get(&gid).is_some_and(|row| {
                    row["is_owner"] == true || crate::wire::id(&row["owner_id"]).as_deref() == Some(&user)
                }),
                ..Default::default()
            });
        if !role_event && !member_event {
            if let Some(bits) = permissions::mask(&patch["permissions"]) {
                access.bits = bits;
            }
        }
        if resolved_event {
            access = permissions::response_access(patch);
            complete = permissions::mask(&patch["permissions"]).is_some();
        }
        self.stores.permissions.insert(gid.clone(),serde_json::json!({"bits":access.bits.to_string(),"is_owner":access.owner,"owner_bypass":access.owner_bypass}));
        if let Some(summary) = self.data_mut().and_then(|d| d.guilds.iter_mut().find(|g| g.id == gid)) {
            summary.permissions = Some(access.bits.to_string());
            summary.is_owner = Some(access.owner);
        }
        self.message_ui.permission_cache = None;
        self.channel_sync.mark_stale(&gid);
        if role_event || member_event || ownership || resolved_event || guild_event {
            self.channel_event("member_role_changed", &serde_json::json!({"guild_id":gid}), cx);
        }
        if complete {
            self.guild_access_sync.pending.remove(&gid);
        } else {
            self.guild_access_sync.pending.insert(gid.clone());
            if self.server.as_ref().is_some_and(|s| {
                self.data()
                    .and_then(|d| d.guilds.get(s.guild))
                    .is_some_and(|g| g.id == gid)
            }) || self.rail_menu_open(&gid)
            {
                self.queue_guild_permission_refresh(&gid, cx);
            }
        }
        self.refresh_rail_permissions(cx);
        true
    }
    pub(crate) fn resolved_guild_access(&self, guild: &str) -> GuildAccess {
        let Some(data) = self.data() else {
            return GuildAccess::default();
        };
        if !data.guilds.iter().any(|g| g.id == guild) {
            return GuildAccess::default();
        }
        if let Some(row) = self.stores.permissions.get(guild) {
            return permissions::response_access(row);
        }
        let ready = self
            .guild_rows
            .get(guild)
            .map(|row| permissions::guild_access(row, &data.me.id.to_string()));
        let summary = data.guilds.iter().find(|g| g.id == guild);
        ready.unwrap_or_else(|| GuildAccess {
            bits: summary
                .and_then(|g| g.permissions.as_deref())
                .and_then(|text| permissions::mask(&Value::String(text.to_owned())))
                .unwrap_or(0),
            owner: summary.is_some_and(|g| g.is_owner == Some(true)),
            owner_bypass: false,
        })
    }
}
