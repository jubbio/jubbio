//! Role management tab of the server settings panel
//! (`components/app/server/settings/RoleManagement.tsx` + `RoleList`, `RoleListItem`, `RoleCard`,
//! `RoleEditForm`, `RoleGeneralSettings`, `RolePermissionsSettings`, `RoleMembersManagement`,
//! `RoleSettingItem`, `PermissionManager`).
//!
//! Two views, like React: a LIST of the guild's roles (with a "create role" button), and an EDIT
//! view for one role with three sub-tabs — General (name, colour, hoist/mentionable/default
//! toggles), Permissions (the grouped permission matrix with a granted-badges summary and an
//! ADMINISTRATOR master switch), and Members (the role's members, with assign/remove). All backed by
//! the guild-role REST calls. The `@all` role (position 0) cannot be renamed/recoloured/deleted and
//! has no Members tab, matching React.
//!
//! Reordering uses move-up / move-down buttons (the web drags rows); the list shows roles
//! top-to-bottom by position like React's read view.
use crate::home::HomeView;
use crate::guild_admin_tools::{RoleDraft, RoleUpdate};
use crate::input::{Edited, TextInput};
use crate::rest::guilds::{CreateRolePayload, GetGuildRolesResponseRolesItem, GuildMemberListItem, UpdateRolePayload};
use crate::server_settings_perms as perms;
use crate::theme::{alpha, tw, Theme};
use crate::ui::icon;
use gpui::{div, prelude::*, px, AnyElement, Context, Entity, FontWeight, Rgba, SharedString, Window};
mod edit;
mod list;
mod hooks;
mod icons;
mod settings;
pub(crate) use icons::{role_gif_description, role_icon_limits, RoleIcon};
pub use edit::{BulkRemove, MemberAssigner};

const ROLE_NAME_MAX: usize = 32;
const PRESET_COLORS: &[u32] = &[
    0x5865F2, 0xED4245, 0xFEE75C, 0x57F287, 0xEB459E, 0xF47B67, 0xE67E22, 0x1ABC9C, 0x3498DB, 0x9B59B6, 0xE91E63,
    0x607D8B,
];

/// One role as held in the list (React `Role`).
#[derive(Clone)]
pub struct Role {
    pub icon: Option<RoleIcon>,
    pub id: String,
    pub name: String,
    pub color: i64,
    pub position: i64,
    pub permissions: u64,
    pub hoist: bool,
    pub mentionable: bool,
    pub is_default: bool,
}

impl Role {
    fn from_api(r: &GetGuildRolesResponseRolesItem) -> Self {
        Self {
            icon: RoleIcon::new(r.unicode_emoji.as_deref(), r.icon_url.as_deref()),
            id: r.id.clone(),
            name: crate::server_settings::decode_entities(&r.name),
            color: r.color,
            position: r.position,
            permissions: r.permissions as u64,
            hoist: r.hoist,
            mentionable: r.mentionable,
            is_default: r.is_default,
        }
    }
    /// Colour as `#RRGGBB`, `@all` (0) shows slate-600 like React.
    fn color_hex(&self) -> u32 {
        if self.color == 0 {
            0x64748B
        } else {
            self.color as u32
        }
    }
    fn is_all(&self) -> bool {
        self.position == 0 || matches!(self.name.as_str(), "all" | "@all" | "@everyone")
    }
}

