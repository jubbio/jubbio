use super::*;

/// Automatic and manual grants share member_role_changed. A partial payload
/// must never be interpreted as the removal of a role.
fn role_membership(event: &serde_json::Value, role: &str) -> Option<(i64, bool)> {
    let user = crate::wire::uint(&event["user_id"]).filter(|n| (1..=9_007_199_254_740_991).contains(n))?;
    let roles = event["member"]["roles"].as_array()?;
    let mut assigned = false;
    for entry in roles {
        let value = entry.get("id").filter(|id| !id.is_null()).or_else(|| entry.get("role_id")).unwrap_or(entry);
        assigned |= crate::wire::id(value)? == role;
    }
    Some((user as i64, assigned))
}

#[cfg(test)]
#[test]
fn automatic_member_roles_require_complete_snapshots_and_accept_both_id_fields() {
    use serde_json::json;
    let event = |roles| json!({"user_id":"28", "member":{"roles": roles}});
    for roles in [json!([39,"40"]), json!([{"id":"40"}]), json!([{"role_id":40}])] {
        assert_eq!(role_membership(&event(roles), "40"), Some((28, true)));
    }
    assert_eq!(role_membership(&event(json!([])), "40"), Some((28, false)));
    assert_eq!(role_membership(&event(json!(["39"])), "40"), Some((28, false)));
    for roles in [json!(null), json!(["40",{}]), json!([{"id":""}]), json!(["40", null])] {
        assert!(role_membership(&event(roles), "40").is_none());
    }
    for user in [json!(0), json!(-1), json!("9007199254740992"), json!("12.5")] {
        assert!(role_membership(&json!({"user_id":user, "member":{"roles":[]}}), "40").is_none());
    }
}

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
            let (name, color, permissions, hoist, mentionable, default) = match &f.orig {
                Some(r) => (
                    r.name.as_str(),
                    r.color_hex(),
                    r.permissions,
                    r.hoist,
                    r.mentionable,
                    r.is_default,
                ),
                None => ("", 0x5865F2, 0, false, false, false),
            };
            f.options.as_ref().is_some_and(RoleDraft::dirty)
                || f.icon_dirty()
                || f.name.read(cx).text() != name
                || f.color != color
                || f.permissions != permissions
                || f.hoist != hoist
                || f.mentionable != mentionable
                || f.is_default != default
        })
    }

    pub(crate) fn ss_roles_saving(&self) -> bool {
        self.server_settings
            .as_ref()
            .and_then(|s| s.roles.as_ref())
            .is_some_and(|r| r.reorder_saving || r.deleting.is_some() || r.form.as_ref().is_some_and(|f| f.saving || f.deleting))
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
            });
            f.name.update(cx, |input, cx| input.set_text(&base.name, cx));
            f.color = base.color_hex();
            if let Some(options) = f.options.as_mut() { options.reset(); }
            f.color_picker = None;
            f.picking_secondary = false;
            f.icon = base.icon;
            f.icon_upload = None;
            f.icon_request = 0;
            f.permissions = base.permissions;
            f.hoist = base.hoist;
            f.mentionable = base.mentionable;
            f.is_default = base.is_default;
        } else {
            rs.reordering = None;
        }
        cx.notify();
    }

    /// Keep the open role list/form aligned with the same gateway events as React.
    pub(crate) fn ss_role_event(&mut self, kind: &str, data: &serde_json::Value, cx: &mut Context<Self>) -> bool {
        if !matches!(
            kind,
            "member_role_changed" | "role_created" | "role_updated" | "role_deleted" | "role_create" | "role_update" | "role_delete"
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
        if kind == "member_role_changed" {
            let Some(form) = rs.form.as_mut() else { return false };
            let Some(id) = form.editing_id.clone() else { return false };
            let Some((uid, assigned)) = role_membership(data, &id) else { return false };
            if form.members_refresh_queued != 0 || form.members_refresh_pending { return false; }
            if form.members_loading {
                form.members_refresh_pending = true;
                return true;
            }
            let Some(rows) = &form.members else { return false };
            if rows.iter().any(|member| member.user_id == uid) == assigned { return false; }
            if form.tab != "members" {
                form.members = None;
                form.members_error = false;
                return true;
            }
            // Keep the current list visible and batch a burst of fuel assignments.
            let token = crate::navigation::next_request_epoch();
            form.members_refresh_queued = token;
            cx.spawn(async move |this, cx| {
                gpui::Timer::after(std::time::Duration::from_millis(150)).await;
                let _ = this.update(cx, |this, cx| {
                    let Some(form) = this.ss_role_form_mut()
                        .filter(|f| f.members_refresh_queued == token && f.editing_id.as_ref() == Some(&id))
                    else { return };
                    form.members_refresh_queued = 0;
                    if form.tab == "members" {
                        this.ss_role_load_members(id, cx);
                    } else {
                        form.members = None;
                        form.members_error = false;
                    }
                });
            }).detach();
            return true;
        }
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
                if icon_changed && !f.icon_dirty() { f.icon = role.icon.clone(); }
                f.orig = Some(role);
            }
        }
        cx.notify();
        true
    }
}
