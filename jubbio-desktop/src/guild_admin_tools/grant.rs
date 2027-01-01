use super::*;

#[derive(Clone)]
struct Recipient {
    id: i64,
    name: String,
    username: String,
    avatar: Option<String>,
}

#[derive(Clone)]
pub(super) struct Grant {
    query: Entity<TextInput>,
    matches: Vec<Recipient>,
    selected: Option<Recipient>,
    role: Option<String>,
    token: u64,
    searching: bool,
    failed: bool,
}

impl HomeView {
    pub(crate) fn can_grant_to_member(&self, guild: &str, user: i64) -> bool {
        self.tools_online() && !self.is_role_preview() && self.admin_for(guild).is_some_and(|data| {
            data.roles.iter().any(|role| data.can_grant(&role.id, self.guild_admin_tools.account, user))
        })
    }

    pub(crate) fn open_member_grant(&mut self, guild: &str, user: i64, label: String, cx: &mut Context<Self>) {
        if self.channel_sidebar_guild().as_deref() != Some(guild) || !self.can_grant_to_member(guild, user) {
            return;
        }
        let selected = match self.server.as_ref().map(|state| &state.members) {
            Some(Fetch::Ready(rows)) => rows.iter().find_map(|row| match row {
                crate::server::Line::Member(m) if m.user_id == user && !m.owner && !m.is_bot => Some(Recipient {
                    id: user, name: m.name.clone(), username: m.username.clone(), avatar: m.avatar.clone(),
                }),
                _ => None,
            }),
            _ => Some(Recipient { id: user, name: label, username: String::new(), avatar: None }),
        };
        let Some(selected) = selected else { return };
        let query = input("", tr("guildTools.search"), 64, cx);
        cx.subscribe(&query, |this, field, _: &Edited, cx| {
            let current = this.guild_admin_tools.dialog.as_ref()
                .is_some_and(|panel| panel.grant.query.entity_id() == field.entity_id() && panel.grant.selected.is_none());
            if current { this.schedule_grant_search(cx); }
        })
        .detach();
        self.admin_show(
            Grant {
                query, matches: Vec::new(), selected: Some(selected), role: None,
                token: 0, searching: false, failed: false,
            },
            cx,
        );
    }

