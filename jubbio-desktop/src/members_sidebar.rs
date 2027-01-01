//! Shared member row and virtual scrollport for the two sidebar surfaces.
pub(crate) mod edit;
use crate::{
    activity::Activity,
    home::{Fetch, HomeView},
    server::{Line, Member},
    theme::{alpha, tw, Theme},
    ui::{icon, scrollbar, GifHover, ScrollMetrics, ScrollTarget, SimpleTooltip},
};
use gpui::{div, prelude::*, px, AnyElement, Context, FontWeight, ListAlignment, ListState, SharedString};

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum MemberSurface {
    Server,
    GroupDm,
}

fn row_presence(surface: MemberSurface, member: &Member, live: Option<&serde_json::Value>) -> (i32, bool, Option<Activity>) {
    // The guild list and the account-wide presence cache can update at different times.
    // Only use live details that agree with the group the member is displayed in.
    let live = match surface {
        MemberSurface::Server if member.offline => return (0, false, None),
        MemberSurface::Server => live.filter(|row| row["status"].as_str().is_some_and(crate::members_presence::is_online)),
        MemberSurface::GroupDm => live,
    };
    let status = live.and_then(|row| row["status"].as_str()).unwrap_or(&member.status);
    let badge = match status {
        "online" | "streaming" | "mobile" => 1,
        "idle" => 2,
        "dnd" => 3,
        _ if surface == MemberSurface::Server => 1,
        _ => return (0, false, None),
    };
    let mobile = live.and_then(|row| row["mobile_online"].as_bool()).or(member.mobile_online).unwrap_or(false);
    let activity = match live {
        Some(row) => Activity::from_presence(row),
        None => Activity::from_presence(&serde_json::json!({ "status": status, "activities": member.activities })),
    };
    (badge, mobile, activity)
}

pub(crate) fn list_state() -> ListState {
    ListState::new(0, ListAlignment::Top, px(176.0))
}

/// Track positions alongside the virtual list keys. Message rendering should
/// never scan the member list or retain a stale copy of a member's roles.
#[derive(Default)]
pub(crate) struct MemberKeys {
    keys: Vec<String>,
    positions: std::collections::HashMap<i64, usize>,
}

impl MemberKeys {
    pub(crate) fn clear(&mut self) {
        self.keys.clear();
        self.positions.clear();
    }
}

pub(crate) fn sync_list(list: &ListState, index: &mut MemberKeys, rows: &[Line]) {
    let previous = &mut index.keys;
    let keys: Vec<_> = rows
        .iter()
        .map(|line| match line {
            Line::Header(_, key) => format!("header-{key}"),
            Line::Member(member) => format!("member-{}", member.user_id),
        })
        .collect();
    if *previous == keys {
        return;
    }
    if keys.is_empty() {
        // Splicing everything away leaves a scroll anchor at 0. A later
        // insertion at that anchor moves it past all of the new rows.
        list.reset(0);
        index.clear();
        return;
    }
    let prefix = previous.iter().zip(&keys).take_while(|(old, new)| old == new).count();
    let suffix = previous[prefix..]
        .iter()
        .rev()
        .zip(keys[prefix..].iter().rev())
        .take_while(|(old, new)| old == new)
        .count();
    list.splice(prefix..previous.len() - suffix, keys.len() - prefix - suffix);
    *previous = keys;
    index.positions.clear();
    index.positions.extend(rows.iter().enumerate().filter_map(|(position, line)| match line {
        Line::Member(member) => Some((member.user_id, position)),
        Line::Header(..) => None,
    }));
}

impl HomeView {
    pub(crate) fn visible_member(&self, guild: &str, user: i64) -> Option<&Member> {
        let server = self.server.as_ref()?;
        if self.data()?.guilds.get(server.guild)?.id != guild {
            return None;
        }
        let Fetch::Ready(rows) = &server.members else { return None };
        match rows.get(*server.members_keys.positions.get(&user)?)? {
            Line::Member(member) if member.user_id == user => Some(member),
            _ => None,
        }
    }

