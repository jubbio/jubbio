//! Role tools are part of the normal role edit form. Server authority is
//! rechecked on entry, on a draft change and just before submitting.
use super::*;
use crate::server_settings_roles::RoleForm;
use crate::server_settings_perms as perms;

impl HomeView {
    pub(super) fn admin_owner(&self) -> Option<&Tools> {
        let guild = &self.server_settings.as_ref()?.guild_id;
        self.admin_for(guild)
            .filter(|t| t.owner && self.resolved_guild_access(guild).owner)
    }

    fn role_safety(&self) -> HashMap<String, Safety> {
        self.server_settings.as_ref()
            .and_then(|s| s.roles.as_ref())
            .and_then(|r| r.roles.as_deref())
            .unwrap_or_default().iter()
            .map(|r| (r.id.clone(), Safety { default: r.is_default, bits: r.permissions }))
            .collect()
    }

    pub(super) fn role_display_tools(&self) -> Option<&Tools> {
        // Only a non-addressable, offline QA guild can supply mock display data.
        // Neither the persistence path nor the access resolver uses this branch.
        #[cfg(debug_assertions)]
        if self.role_fixture_open() { return self.guild_admin_tools.data.as_ref(); }
        self.admin_owner()
    }

    #[cfg(debug_assertions)]
    pub(super) fn role_fixture_open(&self) -> bool {
        self.guild_admin_tools.guild == "qa-guild"
            && self.server_settings.as_ref().is_some_and(|s| s.guild_id == "qa-guild")
            && self.guild_admin_tools.data.is_some()
    }

    #[cfg(debug_assertions)]
    pub(crate) fn install_role_fixture(&mut self, roles: &[crate::server_settings_roles::Role]) {
        let account = self.data().map_or(0, |d| d.me.id);
        let roles = roles.iter().map(|r| Role {
            id: r.id.clone(), name: r.name.clone(), position: r.position, slowmode_exempt: false,
            requires_2fa: r.position == 1,
            secondary_color: (r.position == 1).then_some(0xa78bfa), fuel_assignment: r.position == 4,
            grants: (r.position == 1).then(|| vec!["102".to_owned()]),
        }).collect();
        self.guild_admin_tools = State {
            guild: "qa-guild".to_owned(), account,
            data: Some(Tools {
                roles, owner: true, assignable: HashMap::new(), slowmode_exempt: false,
                rooms: vec![Room {
                    id: "483".into(), name: "atölye".into(), kind: "voice".into(),
                    admitted: false, is_nsfw: false, admission_ms: None,
                }],
                settings: Preferences { join_assurance: 2, owner_installs_only: true, emoji_copy_enabled: false, widget_invite: "Studio48".into() },
            }),
            ..Default::default()
        };
    }

    pub(crate) fn sync_role_draft(&mut self) {
        let Some(form) = self.server_settings.as_ref().and_then(|s| s.roles.as_ref()?.form.as_ref()) else { return };
        let Some(id) = form.editing_id.as_deref().filter(|_| !form.saving) else { return };
        let source = self.role_display_tools().and_then(|t| t.role(id))
            .filter(|r| r.position > 0 && r.name != "all").cloned();
        let known = self.guild_admin_tools.data.is_some();
        let Some(form) = self.server_settings.as_mut().and_then(|s| s.roles.as_mut()?.form.as_mut()) else { return };
        if let Some(source) = source {
            if let Some(draft) = form.options.as_mut() {
                draft.synchronize(&source);
            } else {
                form.options = Some(RoleDraft::new(&source));
            }
        } else if known {
            // Once the user loses ownership, no hidden draft may be submitted.
            form.options = None;
        }
        // A secondary picker belongs to the owner draft. A revocation or
        // a remote reset must not leave its input editing the primary color.
        if form.picking_secondary && form.options.as_ref().and_then(|d| d.value.secondary_color).is_none() {
            form.color_picker = None;
            form.picking_secondary = false;
        }
    }

    pub(crate) fn role_draft_visible(&self, form: &RoleForm) -> bool {
        #[cfg(debug_assertions)]
        if self.role_fixture_open() { return form.options.is_some(); }
        self.tools_online() && form.options.as_ref().is_some_and(|draft| {
            Some(&draft.value.id) == form.editing_id.as_ref()
                && self.admin_owner().and_then(|t| t.role(&draft.value.id)).is_some()
        })
    }

