use super::*;

impl HomeView {
    pub(crate) fn ss_roles_dirty(&self, cx: &Context<Self>) -> bool {
        let Some(rs) = self.server_settings.as_ref().and_then(|s| s.roles.as_ref()) else {
            return false;
        };
        if let (Some(working), Some(original)) = (&rs.reordering, &rs.roles) {
            if working.iter().map(|r| &r.id).ne(original.iter().map(|r| &r.id)) {
                return true;
            }
        }
        rs.form.as_ref().is_some_and(|f| {
            let (name, color, permissions, hoist, mentionable, default, primary) = match &f.orig {
                Some(r) => (
                    r.name.as_str(),
                    r.color_hex(),
                    r.permissions,
                    r.hoist,
                    r.mentionable,
                    r.is_default,
                    r.is_primary,
                ),
                None => ("", 0x5865F2, 0, false, false, false, false),
            };
            f.icon_dirty()
                || f.name.read(cx).text() != name
                || f.color != color
                || f.permissions != permissions
                || f.hoist != hoist
                || f.mentionable != mentionable
                || f.is_default != default
                || f.is_primary != primary
        })
    }

    pub(crate) fn ss_roles_saving(&self) -> bool {
        self.server_settings
            .as_ref()
            .and_then(|s| s.roles.as_ref())
            .is_some_and(|r| r.reorder_saving || r.form.as_ref().is_some_and(|f| f.saving || f.deleting))
    }

    pub(crate) fn ss_roles_save(&mut self, cx: &mut Context<Self>) {
        if self
            .server_settings
            .as_ref()
            .and_then(|s| s.roles.as_ref())
            .is_some_and(|r| r.reordering.is_some())
        {
            self.ss_role_reorder_save(cx);
        } else {
            self.ss_role_save(cx);
        }
    }

    pub(crate) fn ss_roles_reset(&mut self, cx: &mut Context<Self>) {
        if self.ss_roles_saving() {
            return;
        }
        let Some(rs) = self.server_settings.as_mut().and_then(|s| s.roles.as_mut()) else {
            return;
        };
        if let Some(f) = rs.form.as_mut() {
            let base = f.orig.clone().unwrap_or(Role {
                icon: None,
                id: String::new(),
                name: String::new(),
                color: 0x5865F2,
                permissions: 0,
                position: 0,
                hoist: false,
                mentionable: false,
                is_default: false,
                is_primary: false,
            });
            f.name.update(cx, |input, cx| input.set_text(&base.name, cx));
            f.color = base.color_hex();
            f.icon = base.icon;
            f.icon_upload = None;
            f.icon_request = 0;
            f.permissions = base.permissions;
            f.hoist = base.hoist;
            f.mentionable = base.mentionable;
            f.is_default = base.is_default;
            f.is_primary = base.is_primary;
        } else {
            rs.reordering = None;
        }
        cx.notify();
    }

    /// Keep the open role list/form aligned with the same gateway events as React.
    pub(crate) fn ss_role_event(&mut self, kind: &str, data: &serde_json::Value, cx: &mut Context<Self>) -> bool {
        if !matches!(
            kind,
            "role_created" | "role_updated" | "role_deleted" | "role_create" | "role_update" | "role_delete"
        ) {
            return false;
        }
        let Some(guild) = crate::wire::id(&data["guild_id"]) else {
            return false;
        };
        let Some(rs) = self
            .server_settings
            .as_mut()
            .filter(|s| s.guild_id == guild)
            .and_then(|s| s.roles.as_mut())
        else {
            return false;
        };
        let patch = data
            .get("role")
            .filter(|r| r.is_object())
            .or_else(|| data.get("changes").filter(|r| r.is_object()))
            .unwrap_or(data);
        let Some(id) = crate::wire::id(&data["role_id"]).or_else(|| crate::wire::id(&patch["id"])) else {
            return false;
        };
        rs.request = crate::navigation::next_request_epoch();
        if kind.ends_with("deleted") || kind.ends_with("delete") {
            if let Some(rows) = rs.roles.as_mut() {
                rows.retain(|r| r.id != id);
            }
            if let Some(rows) = rs.reordering.as_mut() {
                rows.retain(|r| r.id != id);
            }
            if rs.form.as_ref().is_some_and(|f| f.editing_id.as_ref() == Some(&id)) {
                rs.form = None;
            }
            if rs.confirm_delete.as_ref() == Some(&id) {
                rs.confirm_delete = None;
            }
        } else {
            let rows = rs.roles.get_or_insert_with(Vec::new);
            if patch["is_primary"] == true {
                for role in rows.iter_mut() {
                    role.is_primary = role.id == id;
                }
            }
            let base = rows.iter().find(|r| r.id == id).cloned();
            let mut role = base.unwrap_or(Role {
                icon: None,
                id: id.clone(),
                name: String::new(),
                color: 0,
                position: rows.len() as i64,
                permissions: 0,
                hoist: false,
                mentionable: false,
                is_default: false,
                is_primary: false,
            });
            let icon_changed = patch.get("unicode_emoji").is_some() || patch.get("icon_url").is_some();
            if icon_changed {
                role.icon = RoleIcon::new(patch["unicode_emoji"].as_str(), patch["icon_url"].as_str());
            }
            if let Some(v) = patch["name"].as_str() {
                role.name = crate::server_settings::decode_entities(v);
            }
            if let Some(v) = crate::permissions::mask(&patch["color"]) {
                role.color = v as i64;
            }
            if let Some(v) = crate::permissions::mask(&patch["permissions"]) {
                role.permissions = v;
            }
            if let Some(v) = patch["position"].as_i64() {
                role.position = v;
            }
            if let Some(v) = patch["hoist"].as_bool() {
                role.hoist = v;
            }
            if let Some(v) = patch["mentionable"].as_bool() {
                role.mentionable = v;
            }
            if let Some(v) = patch["is_default"].as_bool() {
                role.is_default = v;
            }
            if let Some(v) = patch["is_primary"].as_bool() {
                role.is_primary = v;
            }
            if let Some(row) = rows.iter_mut().find(|r| r.id == id) {
                *row = role.clone();
            } else {
                rows.push(role.clone());
            }
            if let Some(f) = rs.form.as_mut().filter(|f| f.editing_id.as_ref() == Some(&id)) {
                // React resets only fields carried by this event, preserving unrelated draft edits.
                if patch.get("name").is_some() {
                    f.name.update(cx, |input, cx| input.set_text(&role.name, cx));
                }
                if patch.get("color").is_some() {
                    f.color = role.color_hex();
                }
                if patch.get("permissions").is_some() {
                    f.permissions = role.permissions;
                }
                if patch.get("hoist").is_some() {
                    f.hoist = role.hoist;
                }
                if patch.get("mentionable").is_some() {
                    f.mentionable = role.mentionable;
                }
                if patch.get("is_default").is_some() {
                    f.is_default = role.is_default;
                }
                if patch.get("is_primary").is_some() {
                    f.is_primary = role.is_primary;
                }
                if icon_changed && !f.icon_dirty() { f.icon = role.icon.clone(); }
                f.orig = Some(role);
            }
        }
        cx.notify();
        true
    }
}