/// Editing-form state (React `formState` + `rolePermissions`).
pub struct RoleForm {
    pub options: Option<RoleDraft>,
    pub picking_secondary: bool,
    pub icon: Option<RoleIcon>,
    pub icon_upload: Option<icons::RoleIconUpload>,
    pub icon_request: u64,
    pub editing_id: Option<String>, // None = creating
    pub name: Entity<TextInput>,
    pub color: u32,
    pub hoist: bool,
    pub mentionable: bool,
    pub is_default: bool,
    pub permissions: u64,
    pub tab: &'static str, // general | permissions | members
    pub saving: bool,
    pub deleting: bool,
    /// Original values of the role being edited, to compute dirty / send only changed fields.
    pub orig: Option<Role>,
    // Members sub-tab
    pub members: Option<Vec<GuildMemberListItem>>,
    /// The page shown by the pager (the list itself is whole, like the web's).
    pub members_page: i64,
    pub members_loading: bool,
    pub members_error: bool,
    pub members_refresh_pending: bool,
    pub members_refresh_queued: u64,
    pub member_assigner: Option<MemberAssigner>,
    pub remove_member: Option<GuildMemberListItem>,
    pub removing: bool,
    pub bulk_remove: Option<BulkRemove>,
    /// The colour picker popover: where it opened and its hex box.
    pub color_picker: Option<(gpui::Point<gpui::Pixels>, Entity<TextInput>)>,
    /// The hue of the picker (a grey has none of its own).
    pub color_hue: f32,
    pub perm_search: Entity<TextInput>,
    pub perm_scroll: gpui::ScrollHandle,
}

/// Role tab state (`Some` while the Roles tab has been opened at least once).
pub struct RolesState {
    pub roles: Option<Vec<Role>>, // None = loading
    pub form: Option<RoleForm>,   // Some = in create/edit view
    pub confirm_delete: Option<String>,
    pub deleting: Option<String>,
    /// Reorder mode working copy (React `isReordering` + `reorderedRoles`); `None` = normal list.
    pub reordering: Option<Vec<Role>>,
    pub reorder_saving: bool,
    pub error: Option<String>,
    pub request: u64,
    /// The search box of the list and the role whose id was just copied.
    pub search: Entity<TextInput>,
    pub search_open: bool,
    pub copied: Option<String>,
    copy_request: u64,
}

impl RolesState {
    pub fn new(search: Entity<TextInput>) -> Self {
        Self {
            roles: None,
            form: None,
            confirm_delete: None,
            deleting: None,
            reordering: None,
            reorder_saving: false,
            error: None,
            request: 0,
            search,
            search_open: false,
            copied: None,
            copy_request: 0,
        }
    }
}

impl HomeView {
    #[cfg(debug_assertions)]
    pub(crate) fn ss_role_preview_fixture(&mut self, tab: &'static str, cx: &mut Context<Self>) {
        if self.server_settings.as_ref().is_none_or(|s| s.guild_id != "qa-guild") { return; }
        self.ss_roles_ensure_loaded(cx);
        let tab = tab.strip_prefix("roles-").unwrap_or(tab);
        let role = |position: i64, name: &str, color: i64, permissions: u64| Role {
            icon: None, id: (100 + position).to_string(), name: name.to_owned(), color, permissions,
            position, hoist: position == 1, mentionable: position == 1, is_default: position == 0,
        };
        let roles = vec![
            role(0, "all", 0, 1024),
            role(1, "Topluluk rehberi", 0x5865f2, 1024 | 2048 | 65536),
            role(2, "Tasarım ekibi", 0x57f287, 1024),
            role(3, "Etkinlik katılımcısı", 0xf47b67, 1024),
            role(4, "Yakıt destekçisi", 0x3498db, 1024),
        ];
        self.install_role_fixture(&roles);
        let selected = roles[1].clone();
        let settings = self.server_settings.as_mut().unwrap();
        settings.active = "roles";
        let rs = settings.roles.as_mut().unwrap();
        rs.request = crate::navigation::next_request_epoch();
        rs.roles = Some(roles);
        rs.form = None;
        match tab {
            "install" => {
                settings.active = "general";
                settings.content_scroll.set_offset(gpui::point(px(0.), px(-1280.)));
            }
            "assurance" => settings.active = "community",
            "new" => self.ss_role_open_create(cx),
            "general" | "permissions" | "grants" | "mfa" | "fuel" | "manage" => {
                self.ss_role_open_edit(selected, cx);
                self.sync_role_draft();
                let form = self.ss_role_form_mut().unwrap();
                if tab == "fuel" {
                    if let Some(d) = &mut form.options {
                        d.value.grants = None;
                        d.value.fuel_assignment = true;
                    }
                }
                if !matches!(tab, "general" | "fuel") {
                    form.tab = "permissions";
                    if tab == "manage" { form.permissions |= crate::permissions::MANAGE_ROLES; }
                    if tab == "grants" || tab == "mfa" {
                        let query = if tab == "mfa" { "2FA" } else { crate::i18n::tr("guildTools.delegation") };
                        form.perm_search.update(cx, |field, cx| field.set_text(query, cx));
                    }
                }
            }
            "loading" => rs.roles = None,
            "error" => rs.error = Some(crate::i18n::tr("server.operationFailed").to_owned()),
            _ => {}
        }
        cx.notify();
    }