    pub(crate) fn open_sidebar_member_menu(
        &mut self,
        surface: MemberSurface,
        member: &Member,
        at: gpui::Point<gpui::Pixels>,
        window: &mut gpui::Window,
        cx: &mut Context<Self>,
    ) {
        use crate::ui::MenuEntry;
        let user = member.user_id;
        let own = self.data().is_some_and(|data| data.me.id == user);
        let guild = match surface {
            MemberSurface::Server => self.channel_sidebar_guild(),
            MemberSurface::GroupDm => None,
        };
        let mut entries = Vec::new();
        if let (Some(guild), Some((_, channel))) = (guild.as_deref(), self.open_scope()) {
            if self.may_mention_member(guild, &channel) {
                entries.push(MenuEntry::item(format!("mention:{channel}"), crate::i18n::tr("messageTools.mention")).icon(crate::ui::action_icons::MENTION));
            }
        }
        if surface == MemberSurface::Server && !own && self.message_can_moderate() {
            entries.push(
                MenuEntry::item("moderation", crate::i18n::tr("server.memberModeration"))
                    .icon("icons/solar-shield-bold-duotone.svg"),
            );
            let Some(guild) = guild.as_deref() else { return };
            if !member.owner {
                for (permission, action, label, icon) in [
                    (
                        4,
                        "ban",
                        "server.banFromServer",
                        "icons/solar-forbidden-bold-duotone.svg",
                    ),
                    (
                        2,
                        "kick",
                        "server.kickFromServer",
                        "icons/solar-user-minus-bold-duotone.svg",
                    ),
                    (
                        4_194_304,
                        "timeout",
                        if member.timed_out {
                            "server.updateTimeout"
                        } else {
                            "server.applyTimeout"
                        },
                        "icons/lucide-clock-tooltip.svg",
                    ),
                ] {
                    if self.guild_permission(guild, permission | 1_099_511_627_776) {
                        let entry = MenuEntry::item(action, crate::i18n::tr(label)).icon(icon);
                        entries.push(if matches!(action, "ban" | "kick") {
                            entry.destructive()
                        } else {
                            entry
                        });
                    }
                }
                if member.timed_out && self.guild_permission(guild, 4_194_304 | 1_099_511_627_776) {
                    entries.push(
                        MenuEntry::item("clear-timeout", crate::i18n::tr("server.clearTimeout"))
                            .icon("icons/lucide-clock-tooltip.svg"),
                    );
                }
            }
        }
        if surface == MemberSurface::GroupDm && !own {
            let owner = self
                .dm
                .as_ref()
                .and_then(|dm| self.data()?.dms.get(dm.index))
                .and_then(|dm| dm.owner_id);
            if self.data().is_some_and(|data| owner == Some(data.me.id)) {
                entries.push(
                    MenuEntry::item("remove", crate::i18n::tr("server.removeFromGroup"))
                        .icon("icons/solar-user-minus-bold-duotone.svg")
                        .destructive(),
                );
                if !member.owner {
                    entries.push(
                        MenuEntry::item("transfer", crate::i18n::tr("server.makeGroupOwner"))
                            .icon("icons/lucide-crown.svg")
                            .destructive(),
                    );
                }
            }
        }
        if let Some(guild) = guild.as_deref() {
            if !member.is_bot && !member.owner && self.can_grant_to_member(guild, user) {
                entries.push(
                    MenuEntry::item("grant-role", crate::i18n::tr("guildTools.grant"))
                        .icon("icons/solar-shield-user-bold-duotone.svg"),
                );
            }
            if own || self.guild_permission(guild, 35_184_372_088_832) {
                if !entries.is_empty() {
                    entries.push(MenuEntry::separator());
                }
                entries.push(
                    MenuEntry::item(
                        "edit",
                        crate::i18n::tr(if own {
                            "server.editServerProfile"
                        } else {
                            "server.editMemberProfile"
                        }),
                    )
                    .icon("icons/lucide-pencil.svg"),
                );
            }
        }
        if self.data().is_some_and(|data| {
            data.me
                .settings
                .pointer("/appearance/developerMode")
                .and_then(|v| v.as_bool())
                == Some(true)
        }) {
            if !entries.is_empty() {
                entries.push(MenuEntry::separator());
            }
            entries
                .push(MenuEntry::item("copy-id", crate::i18n::tr("server.copyUserId")).icon("icons/lucide-copy.svg"));
        }
        if entries.is_empty() {
            return;
        }
        self.show_menu(
            crate::menus::Owner::SidebarMember(surface, user, guild),
            entries,
            Vec::new(),
            at,
            window,
            cx,
        );
    }

