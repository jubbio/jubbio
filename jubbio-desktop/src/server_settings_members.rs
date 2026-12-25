//! Member management tab of the server settings panel
//! (`components/app/server/settings/MemberManagement.tsx` + `MemberSelector`,
//! `InlineMemberAssigner`, `InlineRoleAssigner`, `MemberMessageHistory`).
//!
//! A searchable list of the guild's members. Each row shows the avatar, display name, the member's
//! role chips and join date. Server search and cursor pages replace the current table page.
//! Role changes commit after acknowledgement; kick confirmations and the shared moderation
//! surface are available from the selection toolbar and row menu.
use crate::home::HomeView;
use crate::input::{Edited, Submit, TextInput};
use crate::rest::guilds::GuildMemberListItem;
use crate::theme::{alpha, Theme};
use crate::ui::icon;
use gpui::{div, prelude::*, px, AnyElement, Context, Entity, FontWeight, Rgba, SharedString, Window};
use std::collections::HashMap;
mod actions;
mod view;

/// A resolved role for chip display: id, name, colour.
#[derive(Clone)]
pub struct RoleRef {
    pub id: String,
    pub name: String,
    pub color: u32,
}

/// Member tab state (`Some` after the tab first opens).
pub struct MembersState {
    pub members: Option<Vec<GuildMemberListItem>>, // None = loading
    /// Guild roles (id -> (name, colour)) for chip resolution + the assigner list.
    pub roles: Vec<RoleRef>,
    pub search: Entity<TextInput>,
    pub query: String,
    pub searching: bool,
    /// The member whose inline role-assigner popover is open (user_id), if any.
    pub assigner_open: Option<i64>,
    /// The role assigner of the selection bar is open.
    pub assigner_bulk: bool,
    /// Where the remove-role confirmation opened, and the member whose full role list is open (`+N`).
    pub remove_at: gpui::Point<gpui::Pixels>,
    pub more_roles: Option<(i64, gpui::Point<gpui::Pixels>)>,
    /// The cursor of the page on screen (`None` on the first one).
    pub current_cursor: Option<String>,
    /// Cursor of the next page of the full member list (`None` = all loaded or searching).
    pub next_cursor: Option<String>,
    pub loading_more: bool,
    pub request: u64,
    pub error: Option<String>,
    pub previous_cursor: Option<String>,
    pub initial_members: Vec<GuildMemberListItem>,
    pub total: i64,
    pub selected: std::collections::HashSet<i64>,
    pub role_busy: std::collections::HashSet<(i64, String)>,
    pub kick: Option<Vec<GuildMemberListItem>>,
    pub kicking: bool,
    pub remove_role: Option<(i64, String, String)>,
    pub search_open: bool,
    pub role_search: Entity<TextInput>,
    pub assigner_at: gpui::Point<gpui::Pixels>,
}

impl HomeView {
    pub(crate) fn bench_member_overlay(&mut self, dialog: &str) {
        let state = self.server_settings.as_mut().unwrap().members.as_mut().unwrap();
        let member = state.members.as_ref().unwrap()[1].clone();
        match dialog {
            "member-kick" => state.kick = Some(vec![member]),
            "member-role-assign" => {
                state.assigner_open = Some(member.user_id);
                state.assigner_at = gpui::point(px(520.), px(300.));
            }
            "member-role-remove" => {
                state.remove_role = Some((member.user_id, "role-member".into(), "Topluluk".into()));
                state.remove_at = gpui::point(px(520.), px(300.));
            }
            _ => unreachable!(),
        }
    }