    /// Lazily initialises role state and kicks off the role load the first time the Roles tab opens.
    pub(crate) fn ss_roles_ensure_loaded(&mut self, cx: &mut Context<Self>) {
        let Some(state) = self.server_settings.as_mut() else {
            return;
        };
        if state.roles.is_none() {
            let search = cx.new(|cx| TextInput::new(crate::i18n::tr("roles.searchRole"), false, cx).with_placeholder_alpha(1.0));
            cx.subscribe(&search, |_, _, _: &Edited, cx| cx.notify()).detach();
            let Some(state) = self.server_settings.as_mut() else { return };
            state.roles = Some(RolesState::new(search));
            let guild_id = state.guild_id.clone();
            #[cfg(debug_assertions)]
            if guild_id == "qa-guild" { return; }
            self.ss_load_roles(guild_id, cx);
        }
    }

    fn ss_load_roles(&mut self, guild: String, cx: &mut Context<Self>) {
        let Some(state) = self.server_settings.as_mut().filter(|s| s.guild_id == guild) else {
            return;
        };
        let instance = state.instance;
        let Some(rs) = state.roles.as_mut() else { return };
        let request = crate::navigation::next_request_epoch();
        rs.request = request;
        rs.error = None;
        let target = guild.clone();
        self.run_in_background(
            move |api| crate::rest::guilds::get_guild_roles(&api, &target),
            move |this, result, cx| {
                let Some(rs) = this
                    .server_settings
                    .as_mut()
                    .filter(|s| s.guild_id == guild && s.instance == instance)
                    .and_then(|s| s.roles.as_mut())
                    .filter(|r| r.request == request)
                else {
                    return;
                };
                match result {
                    Ok(response) => {
                        rs.roles = Some(response.roles.iter().map(Role::from_api).collect());
                        let roles = this.stores.guild_roles.entry(guild.clone()).or_default();
                        for role in &response.roles {
                            roles.insert(role.id.clone(), serde_json::json!(role));
                        }
                        rs.error = None;
                    }
                    Err(error) => rs.error = Some(error.message),
                }
                cx.notify();
            },
            cx,
        );
    }

    /// Opens the create-role form (React `setShowCreateForm(true)`).
    pub(crate) fn ss_role_open_create(&mut self, cx: &mut Context<Self>) {
        let extras = self.ss_role_form_extras(cx);
        let form = RoleForm {
            options: None,
            picking_secondary: false,
            icon: None,
            icon_upload: None,
            icon_request: 0,
            editing_id: None,
            name: self.ss_role_name_input("", cx),
            color: 0x5865F2,
            hoist: false,
            mentionable: false,
            is_default: false,
            permissions: 0,
            tab: "general",
            saving: false,
            deleting: false,
            orig: None,
            members: None,
            members_page: 1,
            members_loading: false,
            members_error: false,
            members_refresh_pending: false,
            members_refresh_queued: 0,
            member_assigner: None,
            remove_member: None,
            removing: false,
            bulk_remove: None,
            color_picker: None,
            color_hue: 0.0,
            perm_search: extras.0,
            perm_scroll: extras.1,
        };
        if let Some(rs) = self.server_settings.as_mut().and_then(|s| s.roles.as_mut()) {
            rs.form = Some(form);
            cx.notify();
        }
    }