    pub(crate) fn sidebar_member_picked(
        &mut self,
        surface: MemberSurface,
        user: i64,
        guild: Option<String>,
        action: &str,
        cx: &mut Context<Self>,
    ) {
        match action {
            "copy-id" => cx.write_to_clipboard(gpui::ClipboardItem::new_string(user.to_string())),
            "profile" => {
                let person = self.participant_from_any(user);
                let own = self.data().is_some_and(|data| data.me.id == user);
                self.open_profile_modal_for(user, person.and_then(|p| p.is_bot).unwrap_or(false), own, cx);
            }
            "moderation" | "ban" | "kick" | "timeout" | "clear-timeout"
                if surface == MemberSurface::Server =>
            {
                self.open_message_moderation(
                    &crate::app_api::Message {
                        author_id: user.to_string(),
                        ..Default::default()
                    },
                    cx,
                );
                if matches!(action, "ban" | "kick" | "timeout" | "clear-timeout") {
                    self.select_member_moderation_action(action, cx);
                }
            }
            "grant-role" if surface == MemberSurface::Server => {
                let Some(guild) = guild.as_deref() else { return };
                let Some(Fetch::Ready(rows)) = self.member_lines(surface) else { return };
                let Some(label) = rows.iter().find_map(|row| match row {
                    Line::Member(m) if m.user_id == user && !m.owner && !m.is_bot => {
                        Some(format!("{} · @{}", m.name, m.username))
                    }
                    _ => None,
                }) else { return };
                self.open_member_grant(guild, user, label, cx);
            }
            "edit" if surface == MemberSurface::Server => {
                if self.data().is_some_and(|data| data.me.id == user) {
                    if let Some(guild) = guild {
                        self.open_server_profile_settings(guild, cx);
                    }
                } else {
                    self.open_member_edit(user, cx);
                }
            }
            "remove" if surface == MemberSurface::GroupDm => self.group_member_action(user, false, cx),
            "transfer" if surface == MemberSurface::GroupDm => {
                if let Some(group) = self.dm.as_mut().and_then(|dm| dm.group_members.as_mut()) {
                    group.transfer = Some(user);
                }
                cx.notify();
            }
            _ => {}
        }
    }

    fn member_lines(&self, surface: MemberSurface) -> Option<&Fetch<Vec<Line>>> {
        match surface {
            MemberSurface::Server => self.server.as_ref().map(|state| &state.members),
            MemberSurface::GroupDm => self.dm.as_ref()?.group_members.as_ref().map(|state| &state.rows),
        }
    }