    pub(crate) fn ss_members_ensure_loaded(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.server_settings.as_ref().and_then(|s| s.members.as_ref()).is_some() {
            return;
        }
        let search = cx.new(|cx| {
            TextInput::new(crate::i18n::tr("serverSettings.members.searchPlaceholder"), false, cx)
                .with_placeholder_alpha(1.0)
        });
        cx.subscribe(&search, |this, input, _: &Edited, cx| {
            if let Some(ms) = this.server_settings.as_mut().and_then(|s| s.members.as_mut()) {
                ms.query = input.read(cx).text().to_owned();
                cx.notify();
            }
        })
        .detach();
        // Enter triggers the server-side search (React calls search on Enter).
        cx.subscribe(&search, |this, _, _: &Submit, cx| {
            this.ss_member_search(cx);
        })
        .detach();
        let _ = window;
        let role_search = cx.new(|cx| TextInput::new(crate::i18n::tr("userDetailsPopover.searchRoles"), false, cx));
        cx.subscribe(&role_search, |_, _, _: &Edited, cx| cx.notify()).detach();
        let state = MembersState {
            members: None,
            roles: Vec::new(),
            search,
            query: String::new(),
            searching: false,
            assigner_open: None,
            assigner_bulk: false,
            remove_at: gpui::point(px(0.0), px(0.0)),
            more_roles: None,
            current_cursor: None,
            next_cursor: None,
            loading_more: false,
            request: 0,
            error: None,
            previous_cursor: None,
            initial_members: Vec::new(),
            total: 0,
            selected: Default::default(),
            role_busy: Default::default(),
            kick: None,
            kicking: false,
            remove_role: None,
            search_open: false,
            role_search,
            assigner_at: gpui::point(px(0.0), px(0.0)),
        };
        if let Some(ss) = self.server_settings.as_mut() {
            ss.members = Some(state);
        }
        let guild_id = self
            .server_settings
            .as_ref()
            .map(|s| s.guild_id.clone())
            .unwrap_or_default();
        if self.bench.is_some() && guild_id == "qa-guild" {
            let ms = self.server_settings.as_mut().unwrap().members.as_mut().unwrap();
            ms.members = Some(serde_json::from_value(serde_json::json!([
                {"user_id":1,"username":"ilkay","display_name":"İlkay","isOwner":true,"joined_at":"2026-01-12T10:00:00Z","roles":[{"id":"role-mod","name":"Moderatör","color":3788799}]},
                {"user_id":42,"username":"ayse","display_name":"Ayşe","joined_at":"2026-11-12T10:00:00Z","roles":[{"id":"role-member","name":"Topluluk","color":10066329}]}
            ])).unwrap());
            let rows = ms.members.as_mut().unwrap();
            if std::env::var("JUBBIO_BENCH").is_ok_and(|case| case.starts_with("server-settings/members-loaded")) {
                let fixture_roles = rows[1].roles.clone();
                rows.extend((100..148).map(|user_id| GuildMemberListItem {
                    id: user_id.to_string(), user_id,
                    username: format!("test-üye-{user_id}"),
                    display_name: Some(format!("Test üye {user_id}")),
                    joined_at: Some("2026-11-20T10:00:00Z".into()),
                    roles: fixture_roles.clone(),
                    ..Default::default()
                }));
            }
            ms.total = rows.len() as i64;
            ms.initial_members = rows.clone();
            ms.roles = vec![
                RoleRef {
                    id: "role-mod".into(),
                    name: "Moderatör".into(),
                    color: 3788799,
                },
                RoleRef {
                    id: "role-member".into(),
                    name: "Topluluk".into(),
                    color: 10066329,
                },
            ];
            return;
        }
        self.ss_load_members_and_roles(guild_id, cx);
    }

    fn ss_load_members_and_roles(&mut self, guild: String, cx: &mut Context<Self>) {
        self.ss_members_fetch_page(guild, None, true, cx);
    }

