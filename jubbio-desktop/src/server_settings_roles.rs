//! Role management tab of the server settings panel
//! (`components/app/server/settings/RoleManagement.tsx` + `RoleList`, `RoleListItem`, `RoleCard`,
//! `RoleEditForm`, `RoleGeneralSettings`, `RolePermissionsSettings`, `RoleMembersManagement`,
//! `RoleSettingItem`, `PermissionManager`).
//!
//! Two views, like React: a LIST of the guild's roles (with a "create role" button), and an EDIT
//! view for one role with three sub-tabs — General (name, colour, hoist/mentionable/default/primary
//! toggles), Permissions (the grouped permission matrix with a granted-badges summary and an
//! ADMINISTRATOR master switch), and Members (the role's members, with assign/remove). All backed by
//! the guild-role REST calls. The `@all` role (position 0) cannot be renamed/recoloured/deleted and
//! has no Members tab, matching React.
//!
//! Reordering uses move-up / move-down buttons (the web drags rows); the list shows roles
//! top-to-bottom by position like React's read view.
use crate::home::HomeView;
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
    pub is_primary: bool,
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
            is_primary: r.is_primary,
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
    pub icon: Option<RoleIcon>,
    pub icon_upload: Option<(crate::rest::Upload, std::sync::Arc<gpui::Image>)>,
    pub icon_request: u64,
    pub editing_id: Option<String>, // None = creating
    pub name: Entity<TextInput>,
    pub color: u32,
    pub hoist: bool,
    pub mentionable: bool,
    pub is_default: bool,
    pub is_primary: bool,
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
    /// Reorder mode working copy (React `isReordering` + `reorderedRoles`); `None` = normal list.
    pub reordering: Option<Vec<Role>>,
    pub reorder_saving: bool,
    pub error: Option<String>,
    pub request: u64,
    /// The search box of the list and the role whose id was just copied.
    pub search: Entity<TextInput>,
    pub search_open: bool,
    pub copied: Option<String>,
}

impl RolesState {
    pub fn new(search: Entity<TextInput>) -> Self {
        Self {
            roles: None,
            form: None,
            confirm_delete: None,
            reordering: None,
            reorder_saving: false,
            error: None,
            request: 0,
            search,
            search_open: false,
            copied: None,
        }
    }
}