    pub(crate) fn member_sidebar(&mut self, surface: MemberSurface, width: f32, cx: &mut Context<Self>) -> AnyElement {
        let (list, request) = match surface {
            MemberSurface::Server => self.server.as_ref().map(|state| (state.members_list.clone(), state.members_request)),
            MemberSurface::GroupDm => self
                .dm
                .as_ref()
                .and_then(|dm| dm.group_members.as_ref())
                .map(|state| (state.list.clone(), state.request)),
        }
        .unwrap_or_else(|| (list_state(), 0));
        let body = match self.member_lines(surface) {
            Some(Fetch::Ready(rows)) if !rows.is_empty() => {
                let count = rows.len();
                if surface == MemberSurface::Server {
                    let view = cx.weak_entity();
                    list.set_scroll_handler(move |event, _, cx| {
                        if event.visible_range.end.saturating_add(12) >= count {
                            let view = view.clone();
                            cx.defer(move |cx| {
                                let _ = view.update(cx, |this, cx| this.load_more_members(cx));
                            });
                        }
                    });
                }
                let view = cx.weak_entity();
                gpui::list(list.clone(), move |index, _, cx| {
                    // React loads another page when the virtualized range approaches the end; the scroll
                    // handler alone can miss this when rows grow while the viewport is already at the bottom.
                    if surface == MemberSurface::Server && index + 12 >= count {
                        let loading = view.clone();
                        cx.defer(move |cx| {
                            let _ = loading.update(cx, |this, cx| this.load_more_members(cx));
                        });
                    }
                    view.update(cx, |this, cx| {
                        let row = match this.member_lines(surface) {
                            Some(Fetch::Ready(rows)) => rows.get(index).cloned(),
                            _ => None,
                        };
                        match row {
                            Some(Line::Header(title, key)) => {
                                let hover = format!("member-header-{key}");
                                let (label, count) = title.rsplit_once(" — ")
                                    .filter(|(_, count)| count.parse::<usize>().is_ok())
                                    .map_or((title.as_str(), None), |(label, count)| (label, Some(format!("— {count}"))));
                                let icon = key.split_once(':').and_then(|(_, role)| {
                                    let guild = this.data()?.guilds.get(this.server.as_ref()?.guild)?.id.clone();
                                    this.member_role_icon(&guild, [role], Some(true), &hover, cx)
                                });
                                div().debug_selector(|| hover.clone()).id(SharedString::from(hover.clone())).gif_hover(hover)
                                    .w_full()
                                    .h(px(32.0))
                                    .px(px(8.0))
                                    .pt(px(if index == 0 { 0.0 } else { 6.0 }))
                                    .flex()
                                    .items_center()
                                    .text_size(px(12.0))
                                    .font_weight(FontWeight::MEDIUM)
                                    .text_color(Theme::text_primary())
                                    .gap(px(6.0))
                                    .children(icon)
                                    .child(div()
                                        .debug_selector(|| format!("member-label-{key}"))
                                        .id(SharedString::from(format!("member-label-{key}")))
                                        .min_w_0()
                                        .max_w(px(150.0))
                                        .truncate()
                                        .simple_tooltip(format!("member-label-{key}"), label.to_owned())
                                        .child(this.member_gradient_header(&key, label.to_owned())))
                                    .children(count.map(|count| div()
                                        .debug_selector(|| format!("member-count-{key}"))
                                        .id(SharedString::from(format!("member-count-{key}")))
                                        .flex_none().child(count)))
                                    .into_any_element()
                            }
                            Some(Line::Member(member)) => this.member_sidebar_row(surface, member, cx),
                            None => div().into_any_element(),
                        }
                    })
                    .unwrap_or_else(|_| div().into_any_element())
                })
                .size_full()
                .into_any_element()
            }
            Some(Fetch::Failed(error)) => div()
                .p(px(12.0))
                .text_size(px(12.0))
                .text_color(Theme::text_muted())
                .child(error.clone())
                .child(
                    div()
                        .debug_selector(|| "members-retry".into())
                        .id("members-retry")
                        .pt(px(8.0))
                        .cursor_pointer()
                        .text_color(Theme::text_link())
                        .child(crate::i18n::tr("common.retry"))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            if surface == MemberSurface::GroupDm {
                                this.load_group_members(cx);
                            } else if let Some((guild, channel)) = this
                                .server
                                .as_ref()
                                .and_then(|s| s.channel.clone().map(|c| (s.guild, c)))
                            {
                                this.load_members(guild, channel, cx);
                            }
                        })),
                )
                .into_any_element(),
            Some(Fetch::Ready(_)) => div()
                .flex()
                .flex_col()
                .items_center()
                .gap(px(12.0))
                .py(px(32.0))
                .text_size(px(14.0))
                .text_color(Theme::text_muted())
                .when(surface == MemberSurface::Server, |d| {
                    d.child(icon("icons/solar-ghost-bold-duotone.svg", 40.0, Theme::text_tertiary()))
                })
                .child(crate::i18n::tr(if surface == MemberSurface::Server {
                    "server.membersEmpty"
                } else {
                    "dm.noMembers"
                }))
                .into_any_element(),
            Some(Fetch::Loading) => DeferredMembers { request }.into_any_element(),
            None => div().into_any_element(),
        };
        let id = if surface == MemberSurface::Server {
            "server-members-scrollbar"
        } else {
            "group-dm-members-scrollbar"
        };
        let content = div()
            .size_full()
            .relative()
            .p(px(8.0))
            .rounded(px(7.0))
            .bg(Theme::surface_raised())
            .child(body)
            .child(scrollbar(id, ScrollMetrics::from_list(&list), ScrollTarget::List(list)));
        let frame = div()
            .size_full()
            .rounded(px(8.0))
            .when(surface == MemberSurface::Server, |frame| {
                frame.p(px(1.0)).bg(gpui::linear_gradient(
                    135.0,
                    gpui::linear_color_stop(alpha(Theme::border_strong(), 0.4), 0.0),
                    gpui::linear_color_stop(alpha(Theme::border_default(), 0.2), 1.0),
                ))
            })
            .when(surface == MemberSurface::GroupDm, |frame| {
                frame.border_1().border_color(Theme::border_subtle())
            })
            .child(content);
        div()
            .w(px(width))
            .h_full()
            .flex_none()
            .min_h_0()
            .py(px(12.0))
            .pr(px(12.0))
            .child(frame)
            .into_any_element()
    }

    fn member_sidebar_row(&mut self, surface: MemberSurface, member: Member, cx: &mut Context<Self>) -> AnyElement {
        let id = member.user_id;
        let user_key = id.to_string();
        let live_user = self.stores.users.get(&user_key);
        let live_presence = self.stores.presence.get(&user_key);
        let (presence, mobile, activity) = row_presence(surface, &member, live_presence);
        let name = live_user
            .and_then(|row| row["display_name"].as_str())
            .filter(|name| !name.is_empty())
            .filter(|_| surface == MemberSurface::GroupDm)
            .unwrap_or(&member.name)
            .to_owned();
        let avatar = live_user
            .and_then(|row| row.get("avatar_url"))
            .map(|value| value.as_str())
            .unwrap_or(member.avatar.as_deref())
            .map(str::to_owned);
        let custom = live_presence
            .and_then(|row| row.get("custom_status"))
            .or_else(|| live_user.and_then(|row| row.get("custom_status")))
            .map(|custom| crate::profile_suggestions::status_edit(
                custom["text"].as_str().unwrap_or_default(),
                custom["emoji"].as_str().unwrap_or_default(),
            ))
            .unwrap_or_else(|| crate::profile_suggestions::status_edit(
                member.custom.as_deref().unwrap_or_default(),
                member.custom_emoji.as_deref().unwrap_or_default(),
            ));
        let active = self.user_popover.as_ref().is_some_and(|state| state.user_id == id);
        let row_id = format!(
            "member-{}-{id}",
            if surface == MemberSurface::Server {
                "server"
            } else {
                "group"
            }
        );
        let effect_id = if member.is_bot || self.stores.blocked_users.contains_key(&id.to_string()) { 0 } else { id };
        let effects = crate::profile_effects::visible(effect_id);
        let play = crate::ui::gif::hovered(&row_id);
        let face = self.avatar_in_row(&row_id, avatar.as_deref(), &name, 32., 12.0, effects.0[1].is_none().then_some(6.0), cx);
        let anchor = row_id.clone();
        let is_self = self.data().is_some_and(|data| data.me.id == id);
        let ink = member.color.map_or(Theme::text_secondary(), gpui::rgb);
        let guild = (surface == MemberSurface::Server).then(|| self.channel_sidebar_guild()).flatten();
        let role_icon = guild.as_deref().and_then(|guild| {
            self.member_role_icon(guild, member.role_ids.iter().map(String::as_str), Some(false), &row_id, cx)
        });
        let mut labels = div()
            .flex()
            .items_center()
            .gap(px(8.0))
            .min_w_0()
            .child(
                div()
                    .min_w_0()
                    .truncate()
                    .text_size(px(14.0))
                    .line_height(px(20.0))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(ink)
                    .child(if let Some(guild) = guild.as_deref() {
                        self.guild_role_name(guild, id, name, &member.role_ids, play)
                    } else {
                        crate::name_style::name(id, name)
                    }),
            )
            .when(member.is_bot, |row| row.children(self.bot_name_mark(id, &row_id, 16.0, cx)))
            .children(role_icon)
            .when(member.owner, |d| {
                d.child(
                    div()
                        .id(gpui::ElementId::Name(gpui::SharedString::from(format!("member-owner-{id}"))))
                        .flex_none()
                        .simple_tooltip(format!("member-owner-{id}"), crate::i18n::tr("server.serverOwner"))
                        .child(icon("icons/solar-crown-bold.svg", 16.0, tw::amber_400()).flex_none()),
                )
            })
            .when(member.is_bot, |d| {
                d.child(icon("icons/solar-global-bold-duotone.svg", 16.0, tw::emerald_400()).flex_none())
            })
            .when(member.booster, |d| {
                d.child(
                    icon(
                        "icons/solar-gas-station-bold-duotone.svg",
                        16.0,
                        Theme::accent_primary_text(),
                    )
                    .flex_none(),
                )
            })
            .when(member.timed_out && self.message_can_moderate(), |d| {
                d.child(icon("icons/lucide-clock-tooltip.svg", 12.0, tw::amber_400()).flex_none())
            });
        if let Some((label, url)) = member.staff.as_ref() {
            if let Some(image) = self.images.get(url, 24, cx) {
                labels = labels.child(
                    div()
                        .id("member-staff")
                        .size(px(16.0))
                        .flex_none()
                        .simple_tooltip(format!("member-staff-{id}"), label.clone())
                        .child(gpui::img(image).size_full().object_fit(gpui::ObjectFit::Contain)),
                );
            }
        }
        let detail = if presence == 0 {
            None
        } else if let Some(activity) = activity.as_ref() {
            Some(crate::activity::activity_line(activity, Some(140.0)))
        } else {
            custom.map(|(text, emoji)| {
                let emoji = self.profile_status_emoji(&emoji, cx);
                div()
                    .flex()
                    .items_center()
                    .gap(px(4.0))
                    .min_w_0()
                    .truncate()
                    .text_size(px(11.0))
                    .text_color(Theme::text_tertiary())
                    .children(emoji)
                    .when(!text.is_empty(), |row| row.child(div().min_w_0().truncate().child(text)))
                    .into_any_element()
            })
        };
        let menu_member = member.clone();
        div()
            .debug_selector(|| row_id.clone())
            .id(SharedString::from(row_id.clone()))
            .gif_hover(row_id)
            .relative()
            // a row of a virtualized `list` is laid out as a root: without a width it shrinks to its content
            .w_full()
            .h(px(44.0))
            .flex_none()
            .px(px(8.0))
            .flex()
            .items_center()
            .gap(px(8.0))
            .rounded(px(6.0))
            .cursor_pointer()
            .when(active, |d| d.bg(Theme::surface_overlay()))
            .when(!active, |d| d.hover(|s| s.bg(alpha(Theme::surface_overlay(), 0.8))))
            .when(presence == 0, |d| d.opacity(0.4))
            .children(crate::profile_effects::mini(effects, 44.0, false, play))
            .child(crate::ui::anchor::surface_probe(anchor.clone()))
            .child(
                div().relative().size(px(32.0)).flex_none().flex().items_center().justify_center()
                    .child(gpui::uniform_scale(face, crate::profile_effects::portrait_scale(effects)))
                    .children(crate::profile_effects::frame(effects, 32.0, play)).child(
                    div()
                        .absolute()
                        .right(px(-4.0))
                        .bottom(px(-4.0))
                        .child(crate::ui::presence::presence_badge(
                            presence,
                            mobile,
                            16.0,
                            3.0,
                            Theme::surface_raised(),
                        )),
                ),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .justify_center()
                    .child(labels)
                    .children(detail),
            )
            .on_click(cx.listener(move |this, event: &gpui::ClickEvent, _, cx| {
                if id <= 0 {
                    return;
                }
                if this.user_popover.as_ref().is_some_and(|state| state.user_id == id) {
                    this.close_user_popover(cx);
                    return;
                }
                let anchor = crate::ui::anchor::bounds(&anchor).unwrap_or_else(|| gpui::Bounds {
                    origin: event.position(),
                    size: gpui::size(px(0.0), px(0.0)),
                });
                match surface {
                    MemberSurface::Server => this.open_member_popover(id, is_self, anchor, cx),
                    MemberSurface::GroupDm => this.open_group_member_popover(id, is_self, anchor, cx),
                }
            }))
            .on_mouse_down(
                gpui::MouseButton::Right,
                cx.listener(move |this, event: &gpui::MouseDownEvent, window, cx| {
                    this.open_sidebar_member_menu(surface, &menu_member, event.position, window, cx);
                }),
            )
            .into_any_element()
    }
}