    fn ss_members_fetch_page(&mut self, guild: String, cursor: Option<String>, initial: bool, cx: &mut Context<Self>) {
        let Some(state) = self.server_settings.as_mut().filter(|s| s.guild_id == guild) else {
            return;
        };
        let instance = state.instance;
        let Some(ms) = state.members.as_mut() else { return };
        let request = crate::navigation::next_request_epoch();
        ms.request = request;
        ms.loading_more = true;
        ms.error = None;
        ms.searching = false;
        let target = guild.clone();
        ms.current_cursor = cursor.clone();
        let roles = self
            .stores
            .guild_roles
            .get(&guild)
            .map(|rows| rows.values().cloned().collect::<Vec<_>>());
        cx.notify();
        self.run_in_background(
            move |api| {
                let roles = match roles {
                    Some(rows) => rows,
                    // the web reads the role names from its store; a failing roles request must not hide the members
                    None => crate::rest::guilds::get_guild_roles(&api, &target)
                        .map(|response| {
                            response.roles.into_iter().map(|r| serde_json::to_value(r).unwrap_or_default()).collect()
                        })
                        .unwrap_or_default(),
                };
                let options = crate::rest::guilds::GetGuildMembersOpts {
                    force: Some(true),
                    flat: Some(true),
                    cursor,
                    ..Default::default()
                };
                Ok((
                    roles,
                    crate::rest::guilds::get_guild_members(&api, &target, Some(&options))?,
                ))
            },
            move |this, result, cx| {
                let Some(ms) = this
                    .server_settings
                    .as_mut()
                    .filter(|s| s.guild_id == guild && s.instance == instance)
                    .and_then(|s| s.members.as_mut())
                    .filter(|ms| ms.request == request)
                else {
                    return;
                };
                ms.loading_more = false;
                match result {
                    Ok((roles, page)) => {
                        ms.roles = roles
                            .iter()
                            .filter(|r| !matches!(r["name"].as_str(), Some("all" | "@all" | "@everyone")))
                            .filter_map(|r| {
                                Some(RoleRef {
                                    id: crate::wire::id(&r["id"])?,
                                    name: crate::server_settings::decode_entities(
                                        r["name"].as_str().unwrap_or_default(),
                                    ),
                                    color: r["color"].as_u64().unwrap_or(0) as u32,
                                })
                            })
                            .collect();
                        ms.next_cursor = page
                            .page_info
                            .as_ref()
                            .filter(|info| info.has_next && !info.next_cursor.is_empty())
                            .map(|info| info.next_cursor.clone());
                        ms.previous_cursor = page
                            .page_info
                            .as_ref()
                            .filter(|info| info.has_prev)
                            .and_then(|info| crate::wire::id(&info.prev_cursor));
                        ms.total = page.page_info.as_ref().map_or(0, |info| info.total);
                        let mut rows = page.members.unwrap_or_default();
                        let before = rows.len();
                        rows.retain(|m| !this.stores.profiles.deleted_bots.contains(&m.user_id));
                        ms.total = (ms.total - (before - rows.len()) as i64).max(0);
                        if initial {
                            ms.initial_members = rows.clone();
                        }
                        ms.members = Some(rows);
                        ms.selected.clear();
                    }
                    Err(error) => {
                        ms.error = Some(error.message);
                        if ms.members.is_none() {
                            ms.members = Some(Vec::new());
                        }
                    }
                }
                cx.notify();
            },
            cx,
        );
    }

    fn ss_members_load_more(&mut self, cx: &mut Context<Self>) {
        let Some(state) = self.server_settings.as_ref() else {
            return;
        };
        let Some(ms) = state.members.as_ref().filter(|m| !m.loading_more) else {
            return;
        };
        if let Some(cursor) = ms.next_cursor.clone() {
            self.ss_members_fetch_page(state.guild_id.clone(), Some(cursor), false, cx);
        }
    }

    fn ss_members_previous(&mut self, cx: &mut Context<Self>) {
        let Some(state) = self.server_settings.as_ref() else {
            return;
        };
        let Some(ms) = state.members.as_ref().filter(|m| !m.loading_more) else {
            return;
        };
        if let Some(cursor) = ms.previous_cursor.clone() {
            self.ss_members_fetch_page(state.guild_id.clone(), Some(cursor), false, cx);
        }
    }

    /// Escape / the close button / "show all": the search box closes and the first page comes back.
    pub(crate) fn ss_member_close_search(&mut self, cx: &mut Context<Self>) {
        if let Some(ms) = self.server_settings.as_mut().and_then(|s| s.members.as_mut()) {
            ms.search_open = false;
            ms.search.update(cx, |input, cx| input.set_text("", cx));
            ms.query.clear();
        }
        self.ss_member_search(cx);
    }

    pub(crate) fn ss_member_search(&mut self, cx: &mut Context<Self>) {
        let Some(state) = self.server_settings.as_mut() else {
            return;
        };
        let (guild, instance) = (state.guild_id.clone(), state.instance);
        let Some(ms) = state.members.as_mut() else { return };
        let request = crate::navigation::next_request_epoch();
        ms.request = request;
        let query = ms.query.trim().to_owned();
        ms.error = None;
        ms.selected.clear();
        ms.next_cursor = None;
        ms.previous_cursor = None;
        if query.is_empty() {
            ms.searching = false;
            ms.loading_more = false;
            ms.members = Some(ms.initial_members.clone());
            cx.notify();
            return;
        }
        ms.searching = true;
        ms.loading_more = false;
        cx.notify();
        let target = guild.clone();
        self.run_in_background(
            move |api| crate::rest::guilds::search_guild_members(&api, &target, &query, None),
            move |this, result, cx| {
                let Some(ms) = this
                    .server_settings
                    .as_mut()
                    .filter(|s| s.guild_id == guild && s.instance == instance)
                    .and_then(|s| s.members.as_mut())
                    .filter(|ms| ms.request == request)
                else {
                    return;
                };
                ms.searching = false;
                match result {
                    Ok(mut rows) => {
                        rows.retain(|m| !this.stores.profiles.deleted_bots.contains(&m.user_id));
                        ms.members = Some(rows);
                    }
                    Err(error) => {
                        ms.error = Some(error.message);
                        ms.members = Some(Vec::new());
                    }
                }
                cx.notify();
            },
            cx,
        );
    }

