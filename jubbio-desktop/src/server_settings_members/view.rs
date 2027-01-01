//! The members tab as `MemberManagement.tsx` draws it: the header with the search toggle, the selection bar, the
//! table (checkbox, member, roles, join date, actions), the empty state and the pager. State, loading, searching and
//! the kick / role work live in the parent module and `actions.rs`.
use super::*;
use crate::theme::tw;
use crate::ui::{Button, ButtonSize, ButtonVariant, Checkbox, Input, Kbd, SectionHeader, SimpleTooltip};

const MANAGE_MEMBERS: u64 = crate::permissions::MANAGE_GUILD | (1 << 1) | (1 << 2);
const KICK_MEMBERS: u64 = 1 << 1;

/// The members table's column widths (`size` of each `ColumnDef`; the member and roles columns share what is left).
const SELECT_W: f32 = 50.0;
const JOINED_W: f32 = 180.0;
const ACTIONS_W: f32 = 50.0;

/// `#rrggbb` of a role colour, or the grey `#94a3b8` of a role without one.
fn role_tint(color: u32) -> Rgba {
    if color > 0 {
        gpui::rgb(color)
    } else {
        tw::slate_400()
    }
}

impl HomeView {
    /// The title with the count / search suffixes the web puts after the description.
    fn ss_mem_title(&self, selected: usize, query: &str, found: usize) -> AnyElement {
        let tr = crate::i18n::tr;
        let mut description = format!("{}.", tr("serverSettings.members.description"));
        if selected > 0 {
            description.push_str(&format!(
                " • {}",
                crate::i18n::format("serverSettings.members.selected", &[("count", &selected.to_string())])
            ));
        }
        if !query.trim().is_empty() {
            description.push_str(&format!(
                " • {}",
                crate::i18n::format("serverSettings.members.searchResults", &[("count", &found.to_string())])
            ));
        }
        SectionHeader::new(tr("serverSettings.members.title"))
            .icon("icons/solar-users-group-rounded-bold-duotone.svg")
            .description(description)
            .element()
    }