    /// Opens the edit form for `role`.
    fn ss_role_open_edit(&mut self, role: Role, cx: &mut Context<Self>) {
        let extras = self.ss_role_form_extras(cx);
        let form = RoleForm {
            options: None,
            picking_secondary: false,
            icon: role.icon.clone(),
            icon_upload: None,
            icon_request: 0,
            editing_id: Some(role.id.clone()),
            name: self.ss_role_name_input(&role.name, cx),
            color: role.color_hex(),
            hoist: role.hoist,
            mentionable: role.mentionable,
            is_default: role.is_default,
            permissions: role.permissions,
            tab: "general",
            saving: false,
            deleting: false,
            orig: Some(role),
            members: None,
            members_page: 1,
            members_loading: false,
            members_error: false,
            members_refresh_pending: false,
            members_refresh_queued: 0,
            member_assigner: None,
            remove_member: None,
            removing: false,
            bulk_remove: None,
            color_picker: None,
            color_hue: 0.0,
            perm_search: extras.0,
            perm_scroll: extras.1,
        };
        if let Some(rs) = self.server_settings.as_mut().and_then(|s| s.roles.as_mut()) {
            rs.form = Some(form);
            cx.notify();
        }
    }

    fn ss_role_name_input(&self, initial: &str, cx: &mut Context<Self>) -> Entity<TextInput> {
        let initial = initial.to_owned();
        let input = cx.new(|cx| {
            let mut t = TextInput::new(crate::i18n::tr("roles.roleNamePlaceholder"), false, cx)
                .with_max_len(ROLE_NAME_MAX)
                .with_placeholder_alpha(1.0);
            t.set_text(&initial, cx);
            t
        });
        cx.subscribe(&input, |this, _, _: &Edited, cx| {
            if this.server_settings.is_some() {
                cx.notify();
            }
        })
        .detach();
        input
    }

    fn ss_role_close_form(&mut self, cx: &mut Context<Self>) {
        if self.ss_roles_dirty(cx) || self.ss_roles_saving() {
            self.ss_block_navigation(cx);
            return;
        }
        if let Some(rs) = self.server_settings.as_mut().and_then(|s| s.roles.as_mut()) {
            rs.form = None;
            cx.notify();
        }
    }