    pub(crate) fn role_tools_status(&self, form: &RoleForm, cx: &mut Context<Self>) -> Option<AnyElement> {
        #[cfg(debug_assertions)]
        if self.role_fixture_open() { return None; }
        let settings = self.server_settings.as_ref()?;
        let id = form.editing_id.as_ref()?;
        if form.orig.as_ref().is_none_or(|r| r.position <= 0) || !self.resolved_guild_access(&settings.guild_id).owner {
            return None;
        }
        if !self.tools_online() {
            return Some(note(tr("common.offline")).into_any_element());
        }
        if self.guild_admin_tools.loading {
            return Some(note(tr("common.loading")).into_any_element());
        }
        if self.guild_admin_tools.failure || self.admin_owner().is_none_or(|t| t.role(id).is_none()) {
            return Some(row().child(note(tr("guildTools.configError")).text_color(Theme::status_error()))
                .child(button("role-retry", tr("common.retry"), false, |this,cx| {
                    this.refresh_guild_admin_tools(cx);
                    cx.notify();
                }, cx)).into_any_element());
        }
        None
    }

    pub(crate) fn fuel_reason(form: &RoleForm, draft: &RoleDraft) -> Option<String> {
        let safety = Safety { bits: form.permissions, default: form.is_default };
        let mut blockers = Vec::new();
        if safety.default {
            blockers.push(tr("roles.isDefaultTitle").to_owned());
        }
        blockers.extend(safety.blocked_bits().filter_map(|mask| {
            perms::PERMS.iter().find(|p| p.bit == mask).map(perms::label)
        }));
        let mut reasons = Vec::new();
        if !blockers.is_empty() {
            reasons.push(translate("guildTools.fuelDisabled", &[("settings", &blockers.join(", "))]));
        }
        if draft.value.grants.as_ref().is_some_and(|ids| !ids.is_empty()) {
            let section = format!("{} → {}", tr("roles.permissions"), tr("roles.catMembers"));
            reasons.push(translate("guildTools.fuelRemoveGrants", &[("section", &section)]));
        }
        (!reasons.is_empty()).then(|| reasons.join(" "))
    }

    pub(crate) fn check_role_draft(&self, form: &RoleForm) -> Result<(),String> {
        let Some(draft) = form.options.as_ref() else { return Ok(()) };
        if draft.value.fuel_assignment {
            if let Some(reason) = Self::fuel_reason(form, draft) { return Err(reason); }
        }
        if !draft.dirty() { return Ok(()); }
        let mut safety = self.role_safety();
        safety.insert(draft.value.id.clone(), Safety { bits: form.permissions, default: form.is_default });
        if !self.role_draft_visible(form) || !self.admin_owner().is_some_and(|t| {
            t.role(&draft.value.id) == Some(&draft.base) && t.validate_role(&draft.value, &safety)
        }) {
            return Err(tr("guildTools.roleError").to_owned());
        }
        Ok(())
    }

    pub(crate) fn role_targets(&self, draft: &RoleDraft) -> (Vec<String>, Vec<&'static str>) {
        let Some(data) = self.role_display_tools() else { return (Vec::new(), Vec::new()) };
        let (targets, hints) = data.grant_options(&draft.value, &self.role_safety());
        (targets.into_iter().map(|r| r.id.clone()).collect(), hints)
    }

    pub(crate) fn acknowledge_role_settings(&mut self, draft: &RoleDraft, cx: &mut Context<Self>) {
        if let Some(data) = self.guild_admin_tools.data.as_mut().filter(|t| t.owner) {
            if let Some(role) = data.roles.iter_mut().find(|r| r.id == draft.value.id) {
                // Commit only the fields delivered by this request. A simultaneous reorder
                // or rename may already have updated the rest of the catalog.
                role.requires_2fa = draft.value.requires_2fa;
                role.slowmode_exempt = draft.value.slowmode_exempt;
                role.fuel_assignment = draft.value.fuel_assignment;
                role.secondary_color = draft.value.secondary_color;
                role.grants.clone_from(&draft.value.grants);
            }
        }
        self.refresh_guild_admin_tools(cx);
    }
}
