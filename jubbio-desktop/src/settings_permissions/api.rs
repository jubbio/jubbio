//! The endpoint differences live here; both editors share the same mutation lifecycle.
use super::*;
use crate::{
    app_api::{ApiError, AppApi},
    rest::{channels as api, guilds},
};

impl Scope {
    fn identity(self, view: &HomeView) -> Option<(String, String, gpui::EntityId)> {
        match self {
            Self::Channel => view
                .channel_settings
                .as_ref()
                .map(|s| (s.guild_id.clone(), s.channel_id.clone(), s.name.entity_id())),
            Self::Category => view
                .category_settings
                .as_ref()
                .map(|s| (s.guild_id.clone(), s.category_id.clone(), s.name.entity_id())),
        }
    }
    fn permissions(self, api: &AppApi, guild: &str, entity: &str) -> Result<api::ChannelPermissionsResponse, ApiError> {
        match self {
            Self::Channel => api::get_channel_permissions(api, guild, entity),
            Self::Category => api::get_category_permissions(api, guild, entity),
        }
    }
}

impl PermissionForm {
    fn reconcile(&mut self, data: api::ChannelPermissionsResponse) {
        let old = std::mem::take(&mut self.targets);
        self.targets = data
            .permissions
            .into_iter()
            .filter(|p| !p.target_name.trim().is_empty())
            .map(|p| {
                let previous = old.iter().find(|t| t.permission_id == p.id).filter(|t| t.dirty());
                let allow = p.allow_permissions as u64;
                let deny = p.deny_permissions as u64;
                PermTarget {
                    avatar_url: p.avatar_url,
                    permission_id: p.id,
                    target_id: p.target_id,
                    target_name: p.target_name,
                    is_role: p.r#type == api::ItemPermissionTargetType::Role,
                    base_allow: allow,
                    base_deny: deny,
                    allow: previous.map(|t| t.allow).unwrap_or(allow),
                    deny: previous.map(|t| t.deny).unwrap_or(deny),
                }
            })
            .collect();
        if !self
            .targets
            .iter()
            .any(|t| Some(&t.permission_id) == self.active_target.as_ref())
        {
            self.active_target = self.targets.first().map(|t| t.permission_id.clone());
        }
        self.loaded = true;
    }
}