    /// Save the fields and the owner settings in the order required by the service.
    /// The first write can succeed while the second fails, so each has its own receipt.
    pub(crate) fn ss_role_save(&mut self, cx: &mut Context<Self>) {
        self.sync_role_draft();
        let Some(ss) = self.server_settings.as_ref().filter(|s| s.active == "roles") else { return };
        let Some(rs) = ss.roles.as_ref() else { return };
        let Some(form) = rs.form.as_ref().filter(|f| !f.saving && !f.deleting) else { return };
        let (guild_id, instance) = (ss.guild_id.clone(), ss.instance);
        let input = form.name.entity_id();
        if !self.resolved_guild_access(&guild_id).has(crate::permissions::MANAGE_ROLES) { return; }
        let name = form.name.read(cx).text().trim().to_owned();
        if name.is_empty() || name.encode_utf16().count() > ROLE_NAME_MAX {
            self.toast(crate::auth::ToastKind::Error, crate::i18n::tr("roles.roleName"), crate::i18n::tr("roles.roleNameDescription"), cx);
            return;
        }
        if let Err(reason) = self.check_role_draft(form) {
            self.toast(crate::auth::ToastKind::Error, &reason, "", cx);
            return;
        }
        let editing_id = form.editing_id.clone();
        let role_count = rs.roles.as_ref().map_or(0, Vec::len);
        let (unicode_emoji, icon) = form.icon_changes();
        let changed_icon = icon.is_some() || unicode_emoji.is_some();
        let draft = form.options.clone();
        let mut submitted = Role {
            id: editing_id.clone().unwrap_or_default(),
            name,
            color: form.color as i64,
            permissions: form.permissions,
            hoist: form.hoist,
            mentionable: form.mentionable,
            is_default: form.is_default,
            position: form.orig.as_ref().map_or(role_count as i64, |r| r.position),
            icon: form.icon.clone(),
        };
        let mut fields = UpdateRolePayload { unicode_emoji, icon, ..Default::default() };
        if let Some(orig) = &form.orig {
            if !orig.is_all() {
                fields.name = (orig.name != submitted.name).then(|| submitted.name.clone());
                fields.color = (orig.color_hex() != form.color).then_some(submitted.color);
                fields.hoist = (orig.hoist != form.hoist).then_some(form.hoist);
                fields.is_default = (orig.is_default != form.is_default).then_some(form.is_default);
            }
            fields.permissions = (orig.permissions != form.permissions).then_some(form.permissions as i64);
            fields.mentionable = (orig.mentionable != form.mentionable).then_some(form.mentionable);
            if fields.color.is_none() { submitted.color = orig.color; }
        }
        let fields_changed = changed_icon || fields.name.is_some() || fields.color.is_some() || fields.hoist.is_some()
            || fields.is_default.is_some() || fields.permissions.is_some() || fields.mentionable.is_some();
        let steps = RoleDraft::steps(draft.as_ref(), fields_changed);
        if editing_id.is_some() && steps.is_empty() { return; }
        let creating = editing_id.is_none();
        let target = guild_id.clone();
        let submitted_fields = submitted.clone();
        let settings = draft.as_ref().filter(|d| d.dirty()).map(RoleDraft::payload);
        if let Some(form) = self.ss_role_form_mut() { form.saving = true; }
        cx.notify();
        self.run_in_background(
            move |api| {
                let Some(id) = editing_id else {
                    let payload = CreateRolePayload {
                        unicode_emoji: fields.unicode_emoji,
                        icon: fields.icon,
                        name: submitted_fields.name,
                        color: submitted_fields.color,
                        permissions: submitted_fields.permissions as i64,
                        position: Some(role_count as i64),
                        hoist: submitted_fields.hoist.then_some(true),
                        mentionable: submitted_fields.mentionable.then_some(true),
                        is_default: submitted_fields.is_default.then_some(true),
                        ..Default::default()
                    };
                    let saved = crate::rest::guilds::create_guild_role(&api, &target, &payload)?;
                    return Ok((Some(saved.role), false, None));
                };
                let mut saved = None;
                let mut settings_saved = false;
                for step in steps {
                    let result = match step {
                        RoleUpdate::Fields => crate::rest::guilds::update_guild_role(&api, &target, &id, &fields)
                            .map(|response| saved = Some(response.role)),
                        RoleUpdate::Settings => api.silent_json::<serde_json::Value>(
                            reqwest::Method::PUT,
                            &format!("/api/v1/guilds/{target}/tools/roles/{id}"),
                            settings.as_ref(),
                        ).map(|_| settings_saved = true),
                    };
                    if let Err(error) = result {
                        return Ok((saved, settings_saved, Some((step, error))));
                    }
                }
                Ok((saved, settings_saved, None))
            },
            move |this, result, cx| {
                let Some(rs) = this.server_settings.as_mut()
                    .filter(|s| s.guild_id == guild_id && s.instance == instance)
                    .and_then(|s| s.roles.as_mut()) else { return };
                let Some(form) = rs.form.as_mut().filter(|f| f.name.entity_id() == input) else { return };
                form.saving = false;
                let (saved, settings_saved, error) = result.unwrap_or_else(|error| (None, false, Some((RoleUpdate::Fields, error))));
                if creating && error.is_none() {
                    rs.form = None;
                    this.ss_load_roles(guild_id, cx);
                    this.refresh_guild_admin_tools(cx);
                    cx.notify();
                    return;
                }
                if let Some(role) = saved {
                    if changed_icon {
                        submitted.icon = RoleIcon::new(role.unicode_emoji.as_deref(), role.icon_url.as_deref());
                        form.icon = submitted.icon.clone();
                        form.icon_upload = None;
                    }
                    if form.name.read(cx).text().trim() == submitted.name && form.name.read(cx).text() != submitted.name {
                        form.name.update(cx, |field, cx| field.set_text(&submitted.name, cx));
                    }
                    if let Some(row) = rs.roles.as_mut().and_then(|rows| rows.iter_mut().find(|r| r.id == submitted.id)) {
                        submitted.position = row.position;
                        *row = submitted.clone();
                    }
                    form.orig = Some(submitted.clone());
                    if let Some(entry) = this.stores.guild_roles.get_mut(&guild_id).and_then(|roles| roles.get_mut(&submitted.id)) {
                        entry["name"] = serde_json::json!(submitted.name);
                        entry["color"] = serde_json::json!(submitted.color);
                        entry["hoist"] = serde_json::json!(submitted.hoist);
                        entry["permissions"] = serde_json::json!(submitted.permissions);
                        entry["is_default"] = serde_json::json!(submitted.is_default);
                        entry["mentionable"] = serde_json::json!(submitted.mentionable);
                        if changed_icon {
                            entry["unicode_emoji"] = serde_json::json!(role.unicode_emoji);
                            entry["icon_url"] = serde_json::json!(role.icon_url);
                        }
                    }
                }
                if settings_saved {
                    if let Some(options) = form.options.as_mut() { options.acknowledge(); }
                    if let Some(draft) = &draft { this.acknowledge_role_settings(draft, cx); }
                }
                if let Some((step, error)) = error {
                    let key = if step == RoleUpdate::Settings && error.status == Some(400) {
                        "guildTools.roleError"
                    } else {
                        "serverSettings.save.rolesSaveFailed"
                    };
                    this.toast(crate::auth::ToastKind::Error, crate::i18n::tr(key), &error.message, cx);
                } else {
                    this.toast(crate::auth::ToastKind::Success, crate::i18n::tr("guildTools.saved"), "", cx);
                }
                cx.notify();
            }, cx,
        );
    }