    fn schedule_grant_search(&mut self, cx: &mut Context<Self>) {
        let Some(panel) = self.guild_admin_tools.dialog.as_mut().filter(|p| !p.saving) else { return };
        let grant = &mut panel.grant;
        grant.matches.clear();
        grant.selected = None;
        grant.role = None;
        grant.failed = false;
        panel.error = None;
        grant.searching = !grant.query.read(cx).text().trim().is_empty();
        let token = next_request_epoch();
        grant.token = token;
        cx.notify();
        if !grant.searching { return; }
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(std::time::Duration::from_millis(300)).await;
            let _ = this.update(cx, |this, cx| this.grant_search(token, cx));
        })
        .detach();
    }

    fn grant_search(&mut self, token: u64, cx: &mut Context<Self>) {
        let state = &self.guild_admin_tools;
        let Some(panel) = state.dialog.as_ref()
            .filter(|p| p.grant.token == token && p.grant.searching && !p.saving)
        else { return };
        if !self.panel_allowed() || !self.tools_online()
            || !state.data.as_ref().is_some_and(Tools::has_grant_roles)
        {
            if let Some(panel) = self.guild_admin_tools.dialog.as_mut() {
                panel.grant.searching = false;
                panel.grant.failed = true;
                cx.notify();
            }
            return;
        }
        let term = panel.grant.query.read(cx).text().trim().to_owned();
        let guild = state.guild.clone();
        let actor = state.account;
        self.run_in_background(
            move |api| crate::rest::guilds::search_guild_members(&api, &guild, &term, None),
            move |this, result, cx| {
                let Some(panel) = this.guild_admin_tools.dialog.as_mut()
                    .filter(|p| p.grant.token == token && p.grant.searching)
                else { return };
                let grant = &mut panel.grant;
                grant.searching = false;
                match result {
                    Ok(list) => {
                        grant.matches = list.into_iter()
                            .filter(|m| m.user_id > 0 && m.user_id != actor && m.is_owner != Some(true))
                            .map(|m| Recipient {
                                id: m.user_id,
                                name: m.nickname.filter(|s| !s.trim().is_empty())
                                    .or(m.display_name.filter(|s| !s.trim().is_empty()))
                                    .unwrap_or_else(|| m.username.clone()),
                                username: m.username,
                                avatar: m.avatar_url,
                            }).collect();
                    }
                    Err(_) => grant.failed = true,
                }
                cx.notify();
            },
            cx,
        );
    }

    fn grant_submit(&mut self, cx: &mut Context<Self>) {
        let state = &self.guild_admin_tools;
        let Some(Panel {
            grant,
            ..
        }) = state.dialog.as_ref()
        else {
            return;
        };
        let (Some(id), Some(member)) = (grant.role.as_deref(), grant.selected.as_ref().map(|u| u.id)) else {
            return;
        };
        if !state.data.as_ref().is_some_and(|t| t.can_grant(id, state.account, member)) {
            return self.admin_invalid("guildTools.roleError", cx);
        }
        self.admin_write(
            Method::POST,
            "/grants".into(),
            json!({"user_id":member,"role_id":id}),
            "guildTools.roleError",
            cx,
        );
    }

    fn grant_recipient(&mut self, member: &Recipient, cx: &mut Context<Self>) -> gpui::Div {
        let avatar = self.avatar(member.avatar.as_deref(), &member.name, 32., 13., cx);
        div().flex().flex_1().min_w_0().items_center().gap(px(12.))
            .child(crate::profile_effects::avatar(member.id, 32., avatar, false))
            .child(div().min_w_0().flex_1()
                .child(note(member.name.clone()).text_size(px(14.)).truncate().text_color(Theme::text_primary())
                    .font(crate::theme::inter(gpui::FontWeight::MEDIUM)))
                .when(!member.username.is_empty(), |line| line.child(
                    note(format!("@{}", member.username)).text_size(px(12.)).truncate().text_color(Theme::text_tertiary())
                )))
    }

    pub(super) fn grant_options(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let state = &self.guild_admin_tools;
        let (Some(panel), Some(data)) = (state.dialog.as_ref(), state.data.as_ref()) else {
            return div().into_any_element();
        };
        if !data.has_grant_roles() {
            return note(tr("guildTools.roleError")).into_any_element();
        }
        let grant = panel.grant.clone();
        let token = panel.token;
        let busy = panel.saving;
        let user = grant.selected.as_ref().map_or(0, |u| u.id);
        let valid = grant.role.as_ref().is_some_and(|r| data.can_grant(r, state.account, user));
        let mut select = crate::ui::Select::new("grant-role-choice",
            grant.role.clone().filter(|_| valid).map(SharedString::from))
            .placeholder(tr("guildTools.chooseRole")).full_width().disabled(busy || user == 0);
        for role in data.roles.iter().filter(|r| data.can_grant(&r.id, state.account, user)) {
            select = select.option(role.id.clone(), crate::server_settings::decode_entities(&role.name));
        }
        let select = select.on_change(cx.listener(move |this, value: &SharedString, _, cx| {
            let Some(panel) = this.guild_admin_tools.dialog.as_mut().filter(|p| p.token == token && !p.saving) else { return };
            panel.grant.role = Some(value.to_string());
            panel.error = None;
            cx.notify();
        }));
        let mut list = column();
        if let Some(selected) = &grant.selected {
            list = list.child(div().w_full().flex().items_center().gap(px(12.))
                .border_1().border_color(Theme::border_default()).rounded(px(12.)).px(px(12.)).py(px(10.))
                .bg(crate::theme::alpha(Theme::surface_overlay(), 0.5))
                .child(self.grant_recipient(selected, cx))
                .child(button("clear-grant-user", tr("common.clear"), busy, move |this, cx| {
                    let Some(panel) = this.guild_admin_tools.dialog.as_mut().filter(|p| p.token == token && !p.saving) else { return };
                    let grant = &mut panel.grant;
                    grant.selected = None;
                    grant.matches.clear();
                    grant.role = None;
                    grant.token = 0;
                    panel.error = None;
                    grant.query.update(cx, |field, cx| field.set_text("", cx));
                    cx.notify();
                }, cx).variant(ButtonVariant::Ghost).into_div()
                    .debug_selector(|| "clear-grant-user".into())));
        } else {
            list = list.child(field(&grant.query).debug_selector(|| "grant-search".into()));
            if !grant.query.read(cx).text().trim().is_empty() {
                let mut results = div().id("grant-recipients").w_full().max_h(px(176.)).overflow_y_scroll()
                    .rounded(px(12.)).p(px(4.)).border_1().border_color(Theme::border_default())
                    .bg(crate::theme::alpha(Theme::surface_overlay(), 0.3));
                if grant.failed {
                    results = results.child(button("retry-grant-search", tr("common.retry"), busy, HomeView::schedule_grant_search, cx)
                        .variant(ButtonVariant::Ghost).full_width().into_div().debug_selector(|| "retry-grant-search".into()));
                } else if grant.searching || grant.matches.is_empty() {
                    results = results.child(note(tr(if grant.searching { "common.loading" } else { "common.noResults" }))
                        .py(px(12.)).text_center().text_color(Theme::text_tertiary()));
                } else {
                    for member in &grant.matches {
                        let id = member.id;
                        let request = grant.token;
                        results = results.child(div().id(SharedString::from(format!("grant-user-{id}")))
                            .debug_selector(|| format!("grant-user-{id}"))
                            .w_full().flex().items_center().px(px(10.)).py(px(8.)).rounded(px(8.))
                            .cursor_pointer().hover(|s| s.bg(Theme::surface_overlay()))
                            .child(self.grant_recipient(member, cx))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                let Some(panel) = this.guild_admin_tools.dialog.as_mut()
                                    .filter(|p| p.token == token && p.grant.token == request && !p.saving)
                                else { return };
                                panel.grant.selected = panel.grant.matches.iter().find(|u| u.id == id).cloned();
                                panel.grant.role = None;
                                panel.error = None;
                                cx.notify();
                            })));
                    }
                }
                list = list.child(results);
            }
        }
        list.child(div().w_full().debug_selector(|| "grant-role-choice".into()).child(select))
            .child(button("grant-role", tr("guildTools.grant"), busy || !valid || !self.tools_online(),
                HomeView::grant_submit, cx).variant(ButtonVariant::Default).full_width()
                .into_div().debug_selector(|| "grant-role".into()))
            .into_any_element()
    }
}