    /// `Header Section`: the title and the search toggle, then the `Separator` and the search feedback badge.
    fn ss_mem_header(&self, ms: &MembersState, found: usize, cx: &mut Context<Self>) -> AnyElement {
        let tr = crate::i18n::tr;
        let searching = ms.searching;
        let query = ms.query.trim().to_owned();
        let toggle = if ms.search_open {
            let focus = ms.search.clone();
            let close = cx.listener(|this, _, _, cx| this.ss_member_close_search(cx));
            div()
                .flex()
                .items_center()
                .gap(px(8.0))
                .child(
                    div().w(px(256.0)).child(
                        Input::new("ss-members-search")
                            .height(36.0)
                            .icon("icons/solar-magnifer-bold-duotone.svg")
                            .on_press(move |_, window, cx| focus.read(cx).focus(window))
                            .child(div().flex_1().min_w_0().child(ms.search.clone()))
                            .right(if searching {
                                crate::ui::spinner("ss-members-search-sp", 12.0, Theme::text_muted()).into_any_element()
                            } else {
                                Kbd::new("Enter").into_any_element()
                            }),
                    ),
                )
                .child(
                    Button::frame("ss-members-search-close")
                        .size(px(36.0))
                        .flex_none()
                        .rounded(px(8.0))
                        .cursor_pointer()
                        .hover(|style| style.bg(alpha(Theme::surface_overlay(), 0.5)))
                        .child(icon("icons/lucide-x.svg", 16.0, Theme::text_tertiary()))
                        .on_click(close),
                )
                .into_any_element()
        } else {
            Button::frame("ss-members-open-search")
                .size(px(36.0))
                .flex_none()
                .rounded(px(8.0))
                .cursor_pointer()
                .hover(|style| style.bg(alpha(Theme::surface_overlay(), 0.5)))
                .child(icon("icons/solar-magnifer-bold-duotone.svg", 16.0, Theme::text_tertiary()))
                .simple_tooltip("ss-members-search-tip", tr("serverSettings.members.searchTooltip"))
                .on_click(cx.listener(|this, _, window, cx| {
                    if let Some(ms) = this.server_settings.as_mut().and_then(|s| s.members.as_mut()) {
                        ms.search_open = true;
                        ms.search.read(cx).focus(window);
                        cx.notify();
                    }
                }))
                .into_any_element()
        };
        let badge = (!query.is_empty() && !searching).then(|| {
            div()
                .mt(px(8.0))
                .flex()
                .items_center()
                .gap(px(8.0))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(6.0))
                        .px(px(12.0))
                        .py(px(4.0))
                        .rounded_full()
                        .border_1()
                        .border_color(Theme::border_default())
                        .bg(alpha(Theme::surface_overlay(), 0.6))
                        .text_size(px(12.0))
                        .line_height(px(16.0))
                        .text_color(Theme::text_secondary())
                        .child(icon("icons/solar-magnifer-bold-duotone.svg", 12.0, Theme::text_tertiary()))
                        .child(
                            div()
                                .font(crate::theme::inter(FontWeight::MEDIUM))
                                .child(SharedString::from(found.to_string())),
                        )
                        .child(tr("serverSettings.members.resultsFound")),
                )
                .child(
                    Button::frame("ss-members-show-all")
                        .px(px(10.0))
                        .py(px(4.0))
                        .rounded(px(6.0))
                        .text_size(px(12.0))
                        .line_height(px(16.0))
                        .text_color(Theme::text_tertiary())
                        .cursor_pointer()
                        .hover(|style| style.bg(alpha(Theme::surface_overlay(), 0.6)).text_color(Theme::text_secondary()))
                        .child(tr("serverSettings.members.showAll"))
                        .on_click(cx.listener(|this, _, _, cx| this.ss_member_close_search(cx))),
                )
        });
        div()
            .flex()
            .flex_col()
            .child(
                div()
                    .mb(px(8.0))
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap(px(16.0))
                    .child(div().min_w_0().child(self.ss_mem_title(ms.selected.len(), &query, found)))
                    .child(toggle),
            )
            .child(crate::server_settings::separator())
            .children(badge)
            .into_any_element()
    }

    /// The accent bar over the table while rows are selected: the count, clear, assign role and kick.
    fn ss_mem_bulk_bar(&self, ms: &MembersState, can_kick: bool, cx: &mut Context<Self>) -> AnyElement {
        let tr = crate::i18n::tr;
        let count = ms.selected.len();
        let owner_selected = ms
            .members
            .as_ref()
            .is_some_and(|rows| rows.iter().any(|m| ms.selected.contains(&m.user_id) && m.is_owner == Some(true)));
        let selected: Vec<i64> = ms.selected.iter().copied().collect();
        let assign = Button::new("ss-members-bulk-assign", tr("serverSettings.members.assignRole"))
            .variant(ButtonVariant::Outline)
            .size(ButtonSize::Sm)
            .icon("icons/solar-shield-bold-duotone.svg")
            .into_div()
            .text_size(px(12.0))
            .bg(alpha(Theme::surface_overlay(), 0.6))
            .on_click(cx.listener(|this, event: &gpui::ClickEvent, window, cx| {
                if let Some(ms) = this.server_settings.as_mut().and_then(|s| s.members.as_mut()) {
                    ms.assigner_bulk = !ms.assigner_bulk;
                    ms.assigner_open = None;
                    ms.assigner_at = event.position();
                    ms.role_search.update(cx, |input, cx| input.set_text("", cx));
                    ms.role_search.read(cx).focus(window);
                    cx.notify();
                }
            }));
        let kick = Button::frame("ss-members-bulk-kick")
            .h(px(32.0))
            .px(px(10.0))
            .gap(px(6.0))
            .rounded(px(8.0))
            .border_1()
            .border_color(alpha(tw::red_500(), 0.3))
            .text_size(px(12.0))
            .line_height(px(16.0))
            .font(crate::theme::inter(FontWeight::MEDIUM))
            .text_color(tw::red_400())
            .when(owner_selected, |button| button.opacity(0.5))
            .when(!owner_selected, |button| {
                button
                    .cursor_pointer()
                    .hover(|style| style.bg(alpha(tw::red_500(), 0.1)))
                    .on_click(cx.listener(move |this, _, _, cx| this.ss_members_start_kick(selected.clone(), cx)))
            })
            .child(icon("icons/solar-user-minus-bold-duotone.svg", 14.0, tw::red_400()))
            .child(tr("serverSettings.members.kickFromServer"));
        div()
            .flex()
            .items_center()
            .justify_between()
            .gap(px(12.0))
            .rounded(px(12.0))
            .px(px(16.0))
            .py(px(12.0))
            .border_1()
            .border_color(Theme::accent_border())
            .bg(Theme::accent_subtle())
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(12.0))
                    .child(
                        div()
                            .size(px(28.0))
                            .flex()
                            .items_center()
                            .justify_center()
                            .rounded_full()
                            .bg(Theme::accent_subtle())
                            .text_size(px(12.0))
                            .line_height(px(16.0))
                            .font(crate::theme::tabular(crate::theme::inter(FontWeight::BOLD)))
                            .text_color(Theme::accent_primary_text())
                            .child(SharedString::from(count.to_string())),
                    )
                    .child(
                        div()
                            .text_size(px(14.0))
                            .line_height(px(20.0))
                            .text_color(Theme::text_secondary())
                            .child(tr("serverSettings.members.memberSelected")),
                    )
                    .child(
                        Button::frame("ss-members-clear-selection")
                            .h(px(28.0))
                            .px(px(10.0))
                            .rounded(px(6.0))
                            .text_size(px(12.0))
                            .line_height(px(16.0))
                            .text_color(Theme::text_tertiary())
                            .cursor_pointer()
                            .hover(|style| style.bg(alpha(Theme::surface_overlay(), 0.6)).text_color(Theme::text_secondary()))
                            .child(tr("serverSettings.members.clearSelection"))
                            .on_click(cx.listener(|this, _, _, cx| {
                                if let Some(ms) = this.server_settings.as_mut().and_then(|s| s.members.as_mut()) {
                                    ms.selected.clear();
                                    cx.notify();
                                }
                            })),
                    ),
            )
            .child(div().flex().items_center().gap(px(8.0)).child(assign).when(can_kick, |bar| bar.child(kick)))
            .into_any_element()
    }

    /// `TableHeader`: the select-all checkbox and the column titles (`text-text-secondary font-semibold`).
    fn ss_mem_table_head(&self, all: bool, ids: Vec<i64>, cx: &mut Context<Self>) -> AnyElement {
        let tr = crate::i18n::tr;
        let title = |text: &str| {
            div()
                .h(px(40.0))
                .px(px(8.0))
                .flex()
                .items_center()
                .whitespace_nowrap()
                .font(crate::theme::inter(FontWeight::SEMIBOLD))
                .text_color(Theme::text_secondary())
                .child(SharedString::from(text.to_owned()))
        };
        div()
            .w_full()
            .flex()
            .items_center()
            .border_b_1()
            .border_color(Theme::border_default())
            .child(
                div().w(px(SELECT_W)).flex_none().pl(px(16.0)).child(
                    Checkbox::new("ss-members-select-all", all).on_change(cx.listener(move |this, checked: &bool, _, cx| {
                        cx.stop_propagation();
                        if let Some(ms) = this.server_settings.as_mut().and_then(|s| s.members.as_mut()) {
                            if *checked {
                                ms.selected.extend(ids.iter().copied());
                            } else {
                                ms.selected.clear();
                            }
                            cx.notify();
                        }
                    })),
                ),
            )
            .child(title(tr("serverSettings.members.memberHeader")).flex_1().min_w(px(160.0)))
            .child(title(tr("serverSettings.members.rolesHeader")).flex_1().min_w(px(160.0)))
            .child(title(tr("serverSettings.members.joinDateHeader")).w(px(JOINED_W)).flex_none())
            .child(div().w(px(ACTIONS_W)).flex_none())
            .into_any_element()
    }

    /// One role badge: `text-xs font-medium bg-surface-overlay/60 pl-2 pr-1 py-1 rounded-sm`, its dot, the name and the
    /// red remove button that opens the confirm popover.
    fn ss_mem_role_badge(&self, uid: i64, role: &RoleRef, can_manage: bool, cx: &mut Context<Self>) -> AnyElement {
        let (role_id, label) = (role.id.clone(), role.name.clone());
        div()
            .flex()
            .items_center()
            .gap(px(4.0))
            .pl(px(8.0))
            .pr(px(4.0))
            .py(px(4.0))
            .rounded(px(4.0))
            .bg(alpha(Theme::surface_overlay(), 0.6))
            .text_size(px(12.0))
            .line_height(px(16.0))
            .font(crate::theme::inter(FontWeight::MEDIUM))
            .text_color(Theme::text_primary())
            .child(div().mr(px(4.0)).size(px(8.0)).flex_none().rounded_full().bg(role_tint(role.color)))
            .child(SharedString::from(role.name.clone()))
            .when(can_manage, |badge| {
                badge.child(
                    Button::frame(SharedString::from(format!("ss-role-x-{uid}-{}", role.id)))
                        .ml(px(4.0))
                        .p(px(2.0))
                        .rounded(px(4.0))
                        .border_1()
                        .border_color(alpha(tw::red_500(), 0.3))
                        .cursor_pointer()
                        .hover(|style| style.bg(alpha(tw::red_500(), 0.2)))
                        .child(icon("icons/lucide-x.svg", 12.0, tw::red_400()))
                        .on_click(cx.listener(move |this, event: &gpui::ClickEvent, _, cx| {
                            cx.stop_propagation();
                            if let Some(ms) = this.server_settings.as_mut().and_then(|s| s.members.as_mut()) {
                                ms.remove_role = Some((uid, role_id.clone(), label.clone()));
                                ms.remove_at = event.position();
                                ms.more_roles = None;
                                cx.notify();
                            }
                        })),
                )
            })
            .into_any_element()
    }

    /// `getRoleBadges`: the first three badges, `+N` for the rest, `noRole`, and the green add button.
    fn ss_mem_roles_cell(&self, uid: i64, roles: &[RoleRef], can_manage: bool, cx: &mut Context<Self>) -> AnyElement {
        let tr = crate::i18n::tr;
        let mut cell = div().flex().flex_wrap().items_center().gap(px(8.0));
        if roles.is_empty() {
            cell = cell.child(
                div()
                    .text_size(px(12.0))
                    .line_height(px(16.0))
                    .italic()
                    .text_color(Theme::text_tertiary())
                    .child(tr("serverSettings.members.noRole")),
            );
        }
        for role in roles.iter().take(3) {
            cell = cell.child(self.ss_mem_role_badge(uid, role, can_manage, cx));
        }
        if roles.len() > 3 {
            cell = cell.child(
                Button::frame(SharedString::from(format!("ss-roles-more-{uid}")))
                    .px(px(6.0))
                    .py(px(4.0))
                    .rounded(px(4.0))
                    .bg(alpha(Theme::surface_overlay(), 0.6))
                    .text_size(px(12.0))
                    .line_height(px(16.0))
                    .text_color(Theme::text_tertiary())
                    .cursor_pointer()
                    .hover(|style| style.bg(alpha(Theme::surface_inset(), 0.6)).text_color(Theme::text_secondary()))
                    .child(SharedString::from(format!("+{}", roles.len() - 3)))
                    .on_click(cx.listener(move |this, event: &gpui::ClickEvent, _, cx| {
                        cx.stop_propagation();
                        if let Some(ms) = this.server_settings.as_mut().and_then(|s| s.members.as_mut()) {
                            ms.more_roles = if ms.more_roles.as_ref().map(|(user, _)| *user) == Some(uid) {
                                None
                            } else {
                                Some((uid, event.position()))
                            };
                            ms.remove_role = None;
                            cx.notify();
                        }
                    })),
            );
        }
        if can_manage {
            cell = cell.child(
                Button::frame(SharedString::from(format!("ss-mem-assign-{uid}")))
                    .p(px(4.0))
                    .rounded(px(4.0))
                    .border_1()
                    .border_color(alpha(tw::green_500(), 0.3))
                    .cursor_pointer()
                    .hover(|style| style.bg(alpha(tw::green_500(), 0.2)))
                    .simple_tooltip(
                        SharedString::from(format!("ss-mem-assign-tip-{uid}")),
                        tr("serverSettings.members.addRoleToMember"),
                    )
                    .child(icon("icons/lucide-plus.svg", 12.0, tw::green_400()))
                    .on_click(cx.listener(move |this, event: &gpui::ClickEvent, window, cx| {
                        cx.stop_propagation();
                        if let Some(ms) = this.server_settings.as_mut().and_then(|s| s.members.as_mut()) {
                            ms.assigner_open = if ms.assigner_open == Some(uid) { None } else { Some(uid) };
                            ms.assigner_bulk = false;
                            ms.assigner_at = event.position();
                            ms.role_search.update(cx, |input, cx| input.set_text("", cx));
                            ms.role_search.read(cx).focus(window);
                            cx.notify();
                        }
                    })),
            );
        }
        cell.into_any_element()
    }

    /// The join date: date over `time • how long ago`, with the long date as tooltip.
    fn ss_mem_joined_cell(&self, uid: i64, joined: Option<&str>, now: &chrono::DateTime<chrono::Local>) -> AnyElement {
        use chrono::{Datelike, Timelike};
        let tr = crate::i18n::tr;
        let Some(date) = joined.and_then(|text| chrono::DateTime::parse_from_rfc3339(text).ok()) else {
            return div().text_color(Theme::text_tertiary()).child("-").into_any_element();
        };
        let date = date.with_timezone(&chrono::Local);
        let elapsed = now.signed_duration_since(date);
        let (days, hours) = (elapsed.num_days(), elapsed.num_hours() % 24);
        let ago = if days == 0 {
            match hours {
                0 => tr("serverSettings.members.timeAgo.justNow").to_owned(),
                1 => tr("serverSettings.members.timeAgo.oneHour").to_owned(),
                n => crate::i18n::format("serverSettings.members.timeAgo.hours", &[("count", &n.to_string())]),
            }
        } else if days == 1 {
            tr("serverSettings.members.timeAgo.yesterday").to_owned()
        } else if days < 7 {
            crate::i18n::format("serverSettings.members.timeAgo.days", &[("count", &days.to_string())])
        } else if days < 30 {
            crate::i18n::format("serverSettings.members.timeAgo.weeks", &[("count", &(days / 7).to_string())])
        } else if days < 365 {
            crate::i18n::format("serverSettings.members.timeAgo.months", &[("count", &(days / 30).to_string())])
        } else {
            crate::i18n::format("serverSettings.members.timeAgo.years", &[("count", &(days / 365).to_string())])
        };
        let ymd = crate::dates::Ymd { y: date.year(), m: date.month(), d: date.day() };
        let short = crate::dates::label(ymd, crate::dates::DateStyle::Short);
        let long = format!(
            "{} {:02}:{:02}:{:02}",
            crate::dates::long_label(ymd),
            date.hour(),
            date.minute(),
            date.second()
        );
        div()
            .id(SharedString::from(format!("ss-mem-joined-{uid}")))
            .flex()
            .flex_col()
            .gap(px(4.0))
            .cursor_default()
            .simple_tooltip(SharedString::from(format!("ss-mem-joined-tip-{uid}")), long)
            .child(
                div()
                    .text_size(px(14.0))
                    .line_height(px(20.0))
                    .font(crate::theme::inter(FontWeight::MEDIUM))
                    .text_color(Theme::text_secondary())
                    .child(SharedString::from(short)),
            )
            .child(
                div()
                    .text_size(px(12.0))
                    .line_height(px(16.0))
                    .text_color(Theme::text_tertiary())
                    .child(SharedString::from(format!("{:02}:{:02} • {ago}", date.hour(), date.minute()))),
            )
            .into_any_element()
    }

    /// One row of the table.
    fn ss_mem_row(
        &mut self,
        m: &GuildMemberListItem,
        roles: &HashMap<String, RoleRef>,
        can_manage: bool,
        now: &chrono::DateTime<chrono::Local>,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let uid = m.user_id;
        let name = m
            .display_name
            .clone()
            .filter(|n| !n.is_empty())
            .or_else(|| m.nickname.clone().filter(|n| !n.is_empty()))
            .unwrap_or_else(|| m.username.clone());
        let owner = m.is_owner == Some(true);
        let member_roles = Self::ss_mem_resolved_roles(m, roles);
        let selected = self
            .server_settings
            .as_ref()
            .and_then(|s| s.members.as_ref())
            .is_some_and(|ms| ms.selected.contains(&uid));
        let toggle = move |this: &mut HomeView, cx: &mut Context<HomeView>| {
            if let Some(ms) = this.server_settings.as_mut().and_then(|s| s.members.as_mut()) {
                if !ms.selected.remove(&uid) {
                    ms.selected.insert(uid);
                }
                cx.notify();
            }
        };
        div()
            .id(SharedString::from(format!("ss-member-row-{uid}")))
            .w_full()
            .flex()
            .items_center()
            .border_b_1()
            .border_color(Theme::border_subtle())
            .cursor_pointer()
            .bg(if selected { alpha(Theme::surface_overlay(), 0.6) } else { alpha(Theme::surface_overlay(), 0.0) })
            .hover(move |style| style.bg(alpha(Theme::surface_overlay(), if selected { 0.8 } else { 0.3 })))
            .on_click(cx.listener(move |this, _, _, cx| toggle(this, cx)))
            .child(
                div().w(px(SELECT_W)).flex_none().pl(px(16.0)).child(
                    Checkbox::new(SharedString::from(format!("ss-member-check-{uid}")), selected).on_change(
                        cx.listener(move |this, _, _, cx| {
                            cx.stop_propagation();
                            toggle(this, cx);
                        }),
                    ),
                ),
            )
            .child(
                div().flex_1().min_w(px(160.0)).p(px(8.0)).child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(12.0))
                        .child(crate::profile_effects::avatar(m.user_id, 32., self.avatar(m.avatar_url.as_deref(), &name, 32.0, 12.0, cx), false))
                        .child(
                            div()
                                .flex()
                                .flex_col()
                                .min_w_0()
                                .child(
                                    div()
                                        .flex()
                                        .items_center()
                                        .gap(px(8.0))
                                        .child(
                                            div()
                                                .truncate()
                                                .text_size(px(15.0))
                                                .line_height(px(22.5))
                                                .font(crate::theme::inter(FontWeight::MEDIUM))
                                                .text_color(Theme::text_secondary())
                                                .child(crate::name_style::name(m.user_id, name)),
                                        )
                                        .when(owner, |line| {
                                            line.child(icon("icons/solar-crown-bold-duotone.svg", 16.0, tw::yellow_500()))
                                        }),
                                )
                                .child(
                                    div()
                                        .truncate()
                                        .text_size(px(14.0))
                                        .line_height(px(20.0))
                                        .text_color(Theme::text_tertiary())
                                        .child(SharedString::from(format!("@{}", m.username))),
                                ),
                        ),
                ),
            )
            .child(div().flex_1().min_w(px(160.0)).p(px(8.0)).child(self.ss_mem_roles_cell(uid, &member_roles, can_manage, cx)))
            .child(
                div()
                    .w(px(JOINED_W))
                    .flex_none()
                    .p(px(8.0))
                    .child(self.ss_mem_joined_cell(uid, m.joined_at.as_deref(), now)),
            )
            .child(div().w(px(ACTIONS_W)).flex_none().p(px(8.0)).when(can_manage && !owner, |cell| {
                cell.child(
                    Button::frame(SharedString::from(format!("ss-member-actions-{uid}")))
                        .size(px(32.0))
                        .rounded(px(8.0))
                        .cursor_pointer()
                        .relative()
                        .hover(|style| style.bg(alpha(Theme::surface_overlay(), 0.5)))
                        .child(crate::ui::anchor::probe(SharedString::from(format!("ss-member-actions-{uid}"))))
                        .child(icon("icons/solar-menu-dots-bold.svg", 16.0, Theme::text_tertiary()))
                        .on_click(cx.listener(move |this, event: &gpui::ClickEvent, window, cx| {
                            cx.stop_propagation();
                            this.ss_member_menu(uid, event.position(), window, cx)
                        })),
                )
            }))
            .into_any_element()
    }

    /// Roles of a member row as resolved chips: the role store first, the row's own fields otherwise; `all` is dropped.
    pub(super) fn ss_mem_resolved_roles(m: &GuildMemberListItem, roles: &HashMap<String, RoleRef>) -> Vec<RoleRef> {
        m.roles
            .as_ref()
            .into_iter()
            .flatten()
            .filter(|r| !matches!(r.name.as_deref(), Some("all" | "@all" | "@everyone")))
            .filter_map(|r| {
                let known = r
                    .id
                    .as_ref()
                    .and_then(|id| roles.get(id))
                    .or_else(|| roles.values().find(|role| r.name.as_deref() == Some(role.name.as_str())));
                known.cloned().or_else(|| {
                    Some(RoleRef {
                        id: r.id.clone()?,
                        name: r.name.clone()?,
                        color: r
                            .color
                            .as_deref()
                            .and_then(|s| {
                                s.strip_prefix('#')
                                    .and_then(|s| u32::from_str_radix(s, 16).ok())
                                    .or_else(|| s.parse().ok())
                            })
                            .unwrap_or(0),
                    })
                })
            })
            .collect()
    }

    /// The `+N` list and the remove confirmation: popovers anchored where they were opened.
    fn ss_mem_popovers(&self, ms: &MembersState, roles: &HashMap<String, RoleRef>, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let tr = crate::i18n::tr;
        let mut layers = Vec::new();
        if let Some((uid, at)) = ms.more_roles {
            let all = ms
                .members
                .as_ref()
                .and_then(|rows| rows.iter().find(|m| m.user_id == uid))
                .map(|m| Self::ss_mem_resolved_roles(m, roles))
                .unwrap_or_default();
            let close = cx.entity();
            let mut chips = div().flex().flex_wrap().gap(px(6.0));
            for role in &all {
                chips = chips.child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(6.0))
                        .px(px(8.0))
                        .py(px(4.0))
                        .rounded(px(4.0))
                        .bg(alpha(Theme::surface_overlay(), 0.6))
                        .text_size(px(12.0))
                        .line_height(px(16.0))
                        .font(crate::theme::inter(FontWeight::MEDIUM))
                        .text_color(Theme::text_primary())
                        .child(div().size(px(8.0)).flex_none().rounded_full().bg(role_tint(role.color)))
                        .child(SharedString::from(role.name.clone())),
                );
            }
            layers.push(
                crate::ui::popover(at)
                    .anchor(gpui::Corner::BottomLeft)
                    .width(px(256.0))
                    .on_dismiss(move |_, cx| {
                        close.update(cx, |this, cx| {
                            if let Some(ms) = this.server_settings.as_mut().and_then(|s| s.members.as_mut()) {
                                ms.more_roles = None;
                                cx.notify();
                            }
                        })
                    })
                    .child(
                        div()
                            .p(px(12.0))
                            .child(
                                div()
                                    .mb(px(8.0))
                                    .text_size(px(12.0))
                                    .line_height(px(16.0))
                                    .font(crate::theme::inter(FontWeight::MEDIUM))
                                    .text_color(Theme::text_tertiary())
                                    .child(SharedString::from(crate::i18n::format(
                                        "serverSettings.members.allRoles",
                                        &[("count", &all.len().to_string())],
                                    ))),
                            )
                            .child(chips),
                    )
                    .into_any_element(),
            );
        }
        if let Some((uid, role_id, name)) = ms.remove_role.clone() {
            let close = cx.entity();
            layers.push(
                crate::ui::popover(ms.remove_at)
                    .anchor(gpui::Corner::BottomLeft)
                    .width(px(224.0))
                    .on_dismiss(move |_, cx| close.update(cx, |this, cx| this.ss_members_close_dialog(cx)))
                    .child(
                        div()
                            .p(px(12.0))
                            .child(
                                div()
                                    .mb(px(10.0))
                                    .text_size(px(12.0))
                                    .line_height(px(16.0))
                                    .text_color(Theme::text_secondary())
                                    .child(
                                        div()
                                            .font(crate::theme::inter(FontWeight::MEDIUM))
                                            .text_color(Theme::text_primary())
                                            .child(SharedString::from(name.clone())),
                                    )
                                    .child(SharedString::from(
                                        crate::i18n::format("serverSettings.members.removeRoleConfirm", &[("role", "")])
                                            .trim_start()
                                            .to_owned(),
                                    )),
                            )
                            .child(
                                div()
                                    .flex()
                                    .gap(px(8.0))
                                    .child(
                                        Button::frame("ss-member-role-cancel")
                                            .flex_1()
                                            .h(px(28.0))
                                            .rounded(px(6.0))
                                            .border_1()
                                            .border_color(Theme::border_strong())
                                            .text_size(px(12.0))
                                            .text_color(Theme::text_secondary())
                                            .cursor_pointer()
                                            .hover(|style| style.bg(Theme::surface_overlay()))
                                            .child(tr("serverSettings.members.cancelButton"))
                                            .on_click(cx.listener(|this, _, _, cx| this.ss_members_close_dialog(cx))),
                                    )
                                    .child(
                                        Button::frame("ss-member-role-remove")
                                            .flex_1()
                                            .h(px(28.0))
                                            .rounded(px(6.0))
                                            .border_1()
                                            .border_color(alpha(tw::red_500(), 0.3))
                                            .bg(alpha(tw::red_500(), 0.2))
                                            .text_size(px(12.0))
                                            .text_color(tw::red_400())
                                            .cursor_pointer()
                                            .hover(|style| style.bg(alpha(tw::red_500(), 0.3)))
                                            .child(tr("serverSettings.members.removeButton"))
                                            .on_click(cx.listener(move |this, _, _, cx| {
                                                this.ss_member_toggle_role(vec![uid], role_id.clone(), false, cx);
                                                this.ss_members_close_dialog(cx);
                                            })),
                                    ),
                            ),
                    )
                    .into_any_element(),
            );
        }
        layers
    }

    /// The empty table: ghost, title, description and, while searching, the "show all" button.
    fn ss_mem_empty(&self, query: &str, cx: &mut Context<Self>) -> AnyElement {
        let tr = crate::i18n::tr;
        let searching = !query.trim().is_empty();
        div()
            .w_full()
            .p(px(48.0))
            .flex()
            .flex_col()
            .items_center()
            .child(div().mb(px(16.0)).child(icon("icons/solar-ghost-bold-duotone.svg", 64.0, Theme::text_muted())))
            .child(
                div()
                    .mb(px(8.0))
                    .text_size(px(18.0))
                    .line_height(px(28.0))
                    .font(crate::theme::inter(FontWeight::SEMIBOLD))
                    .text_color(Theme::text_secondary())
                    .child(tr(if searching { "serverSettings.members.noSearchResult" } else { "serverSettings.members.noMembers" })),
            )
            .child(
                div()
                    .max_w(px(448.0))
                    .mb(px(if searching { 24.0 } else { 0.0 }))
                    .text_center()
                    .text_size(px(14.0))
                    .line_height(px(20.0))
                    .text_color(Theme::text_tertiary())
                    .child(SharedString::from(if searching {
                        crate::i18n::format("serverSettings.members.noSearchResultDesc", &[("query", query)])
                    } else {
                        tr("serverSettings.members.noMembersDesc").to_owned()
                    })),
            )
            .when(searching, |empty| {
                empty.child(
                    Button::new("ss-members-empty-show-all", tr("serverSettings.members.showAllButton"))
                        .variant(ButtonVariant::Outline)
                        .size(ButtonSize::Sm)
                        .into_div()
                        .text_size(px(12.0))
                        .on_click(cx.listener(|this, _, _, cx| this.ss_member_close_search(cx))),
                )
            })
            .into_any_element()
    }

    /// The card frame of the loading and error states (`rounded-2xl border bg-surface-raised/40 p-8`).
    fn ss_mem_state_card(&self, body: AnyElement, danger: bool) -> AnyElement {
        div()
            .flex()
            .flex_col()
            .child(self.ss_mem_title(0, "", 0))
            .child(div().h(px(8.0)))
            .child(
                div()
                    .w_full()
                    .p(px(32.0))
                    .rounded(px(16.0))
                    .border_1()
                    .border_color(if danger { alpha(tw::red_800(), 0.7) } else { Theme::border_default() })
                    .bg(if danger { alpha(tw::red_900(), 0.2) } else { alpha(Theme::surface_raised(), 0.4) })
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(body),
            )
            .into_any_element()
    }

    pub(crate) fn ss_members(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        self.ss_members_ensure_loaded(window, cx);
        let Some(state) = self.server_settings.as_ref() else { return div().into_any_element() };
        let guild = state.guild_id.clone();
        let scroll = state.content_scroll.clone();
        let ms = state.members.as_ref().expect("members");
        let tr = crate::i18n::tr;
        let access = self.resolved_guild_access(&guild);
        let can_manage = access.has(MANAGE_MEMBERS);
        let can_kick = access.has(KICK_MEMBERS);
        let query = ms.query.clone();

        let Some(rows) = ms.members.as_deref() else {
            return self.ss_mem_state_card(
                crate::ui::spinner("ss-members-load", 32.0, Theme::accent_primary()).into_any_element(),
                false,
            );
        };
        if let Some(error) = ms.error.clone().filter(|_| !ms.searching && query.trim().is_empty() && rows.is_empty()) {
            return self.ss_mem_state_card(
                div()
                    .flex()
                    .flex_col()
                    .items_center()
                    .child(div().text_color(tw::red_400()).child(SharedString::from(error)))
                    .child(
                        Button::new("ss-members-retry", tr("serverSettings.members.retryButton"))
                            .variant(ButtonVariant::Outline)
                            .into_div()
                            .mt(px(16.0))
                            .on_click(cx.listener(|this, _, _, cx| {
                                if let Some(guild) = this.server_settings.as_ref().map(|s| s.guild_id.clone()) {
                                    this.ss_load_members_and_roles(guild, cx);
                                }
                            })),
                    )
                    .into_any_element(),
                true,
            );
        }

        let role_map: HashMap<String, RoleRef> = ms.roles.iter().map(|r| (r.id.clone(), r.clone())).collect();
        let all_selected = !rows.is_empty() && rows.iter().all(|m| ms.selected.contains(&m.user_id));
        let ids: Vec<i64> = rows.iter().map(|m| m.user_id).collect();
        let header = self.ss_mem_header(ms, rows.len(), cx);
        let bulk = (!ms.selected.is_empty() && can_manage).then(|| self.ss_mem_bulk_bar(ms, can_kick, cx));
        let popovers = self.ss_mem_popovers(ms, &role_map, cx);
        let (has_prev, has_next, loading) = (ms.previous_cursor.is_some(), ms.next_cursor.is_some(), ms.loading_more);
        let continuing = ms.current_cursor.is_some();
        let bulk_assigner = (ms.assigner_bulk && !ms.selected.is_empty())
            .then(|| self.ss_member_assigner(ms.selected.iter().copied().collect(), cx));
        let single_assigner = ms.assigner_open.map(|uid| self.ss_member_assigner(vec![uid], cx));

        let count = rows.len();
        let body = if count == 0 {
            self.ss_mem_empty(&query, cx)
        } else {
            let visible_rows: Vec<_> = rows.iter().map(|member| {
                let slot = crate::scroll_cull::cull::probe_dense(
                    window, cx, &scroll,
                    SharedString::from(format!("ss-members-row-{guild}-{}", member.user_id)),
                );
                let member = slot.visible.then(|| member.clone());
                (slot, member)
            }).collect();
            let now = chrono::Local::now();
            div()
                .w_full()
                .flex()
                .flex_col()
                .children(visible_rows.into_iter().map(|(slot, member)| {
                    let body = member.as_ref().map(|member| self.ss_mem_row(member, &role_map, can_manage, &now, cx));
                    slot.wrap_isolated(body)
                }))
                .into_any_element()
        };
        let table = div()
            .w_full()
            .rounded(px(16.0))
            .border_1()
            .border_color(Theme::border_default())
            .bg(alpha(Theme::surface_raised(), 0.4))
            .overflow_hidden()
            .flex()
            .flex_col()
            .child(self.ss_mem_table_head(all_selected, ids, cx))
            .child(body);
        let pager = div()
            .mt(px(16.0))
            .flex()
            .items_center()
            .justify_between()
            .child(
                div()
                    .text_size(px(12.0))
                    .line_height(px(16.0))
                    .text_color(Theme::text_muted())
                    .child(SharedString::from(format!(
                        "{}{}",
                        crate::i18n::format("serverSettings.members.membersShowing", &[("count", &count.to_string())]),
                        if continuing {
                            format!(" • {}", tr("serverSettings.members.pageContinuing"))
                        } else {
                            String::new()
                        }
                    ))),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.0))
                    .child(
                        // icon-only buttons: an empty label would add a gap and push the icon off centre
                        Button::icon_only("ss-members-prev", "icons/lucide-chevron-left.svg")
                            .variant(ButtonVariant::Outline)
                            .disabled(!has_prev || loading)
                            .on_click(cx.listener(|this, _, _, cx| this.ss_members_previous(cx)))
                            .into_div()
                            .h(px(32.0))
                            .w(px(40.0)),
                    )
                    .child(
                        Button::icon_only("ss-members-next", "icons/lucide-chevron-right.svg")
                            .variant(ButtonVariant::Outline)
                            .disabled(!has_next || loading)
                            .on_click(cx.listener(|this, _, _, cx| this.ss_members_load_more(cx)))
                            .into_div()
                            .h(px(32.0))
                            .w(px(40.0)),
                    ),
            );

        div()
            .id("ss-member-management")
            .capture_key_down(cx.listener(|this, event: &gpui::KeyDownEvent, window, cx| {
                if event.keystroke.modifiers.control && event.keystroke.key == "k" {
                    if let Some(ms) = this.server_settings.as_mut().and_then(|s| s.members.as_mut()) {
                        ms.search_open = true;
                        ms.search.read(cx).focus(window);
                    }
                    cx.stop_propagation();
                    cx.notify();
                }
            }))
            .w_full()
            .flex()
            .flex_col()
            .gap(px(12.0))
            .child(header)
            .children(bulk)
            .child(div().flex().flex_col().child(table).child(pager))
            .children(popovers)
            .children(single_assigner)
            .children(bulk_assigner)
            .into_any_element()
    }
}