    /// Commit role chips only after the server accepts the change.
    fn ss_member_toggle_role(&mut self, users: Vec<i64>, role_id: String, grant: bool, cx: &mut Context<Self>) {
        let Some(state) = self.server_settings.as_ref() else {
            return;
        };
        let (guild, instance) = (state.guild_id.clone(), state.instance);
        if !self.resolved_guild_access(&guild).has(1 << 41) {
            return;
        }
        let key = (users.first().copied().unwrap_or_default(), role_id.clone());
        let Some(ms) = self.server_settings.as_mut().and_then(|s| s.members.as_mut()) else {
            return;
        };
        if !ms.role_busy.is_empty() {
            return;
        }
        ms.role_busy.insert(key.clone());
        let assigned_role = ms
            .roles
            .iter()
            .find(|r| r.id == role_id)
            .map(|r| crate::rest::guilds::GuildMemberListItemRoles {
                id: Some(r.id.clone()),
                name: Some(r.name.clone()),
                color: Some(r.color.to_string()),
                ..Default::default()
            })
            .unwrap_or_else(|| crate::rest::guilds::GuildMemberListItemRoles {
                id: Some(role_id.clone()),
                ..Default::default()
            });
        let target = guild.clone();
        let role = role_id.clone();
        let users_for_request = users.clone();
        cx.notify();
        self.run_in_background(
            move |api| {
                if grant {
                    crate::rest::guilds::assign_role_to_members(&api, &target, &role, &users_for_request).map(|_| ())
                } else {
                    crate::rest::guilds::remove_role_from_members(&api, &target, &role, &users_for_request).map(|_| ())
                }
            },
            move |this, result, cx| {
                let Some(ms) = this
                    .server_settings
                    .as_mut()
                    .filter(|s| s.guild_id == guild && s.instance == instance)
                    .and_then(|s| s.members.as_mut())
                else {
                    return;
                };
                ms.role_busy.remove(&key);
                match result {
                    Ok(()) => {
                        for rows in [ms.members.as_mut(), Some(&mut ms.initial_members)]
                            .into_iter()
                            .flatten()
                        {
                            for member in rows.iter_mut().filter(|m| users.contains(&m.user_id)) {
                                let roles = member.roles.get_or_insert_with(Vec::new);
                                if grant {
                                    if !roles.iter().any(|r| r.id.as_ref() == Some(&role_id)) {
                                        roles.push(assigned_role.clone());
                                    }
                                } else {
                                    roles.retain(|r| {
                                        !(r.id.as_ref() == Some(&role_id)
                                            || assigned_role.name.is_some() && r.name == assigned_role.name)
                                    });
                                }
                            }
                        }
                    }
                    Err(_) => {}
                }
                cx.notify();
            },
            cx,
        );
    }

    // -----------------------------------------------------------------------
    // Rendering.
    // -----------------------------------------------------------------------