// Key the delay to the loading request. GPUI drops the state when the list replaces this element.
#[derive(IntoElement)]
struct DeferredMembers {
    request: u64,
}

impl RenderOnce for DeferredMembers {
    fn render(self, window: &mut gpui::Window, cx: &mut gpui::App) -> impl IntoElement {
        let visible = window.use_keyed_state(("member-skeleton", self.request), cx, |_, cx| {
            let timer = cx.background_executor().timer(std::time::Duration::from_millis(300));
            cx.spawn(async move |visible, cx| {
                timer.await;
                let _ = visible.update(cx, |visible, cx| {
                    *visible = true;
                    cx.notify();
                });
            })
            .detach();
            false
        });
        if *visible.read(cx) { member_skeleton() } else { div().into_any_element() }
    }
}

fn member_skeleton() -> AnyElement {
    let mut rows = div().debug_selector(|| "member-skeleton".into()).w_full().flex().flex_col();
    for count in [5, 3] {
        rows = rows.child(
            div()
                .mx(px(8.0))
                .my(px(8.0))
                .w(px(88.0))
                .h(px(14.0))
                .rounded(px(4.0))
                .bg(Theme::surface_inset()),
        );
        for _ in 0..count {
            rows = rows.child(
                div()
                    .h(px(44.0))
                    .px(px(8.0))
                    .flex()
                    .items_center()
                    .gap(px(8.0))
                    .child(div().size(px(32.0)).rounded(px(6.0)).bg(Theme::surface_inset()))
                    .child(
                        div()
                            .w(px(100.0))
                            .h(px(12.0))
                            .rounded(px(4.0))
                            .bg(Theme::surface_inset()),
                    ),
            );
        }
    }
    rows.into_any_element()
}