impl HomeView {
    pub(crate) fn permission_search_members(&mut self, scope: Scope, more: bool, cx: &mut Context<Self>) {
        let Some(token) = scope.identity(self) else { return };
        let Some(session) = self.data().map(|d| d.session.clone()) else {
            return;
        };
        let Some(form) = scope.form_mut(self).filter(|f| f.picker_open) else {
            return;
        };
        if form.assigning || (more && form.members_loading) {
            return;
        }
        let query = form
            .member_search
            .as_ref()
            .map(|i| i.read(cx).text().trim().to_owned())
            .unwrap_or_default();
        if !more && query.encode_utf16().count() < 3 {
            return;
        }
        let cursor = if more { form.members_cursor.clone() } else { None };
        if more && cursor.is_none() {
            return;
        }
        form.search_request = form.search_request.wrapping_add(1);
        let request = form.search_request;
        form.members_loading = true;
        let (guild, _, _) = token.clone();
        cx.spawn(async move |this, cx| {
            let current = this
                .update(cx, |this, _| {
                    scope.identity(this).as_ref() == Some(&token)
                        && scope
                            .form(this)
                            .is_some_and(|f| f.picker_open && f.search_request == request)
                })
                .unwrap_or(false);
            if !current {
                return;
            }
            let work = cx.background_spawn(async move {
                let api = AppApi::for_session(session, 0)?;
                if !query.is_empty() {
                    Ok::<_, ApiError>((guilds::search_guild_members(&api, &guild, &query, None)?, None, true))
                } else {
                    let data = guilds::get_guild_members(
                        &api,
                        &guild,
                        Some(&guilds::GetGuildMembersOpts {
                            cursor,
                            flat: Some(true),
                            ..Default::default()
                        }),
                    )?;
                    Ok((
                        data.members.unwrap_or_default(),
                        data.page_info
                            .filter(|p| p.has_next)
                            .map(|p| p.next_cursor)
                            .filter(|s| !s.is_empty()),
                        false,
                    ))
                }
            });
            let result = work.await;
            let _ = this.update(cx, |this, cx| {
                if scope.identity(this) != Some(token) {
                    return;
                }
                if let Ok((members, _, _)) = &result {
                    this.cache_permission_members(members);
                }
                let Some(form) = scope
                    .form_mut(this)
                    .filter(|f| f.picker_open && f.search_request == request)
                else {
                    return;
                };
                form.members_loading = false;
                if let Ok((members, cursor, search)) = result {
                    form.members_cursor = cursor;
                    form.search_results = search.then(|| members.iter().map(|m| m.user_id.to_string()).collect());
                    let old = form.picker_members.get_or_insert_with(Vec::new);
                    for member in members {
                        let id = member.user_id.to_string();
                        if !old.iter().any(|m| m.id == id) {
                            old.push(PickerItem {
                                disabled: form.targets.iter().any(|t| !t.is_role && t.target_id == id),
                                id,
                                name: member.display_name.filter(|n| !n.is_empty()).unwrap_or(member.username),
                                selected: false,
                            });
                        }
                    }
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    pub(crate) fn permission_reload(&mut self, scope: Scope, cx: &mut Context<Self>) {
        let Some(token) = scope.identity(self) else { return };
        let Some(session) = self.data().map(|d| d.session.clone()) else {
            return;
        };
        let (guild, entity, _) = token.clone();
        let form = scope.form_mut(self).unwrap();
        form.load_request = form.load_request.wrapping_add(1);
        form.load_error = None;
        let request = form.load_request;
        let task =
            cx.background_spawn(async move { scope.permissions(&AppApi::for_session(session, 0)?, &guild, &entity) });
        cx.spawn(async move |this, cx| {
            let result = task.await;
            let _ = this.update(cx, |this, cx| {
                if scope.identity(this) != Some(token) {
                    return;
                }
                if let Some(form) = scope.form_mut(this).filter(|f| f.load_request == request) {
                    match result {
                        Ok(data) => form.reconcile(data),
                        Err(error) => form.load_error = Some(error.message),
                    }
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    pub(crate) fn permission_save(&mut self, scope: Scope, cx: &mut Context<Self>) {
        let Some(token) = scope.identity(self) else { return };
        let Some(session) = self.data().map(|d| d.session.clone()) else {
            return;
        };
        let Some(form) = scope.form_mut(self) else { return };
        if form.saving || form.assigning || form.syncing || form.removing.is_some() {
            return;
        }
        let visibility = (form.is_private != form.base_is_private).then_some(form.is_private);
        let changes: Vec<_> = form
            .targets
            .iter()
            .filter(|t| t.dirty())
            .map(|t| (t.permission_id.clone(), t.allow, t.deny))
            .collect();
        if visibility.is_none() && changes.is_empty() {
            return;
        }
        form.saving = true;
        form.load_request = form.load_request.wrapping_add(1);
        cx.notify();
        let (guild, entity, _) = token.clone();
        let task = cx.background_spawn(async move {
            let mut visibility_saved = None;
            let mut saved = Vec::new();
            let outcome = (|| -> Result<(), ApiError> {
                let api = AppApi::for_session(session, 0)?;
                if let Some(is_private) = visibility {
                    match scope {
                        Scope::Channel => {
                            api::update_channel_settings(
                                &api,
                                &guild,
                                &entity,
                                &api::ChannelSettingsPayload {
                                    is_private: Some(is_private),
                                    ..Default::default()
                                },
                            )?;
                        }
                        Scope::Category => {
                            api::update_category(
                                &api,
                                &guild,
                                &entity,
                                &api::UpdateCategoryData {
                                    is_private: Some(is_private),
                                    ..Default::default()
                                },
                            )?;
                        }
                    }
                    visibility_saved = Some(is_private);
                }
                for (id, allow, deny) in changes {
                    match scope {
                        Scope::Channel => {
                            api::update_channel_permission(&api, &guild, &entity, &id, allow as i64, deny as i64)?;
                        }
                        Scope::Category => {
                            api::update_category_permission(&api, &guild, &entity, &id, allow as i64, deny as i64)?;
                        }
                    }
                    saved.push((id, allow, deny));
                }
                Ok(())
            })();
            (outcome, visibility_saved, saved)
        });
        cx.spawn(async move |this, cx| {
            let (outcome, visibility, saved) = task.await;
            let _ = this.update(cx, |this, cx| {
                if scope.identity(this) != Some(token) {
                    return;
                }
                if let Some(form) = scope.form_mut(this) {
                    form.saving = false;
                    if let Some(value) = visibility {
                        form.base_is_private = value;
                    }
                    for (id, allow, deny) in saved {
                        if let Some(target) = form.targets.iter_mut().find(|t| t.permission_id == id) {
                            target.base_allow = allow;
                            target.base_deny = deny;
                        }
                    }
                }
                match outcome {
                    Ok(()) => this.permission_reload(scope, cx),
                    Err(error) => this.toast(crate::auth::ToastKind::Error, &error.message, "", cx),
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub(crate) fn permission_remove(&mut self, scope: Scope, id: String, cx: &mut Context<Self>) {
        let Some(token) = scope.identity(self) else { return };
        let Some(session) = self.data().map(|d| d.session.clone()) else {
            return;
        };
        let Some(form) = scope.form_mut(self) else { return };
        if form.saving
            || form.removing.is_some()
            || !form
                .targets
                .iter()
                .any(|t| t.permission_id == id && !(t.is_role && t.target_name == "all"))
        {
            return;
        }
        form.removing = Some(id.clone());
        form.load_request = form.load_request.wrapping_add(1);
        let (guild, entity, _) = token.clone();
        let task = cx.background_spawn(async move {
            let api = AppApi::for_session(session, 0)?;
            match scope {
                Scope::Channel => {
                    api::remove_channel_permission_by_id(&api, &guild, &entity, &id)?;
                }
                Scope::Category => {
                    api::remove_category_permission_by_id(&api, &guild, &entity, &id)?;
                }
            }
            Ok::<_, ApiError>(id)
        });
        cx.spawn(async move |this, cx| {
            let result = task.await;
            let _ = this.update(cx, |this, cx| {
                if scope.identity(this) != Some(token) {
                    return;
                }
                if let Some(form) = scope.form_mut(this) {
                    form.removing = None;
                    if let Ok(id) = result {
                        form.targets.retain(|t| t.permission_id != id);
                        if form.active_target.as_ref() == Some(&id) {
                            form.active_target = form.targets.first().map(|t| t.permission_id.clone());
                        }
                    }
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    pub(crate) fn permission_open_picker(&mut self, scope: Scope, cx: &mut Context<Self>) {
        let Some(token) = scope.identity(self) else { return };
        let Some(session) = self.data().map(|d| d.session.clone()) else {
            return;
        };
        let form = scope.form_mut(self).unwrap();
        if form.saving || form.assigning {
            return;
        }
        form.picker_open = true;
        form.picker_request = form.picker_request.wrapping_add(1);
        let picker_request = form.picker_request;
        form.picker_roles = None;
        form.picker_members = None;
        form.members_cursor = None;
        form.search_results = None;
        form.members_loading = false;
        form.search_request = form.search_request.wrapping_add(1);
        self.permission_prepare_search(scope, cx);
        let (guild, _, _) = token.clone();
        let task = cx.background_spawn(async move {
            let api = AppApi::for_session(session, 0)?;
            let roles = guilds::get_guild_roles(&api, &guild);
            let members = guilds::get_guild_members(
                &api,
                &guild,
                Some(&guilds::GetGuildMembersOpts {
                    flat: Some(true),
                    ..Default::default()
                }),
            );
            Ok::<_, ApiError>((roles, members))
        });
        cx.spawn(async move |this, cx| {
            let data = task.await;
            let _ = this.update(cx, |this, cx| {
                if scope.identity(this) != Some(token) {
                    return;
                }
                if let Ok((roles, members)) = &data {
                    if let Ok(roles) = roles {
                        let guild = scope.identity(this).unwrap().0;
                        let stored = this.stores.guild_roles.entry(guild).or_default();
                        for role in &roles.roles {
                            if let Ok(value) = serde_json::to_value(role) {
                                stored.insert(role.id.clone(), value);
                            }
                        }
                    }
                    if let Ok(members) = members {
                        this.cache_permission_members(members.members.as_deref().unwrap_or_default());
                    }
                }
                let Some(form) = scope
                    .form_mut(this)
                    .filter(|f| f.picker_open && f.picker_request == picker_request)
                else {
                    return;
                };
                if let Ok((roles, members)) = data {
                    form.picker_roles = Some(
                        roles
                            .map(|r| {
                                r.roles
                                    .into_iter()
                                    .map(|r| PickerItem {
                                        disabled: form.targets.iter().any(|t| t.is_role && t.target_id == r.id),
                                        id: r.id,
                                        name: r.name,
                                        selected: false,
                                    })
                                    .collect()
                            })
                            .unwrap_or_default(),
                    );
                    if let Ok(members) = members {
                        let selected = form
                            .picker_members
                            .as_deref()
                            .unwrap_or_default()
                            .iter()
                            .filter(|m| m.selected)
                            .cloned()
                            .collect::<Vec<_>>();
                        form.members_cursor = members
                            .page_info
                            .filter(|p| p.has_next)
                            .map(|p| p.next_cursor)
                            .filter(|s| !s.is_empty());
                        form.picker_members = Some(
                            members
                                .members
                                .unwrap_or_default()
                                .into_iter()
                                .map(|m| {
                                    let id = m.user_id.to_string();
                                    PickerItem {
                                        disabled: form.targets.iter().any(|t| !t.is_role && t.target_id == id),
                                        id,
                                        name: m.display_name.filter(|n| !n.is_empty()).unwrap_or(m.username),
                                        selected: false,
                                    }
                                })
                                .collect(),
                        );
                        let rows = form.picker_members.as_mut().unwrap();
                        for member in selected {
                            if let Some(row) = rows.iter_mut().find(|row| row.id == member.id) {
                                row.selected = true;
                            } else {
                                rows.push(member);
                            }
                        }
                    } else {
                        form.picker_members = Some(Vec::new());
                    }
                } else {
                    form.picker_roles = Some(Vec::new());
                    form.picker_members = Some(Vec::new());
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    pub(crate) fn permission_assign(&mut self, scope: Scope, cx: &mut Context<Self>) {
        let Some(token) = scope.identity(self) else { return };
        let Some(session) = self.data().map(|d| d.session.clone()) else {
            return;
        };
        let form = scope.form_mut(self).unwrap();
        if form.assigning {
            return;
        }
        let roles: Vec<_> = form
            .picker_roles
            .as_deref()
            .unwrap_or_default()
            .iter()
            .filter(|r| r.selected && !r.disabled)
            .map(|r| r.id.clone())
            .collect();
        let members: Vec<_> = form
            .picker_members
            .as_deref()
            .unwrap_or_default()
            .iter()
            .filter(|r| r.selected && !r.disabled)
            .map(|r| r.id.clone())
            .collect();
        if roles.is_empty() && members.is_empty() {
            return;
        }
        form.assigning = true;
        form.load_request = form.load_request.wrapping_add(1);
        let (guild, entity, _) = token.clone();
        let task = cx.background_spawn(async move {
            let api = AppApi::for_session(session, 0)?;
            match scope {
                Scope::Channel => {
                    api::assign_bulk_permissions(&api, &guild, &entity, &roles, &members)?;
                }
                Scope::Category => {
                    api::assign_bulk_category_permissions(&api, &guild, &entity, &roles, &members)?;
                }
            }
            scope.permissions(&api, &guild, &entity)
        });
        cx.spawn(async move |this, cx| {
            let result = task.await;
            let _ = this.update(cx, |this, cx| {
                if scope.identity(this) != Some(token) {
                    return;
                }
                if let Some(form) = scope.form_mut(this) {
                    form.assigning = false;
                    if let Ok(data) = result {
                        form.picker_open = false;
                        form.reconcile(data);
                    }
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    fn cache_permission_members(&mut self, members: &[guilds::GuildMemberListItem]) {
        for member in members {
            let user = self.stores.users.entry(member.user_id.to_string()).or_insert_with(|| serde_json::json!({ "id": member.user_id.to_string(), "username": member.username, "display_name": member.display_name }));
            if user["avatar_url"].as_str().is_none_or(|s| s.is_empty()) {
                if let (Some(object), Some(avatar)) = (user.as_object_mut(), member.avatar_url.as_ref()) {
                    object.insert("avatar_url".into(), serde_json::Value::String(avatar.clone()));
                }
            }
        }
    }
}