    /// Inline role assigner body (React `InlineRoleAssigner`): a toggle list of guild roles.
    /// `InlineRoleAssigner` for one member or the whole selection: a toggle list of the guild roles; a role shows as
    /// granted when every one of the members has it.
    fn ss_member_assigner(&self, users: Vec<i64>, cx: &mut Context<Self>) -> AnyElement {
        let uid = users.first().copied().unwrap_or_default();
        let ms = self
            .server_settings
            .as_ref()
            .and_then(|s| s.members.as_ref())
            .expect("members");
        let role_map: HashMap<String, RoleRef> = ms.roles.iter().map(|r| (r.id.clone(), r.clone())).collect();
        let mut common: Option<std::collections::HashSet<String>> = None;
        for member in ms.members.iter().flatten().filter(|m| users.contains(&m.user_id)) {
            let ids: std::collections::HashSet<String> =
                Self::ss_mem_resolved_roles(member, &role_map).into_iter().map(|r| r.id).collect();
            common = Some(match common {
                Some(previous) => previous.intersection(&ids).cloned().collect(),
                None => ids,
            });
        }
        let has = common.unwrap_or_default();
        let query = ms.role_search.read(cx).text().to_lowercase();
        let toggling = ms.role_busy.iter().next().map(|(_, role)| role.clone());
        let focus = ms.role_search.clone();
        // `InlineRoleAssigner`: the search row over a divider, then the role list (`max-h-60 p-1`)
        let search = div().p(px(8.0)).border_b_1().border_color(Theme::border_default()).child(
            div()
                .id("ss-member-role-search")
                .h(px(32.0))
                .px(px(8.0))
                .flex()
                .items_center()
                .gap(px(8.0))
                .rounded(px(6.0))
                .border_1()
                .border_color(Theme::border_default())
                .bg(alpha(Theme::surface_inset(), 0.4))
                .cursor_text()
                .on_mouse_down(gpui::MouseButton::Left, move |_, window, cx| focus.read(cx).focus(window))
                .child(icon("icons/solar-magnifer-bold-duotone.svg", 14.0, Theme::text_muted()))
                .child(div().flex_1().min_w_0().child(ms.role_search.clone())),
        );
        let available: Vec<&RoleRef> =
            ms.roles.iter().filter(|r| r.name != "all" && r.name != "@everyone").collect();
        let mut list = div().flex().flex_col().p(px(4.0));
        if available.is_empty() {
            list = list.child(
                div().py(px(16.0)).flex().items_center().justify_center().child(crate::ui::spinner(
                    "ss-member-roles-load",
                    16.0,
                    Theme::text_muted(),
                )),
            );
        } else {
            let mut found = false;
            for r in available.into_iter().filter(|r| query.is_empty() || r.name.to_lowercase().contains(&query)) {
                found = true;
                let granted = has.contains(&r.id);
                let this_toggling = toggling.as_deref() == Some(r.id.as_str());
                let disabled = toggling.is_some() && !this_toggling;
                let rid = r.id.clone();
                let users_for_click = users.clone();
                let mark = if this_toggling {
                    crate::ui::spinner(SharedString::from(format!("ss-role-busy-{}", r.id)), 14.0, Theme::accent_primary_text())
                        .into_any_element()
                } else {
                    div()
                        .size(px(16.0))
                        .flex_none()
                        .flex()
                        .items_center()
                        .justify_center()
                        .rounded(px(4.0))
                        .border_2()
                        .border_color(if granted { Theme::accent_primary() } else { Theme::border_strong() })
                        .when(granted, |box_| {
                            box_.bg(Theme::accent_primary())
                                .child(icon("icons/lucide-check.svg", 10.0, crate::theme::tw::black()))
                        })
                        .into_any_element()
                };
                list = list.child(
                    crate::ui::Button::frame(SharedString::from(format!("ss-assign-{uid}-{}", r.id)))
                        .w_full()
                        .gap(px(10.0))
                        .px(px(12.0))
                        .py(px(6.0))
                        .rounded(px(6.0))
                        .when(disabled, |row| row.opacity(0.4))
                        .when(!disabled && !this_toggling, |row| {
                            row.cursor_pointer()
                                .hover(|s| s.bg(alpha(Theme::surface_inset(), 0.5)))
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.ss_member_toggle_role(users_for_click.clone(), rid.clone(), !granted, cx);
                                }))
                        })
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .truncate()
                                .text_size(px(14.0))
                                .line_height(px(20.0))
                                .font(crate::theme::inter(FontWeight::MEDIUM))
                                .text_color(if r.color > 0 { gpui::rgb(r.color) } else { Theme::text_primary() })
                                .child(SharedString::from(r.name.clone())),
                        )
                        .child(mark),
                );
            }
            if !found {
                list = list.child(
                    div()
                        .px(px(12.0))
                        .py(px(8.0))
                        .italic()
                        .text_size(px(12.0))
                        .line_height(px(16.0))
                        .text_color(Theme::text_muted())
                        .child(crate::i18n::tr("userDetailsPopover.noRolesFound")),
                );
            }
        }
        let list = div()
            .id("ss-member-role-list")
            .max_h(px(240.0))
            .overflow_y_scroll()
            .child(list);
        let close = cx.entity();
        crate::ui::popover(ms.assigner_at)
            .width(px(224.0))
            .on_dismiss(move |_, cx| {
                close.update(cx, |this, cx| {
                    if let Some(ms) = this.server_settings.as_mut().and_then(|s| s.members.as_mut()) {
                        ms.assigner_open = None;
                        ms.assigner_bulk = false;
                        cx.notify();
                    }
                })
            })
            .child(div().flex().flex_col().child(search).child(list))
            .into_any_element()
    }
}