#[test]
fn empty_member_list_refills_at_the_first_role() {
    let list = list_state();
    let mut index = MemberKeys::default();
    let rows = [
        Line::Header("Online — 1".into(), "online:all".into()),
        Line::Member(crate::server::member_of(&serde_json::json!({"user_id": 17}), "online", 0)),
    ];
    sync_list(&list, &mut index, &rows);
    list.scroll_to(gpui::ListOffset { item_ix: 1, offset_in_item: px(5.) });
    sync_list(&list, &mut index, &[]);
    assert!(index.positions.is_empty());
    sync_list(&list, &mut index, &rows);
    assert_eq!(list.logical_scroll_top().item_ix, 0);
    assert_eq!(list.logical_scroll_top().offset_in_item, px(0.));
    assert_eq!(index.positions.get(&17), Some(&1));
}

#[cfg(test)]
#[gpui::test]
fn member_skeleton_waits_for_the_current_request(cx: &mut gpui::TestAppContext) {
    struct Fixture(Option<u64>);
    impl Render for Fixture {
        fn render(&mut self, _: &mut gpui::Window, _: &mut Context<Self>) -> impl IntoElement {
            div().size_full().children(self.0.map(|request| DeferredMembers { request }))
        }
    }

    cx.update(jubbio_ui::init);
    let (view, cx) = cx.add_window_view(|_, _| Fixture(Some(1)));
    let advance = |cx: &mut gpui::VisualTestContext, ms| {
        cx.run_until_parked();
        cx.executor().advance_clock(std::time::Duration::from_millis(ms));
        cx.run_until_parked();
        cx.update(|window, cx| window.draw(cx).clear());
        cx.debug_bounds("member-skeleton").is_some()
    };
    assert!(!advance(cx, 0));
    assert!(!advance(cx, 200));
    view.update(cx, |view, cx| { view.0 = Some(2); cx.notify(); });
    assert!(!advance(cx, 0));
    assert!(!advance(cx, 299));
    assert!(advance(cx, 1));
    view.update(cx, |view, cx| { view.0 = None; cx.notify(); });
    assert!(!advance(cx, 0));
}