    pub(crate) fn ss_role_delete(&mut self, role_id: String, cx: &mut Context<Self>) {
        let Some(state) = self.server_settings.as_ref() else {
            return;
        };
        let (guild, instance) = (state.guild_id.clone(), state.instance);
        if !self.resolved_guild_access(&guild).has(1 << 41) {
            return;
        }
        let Some(rs) = self.server_settings.as_mut().and_then(|s| s.roles.as_mut()) else {
            return;
        };
        if rs
            .roles
            .as_ref()
            .into_iter()
            .flatten()
            .any(|r| r.id == role_id && r.is_all())
        {
            return;
        }
        if rs.deleting.is_some() || rs.form.as_ref().is_some_and(|f| f.deleting || f.saving) {
            return;
        }
        rs.deleting = Some(role_id.clone());
        if let Some(form) = rs.form.as_mut() {
            form.deleting = true;
        }
        let target = guild.clone();
        let rid = role_id.clone();
        self.run_in_background(
            move |api| crate::rest::guilds::delete_guild_role(&api, &target, &rid),
            move |this, result, cx| {
                let Some(rs) = this
                    .server_settings
                    .as_mut()
                    .filter(|s| s.guild_id == guild && s.instance == instance)
                    .and_then(|s| s.roles.as_mut())
                else {
                    return;
                };
                rs.deleting = None;
                if let Some(form) = rs.form.as_mut().filter(|f| f.editing_id.as_ref() == Some(&role_id)) {
                    form.deleting = false;
                }
                match result {
                    Ok(_) => {
                        rs.confirm_delete = None;
                        if rs
                            .form
                            .as_ref()
                            .is_some_and(|f| f.editing_id.as_ref() == Some(&role_id))
                        {
                            rs.form = None;
                        }
                        this.ss_load_roles(guild, cx);
                    }
                    Err(error) => this.toast(crate::auth::ToastKind::Error, crate::i18n::tr("server.operationFailed"), &error.message, cx),
                }
                cx.notify();
            },
            cx,
        );
        cx.notify();
    }




    // ---- toggle / permission mutations ----

    fn ss_role_set_permission(&mut self, bit: u64, checked: bool, cx: &mut Context<Self>) {
        if let Some(f) = self
            .server_settings
            .as_mut()
            .and_then(|s| s.roles.as_mut())
            .and_then(|r| r.form.as_mut())
        {
            if f.saving || f.deleting { return; }
            if bit == perms::ADMINISTRATOR && checked {
                // Selecting ADMINISTRATOR clears everything else (React).
                f.permissions = perms::ADMINISTRATOR;
            } else if checked {
                f.permissions |= bit;
            } else {
                f.permissions &= !bit;
            }
            cx.notify();
        }
    }