impl HomeView {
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
    fn ss_role_open_create(&mut self, cx: &mut Context<Self>) {
        let extras = self.ss_role_form_extras(cx);
        let form = RoleForm {
            icon: None,
            icon_upload: None,
            icon_request: 0,
            editing_id: None,
            name: self.ss_role_name_input("", cx),
            color: 0x5865F2,
            hoist: false,
            mentionable: false,
            is_default: false,
            is_primary: false,
            permissions: 0,
            tab: "general",
            saving: false,
            deleting: false,
            orig: None,
            members: None,
            members_page: 1,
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
            icon: role.icon.clone(),
            icon_upload: None,
            icon_request: 0,
            editing_id: Some(role.id.clone()),
            name: self.ss_role_name_input(&role.name, cx),
            color: role.color_hex(),
            hoist: role.hoist,
            mentionable: role.mentionable,
            is_default: role.is_default,
            is_primary: role.is_primary,
            permissions: role.permissions,
            tab: "general",
            saving: false,
            deleting: false,
            orig: Some(role),
            members: None,
            members_page: 1,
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

    /// Saves the open form — create or update (React `handleCreateRole` / `handleUpdateRole`).
    pub(crate) fn ss_role_save(&mut self, cx: &mut Context<Self>) {
        let Some(ss) = self.server_settings.as_ref() else {
            return;
        };
        let Some(rs) = ss.roles.as_ref() else { return };
        let Some(form) = rs.form.as_ref() else { return };
        if form.saving || form.deleting {
            return;
        }
        let guild_id = ss.guild_id.clone();
        let instance = ss.instance;
        let input = form.name.entity_id();
        if !self.resolved_guild_access(&guild_id).has(1 << 41) {
            return;
        }
        let name = form.name.read(cx).text().trim().to_owned();
        let color = form.color as i64;
        let permissions = form.permissions as i64;
        let hoist = form.hoist;
        let mentionable = form.mentionable;
        let is_default = form.is_default;
        let is_primary = form.is_primary;
        let editing_id = form.editing_id.clone();
        let role_count = rs.roles.as_ref().map(|r| r.len()).unwrap_or(0);
        let orig = form.orig.clone();
        let is_all = orig.as_ref().map(|o| o.is_all()).unwrap_or(false);
        let (unicode_emoji, icon) = form.icon_changes();

        if editing_id.is_none() && name.is_empty() {
            return;
        }

        if let Some(f) = self
            .server_settings
            .as_mut()
            .and_then(|s| s.roles.as_mut())
            .and_then(|r| r.form.as_mut())
        {
            f.saving = true;
        }
        cx.notify();

        let target = guild_id.clone();
        self.run_in_background(
            move |api| {
                let guild_id = target;
                match &editing_id {
                    None => {
                        let payload = CreateRolePayload {
                            unicode_emoji,
                            icon,
                            name,
                            color,
                            permissions,
                            position: Some(role_count as i64),
                            hoist: if hoist { Some(true) } else { None },
                            mentionable: if mentionable { Some(true) } else { None },
                            is_default: if is_default { Some(true) } else { None },
                            is_primary: if is_primary { Some(true) } else { None },
                            ..Default::default()
                        };
                        crate::rest::guilds::create_guild_role(&api, &guild_id, &payload).map(|_| ())
                    }
                    Some(role_id) => {
                        // Only send changed fields (React diff). @all cannot change name/color/hoist.
                        let o = orig.as_ref();
                        let mut payload = UpdateRolePayload { unicode_emoji, icon, ..Default::default() };
                        if !is_all && o.map(|o| o.name != name).unwrap_or(true) {
                            payload.name = Some(name);
                        }
                        if !is_all && o.map(|o| o.color_hex() != color as u32).unwrap_or(true) {
                            payload.color = Some(color);
                        }
                        if o.map(|o| o.permissions as i64 != permissions).unwrap_or(true) {
                            payload.permissions = Some(permissions);
                        }
                        if !is_all && o.map(|o| o.hoist != hoist).unwrap_or(true) {
                            payload.hoist = Some(hoist);
                        }
                        if o.map(|o| o.mentionable != mentionable).unwrap_or(true) {
                            payload.mentionable = Some(mentionable);
                        }
                        if o.map(|o| o.is_default != is_default).unwrap_or(true) {
                            payload.is_default = Some(is_default);
                        }
                        if o.map(|o| o.is_primary != is_primary).unwrap_or(true) {
                            payload.is_primary = Some(is_primary);
                        }
                        crate::rest::guilds::update_guild_role(&api, &guild_id, role_id, &payload).map(|_| ())
                    }
                }
            },
            move |this, result, cx| {
                let Some(form) = this
                    .server_settings
                    .as_mut()
                    .filter(|s| s.guild_id == guild_id && s.instance == instance)
                    .and_then(|s| s.roles.as_mut())
                    .and_then(|r| r.form.as_mut())
                    .filter(|f| f.name.entity_id() == input)
                else {
                    return;
                };
                form.saving = false;
                match result {
                    Ok(_) => {
                        if let Some(rs) = this.server_settings.as_mut().and_then(|s| s.roles.as_mut()) {
                            rs.form = None;
                        }
                        this.ss_load_roles(guild_id, cx);
                    }
                    Err(err) => this.toast(crate::auth::ToastKind::Error, crate::i18n::tr("settings.saveError"), &err.message, cx),
                }
                cx.notify();
            },
            cx,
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
        if rs.form.as_ref().is_some_and(|f| f.deleting || f.saving) {
            return;
        }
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
                    Err(_) => {}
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
                    Err(_) => {
                        rs.reordering = None;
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