#[test]
fn server_row_presence_follows_group_moves_despite_stale_cache() {
    use crate::members_presence::{apply, PresenceChange};
    use serde_json::json;

    let member = crate::server::member_of(&json!({"user_id": 1}), "offline", 0);
    let mut rows = vec![Line::Header("Offline — 1".into(), "offline:flat".into()), Line::Member(member)];
    let online = json!({
        "userId": "1", "state": "online", "mobile_online": true,
        "activities": [{"type": 0, "name": "Game"}]
    });
    assert_eq!(apply(&mut rows, &online, false), PresenceChange::Applied);
    let Line::Member(member) = &rows[1] else { panic!("missing online member") };
    let stale = json!({"status": "offline", "mobile_online": false, "activities": []});
    let (badge, mobile, activity) = row_presence(MemberSurface::Server, member, Some(&stale));
    assert_eq!(badge, 1);
    assert!(mobile);
    assert_eq!(activity.unwrap().name, "Game");

    let stale = json!({"status": "online", "mobile_online": true, "activities": online["activities"]});
    assert_eq!(apply(&mut rows, &json!({"userId": "1", "state": "offline"}), false), PresenceChange::Applied);
    let Line::Member(member) = &rows[1] else { panic!("missing offline member") };
    let (badge, mobile, activity) = row_presence(MemberSurface::Server, member, Some(&stale));
    assert_eq!(badge, 0);
    assert!(!mobile);
    assert!(activity.is_none());
}