    fn ss_role_batch_permission(&mut self, bits: &[u64], checked: bool, cx: &mut Context<Self>) {
        if let Some(f) = self
            .server_settings
            .as_mut()
            .and_then(|s| s.roles.as_mut())
            .and_then(|r| r.form.as_mut())
        {
            if f.saving || f.deleting || f.permissions & perms::ADMINISTRATOR != 0 { return; }
            for &bit in bits {
                if checked {
                    f.permissions |= bit;
                } else {
                    f.permissions &= !bit;
                }
            }
            cx.notify();
        }
    }

    // -----------------------------------------------------------------------
    // Rendering.
    // -----------------------------------------------------------------------

    /// Roles tab body — dispatches to the list or the edit form.
    pub(crate) fn ss_roles(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        self.ss_roles_ensure_loaded(cx);
        let Some(rs) = self.server_settings.as_ref().and_then(|s| s.roles.as_ref()) else {
            return div().into_any_element();
        };
        if rs.form.is_some() {
            self.sync_role_draft();
            self.ss_role_form_view(window, cx)
        } else {
            self.ss_role_list_view(window, cx)
        }
    }


    fn ss_role_reorder_start(&mut self, cx: &mut Context<Self>) {
        if let Some(rs) = self.server_settings.as_mut().and_then(|s| s.roles.as_mut()) {
            if rs.form.is_none() {
                rs.reordering = rs.roles.clone();
                cx.notify();
            }
        }
    }

    fn ss_role_reorder_cancel(&mut self, cx: &mut Context<Self>) {
        if let Some(rs) = self.server_settings.as_mut().and_then(|s| s.roles.as_mut()) {
            if !rs.reorder_saving {
                rs.reordering = None;
                cx.notify();
            }
        }
    }


    /// React `saveRoleOrder`: only roles whose index changed are sent, with `position = index`.
    fn ss_role_reorder_save(&mut self, cx: &mut Context<Self>) {
        let Some(guild_id) = self.server_settings.as_ref().map(|s| s.guild_id.clone()) else {
            return;
        };
        let instance = self.server_settings.as_ref().unwrap().instance;
        if !self.resolved_guild_access(&guild_id).has(1 << 41) {
            return;
        }
        let Some(rs) = self.server_settings.as_mut().and_then(|s| s.roles.as_mut()) else {
            return;
        };
        if rs.reorder_saving {
            return;
        }
        let (Some(working), Some(original)) = (rs.reordering.clone(), rs.roles.clone()) else {
            return;
        };
        let updates: Vec<crate::rest::guilds::ReorderGuildRolesPayloadRoleUpdates> = working
            .iter()
            .enumerate()
            .skip(1)
            .filter(|(index, role)| {
                original
                    .iter()
                    .position(|r| r.id == role.id)
                    .is_some_and(|old| old != *index)
            })
            .map(
                |(index, role)| crate::rest::guilds::ReorderGuildRolesPayloadRoleUpdates {
                    role_id: role.id.clone(),
                    position: index as i64,
                },
            )
            .collect();
        if updates.is_empty() {
            rs.reordering = None;
            cx.notify();
            return;
        }
        rs.reorder_saving = true;
        cx.notify();
        let target = guild_id.clone();
        self.run_in_background(
            move |api| {
                crate::rest::guilds::reorder_guild_roles(
                    &api,
                    &target,
                    &crate::rest::guilds::ReorderGuildRolesPayload { role_updates: updates },
                )
            },
            move |this, result, cx| {
                let Some(rs) = this
                    .server_settings
                    .as_mut()
                    .filter(|s| s.guild_id == guild_id && s.instance == instance)
                    .and_then(|s| s.roles.as_mut())
                else {
                    return;
                };
                rs.reorder_saving = false;
                match result {
                    Ok(_) => {
                        if let Some(mut roles) = rs.reordering.take() {
                            for (index, role) in roles.iter_mut().enumerate() {
                                role.position = index as i64;
                            }
                            rs.roles = Some(roles);
                        }
                    }
                    Err(error) => {
                        this.toast(crate::auth::ToastKind::Error, crate::i18n::tr("server.operationFailed"), &error.message, cx);
                    }
                }
                cx.notify();
            },
            cx,
        );
    }












}

/// `#RRGGBB` as an opaque GPUI colour.
fn rgb_u32(hex: u32) -> Rgba {
    gpui::rgb(hex)
}