#[test]
fn row_presence_keeps_live_details_for_online_members_and_group_dms() {
    use serde_json::json;

    let live = json!({"status": "dnd", "mobile_online": true});
    for (surface, group) in [(MemberSurface::Server, "online"), (MemberSurface::GroupDm, "offline")] {
        let member = crate::server::member_of(&json!({"user_id": 1}), group, 0);
        let (badge, mobile, _) = row_presence(surface, &member, Some(&live));
        assert_eq!(badge, 3);
        assert!(mobile);
    }
}

#[cfg(test)]
#[gpui::test]
fn sidebar_self_edit_selects_the_server_that_opened_the_menu(cx: &mut gpui::TestAppContext) {
    cx.update(|cx| {
        jubbio_ui::init(cx);
        crate::input::bind_keys(cx);
        let view = cx.new(|cx| HomeView::create(cx, false));
        view.update(cx, |view, cx| {
            view.bench_start("chat-history".into(), cx);
            let user = view.data().unwrap().me.id;
            view.data_mut().unwrap().guilds.push(crate::app_api::GuildSummary {
                id: "second".into(),
                name: "Second".into(),
                is_owner: Some(true),
                ..Default::default()
            });
            view.server.as_mut().unwrap().guild = 1;
            let origin = view.channel_sidebar_guild();
            view.server.as_mut().unwrap().guild = 0;
            view.sidebar_member_picked(MemberSurface::Server, user, origin, "edit", cx);
            let settings = view.settings.as_ref().unwrap();
            assert!(settings.active == crate::user_settings::Tab::ServerProfiles);
            let draft = settings.server_profile.as_ref().unwrap();
            assert_eq!(draft.guild.as_deref(), Some("second"));
            assert!(draft.loading);
        });
    });
}
