//! Shared member row and virtual scrollport for the two sidebar surfaces.
pub(crate) mod edit;
use crate::{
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

pub(crate) fn list_state() -> ListState {
    ListState::new(0, ListAlignment::Top, px(176.0))
}

pub(crate) fn sync_list(list: &ListState, previous: &mut Vec<String>, rows: &[Line]) {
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
    let prefix = previous.iter().zip(&keys).take_while(|(old, new)| old == new).count();
    let suffix = previous[prefix..]
        .iter()
        .rev()
        .zip(keys[prefix..].iter().rev())
        .take_while(|(old, new)| old == new)
        .count();
    list.splice(prefix..previous.len() - suffix, keys.len() - prefix - suffix);
    *previous = keys;
}

impl HomeView {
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
        let mut entries = Vec::new();
        if surface == MemberSurface::Server && !own && self.message_can_moderate() {
            entries.push(
                MenuEntry::item("moderation", crate::i18n::tr("server.memberModeration"))
                    .icon("icons/solar-shield-bold-duotone.svg"),
            );
            let guild = self.open_scope().and_then(|(guild, _)| guild).unwrap_or_default();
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
                    if self.guild_permission(&guild, permission | 1_099_511_627_776) {
                        let entry = MenuEntry::item(action, crate::i18n::tr(label)).icon(icon);
                        entries.push(if matches!(action, "ban" | "kick") {
                            entry.destructive()
                        } else {
                            entry
                        });
                    }
                }
                if member.timed_out && self.guild_permission(&guild, 4_194_304 | 1_099_511_627_776) {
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
        if surface == MemberSurface::Server {
            let guild = self.open_scope().and_then(|(guild, _)| guild).unwrap_or_default();
            if own || self.guild_permission(&guild, 35_184_372_088_832) {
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
            crate::menus::Owner::SidebarMember(surface, user),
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
            "edit" if surface == MemberSurface::Server => {
                if self.data().is_some_and(|data| data.me.id == user) {
                    self.open_settings(cx);
                    self.settings_select_tab(crate::user_settings::Tab::ServerProfiles, cx);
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
        let list = match surface {
            MemberSurface::Server => self.server.as_ref().map(|state| state.members_list.clone()),
            MemberSurface::GroupDm => self
                .dm
                .as_ref()
                .and_then(|dm| dm.group_members.as_ref())
                .map(|state| state.list.clone()),
        }
        .unwrap_or_else(list_state);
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
                            Some(Line::Header(title, _)) => div()
                                .w_full()
                                .h(px(32.0))
                                .px(px(8.0))
                                .pt(px(if index == 0 { 0.0 } else { 6.0 }))
                                .flex()
                                .items_center()
                                .text_size(px(12.0))
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(Theme::text_primary())
                                .child(title)
                                .into_any_element(),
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
            _ => member_skeleton(),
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
        let status = live_presence
            .and_then(|row| row["status"].as_str())
            .unwrap_or(&member.status);
        let mobile = live_presence
            .and_then(|row| row["mobile_online"].as_bool())
            .or(member.mobile_online)
            .unwrap_or(false);
        let presence = match status {
            "online" | "streaming" | "mobile" => 1,
            "idle" => 2,
            "dnd" => 3,
            _ => 0,
        };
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
            .map(|custom| {
                custom["text"]
                    .as_str()
                    .filter(|text| !text.is_empty())
                    .map(|text| (text.to_owned(), custom["emoji"].as_str().map(str::to_owned)))
            })
            .unwrap_or_else(|| member.custom.clone().map(|text| (text, member.custom_emoji.clone())));
        let activity = if let Some(live) = live_presence {
            crate::activity::Activity::from_presence(live)
        } else {
            crate::activity::Activity::from_presence(
                &serde_json::json!({ "status": status, "activities": member.activities }),
            )
        };
        let active = self.user_popover.as_ref().is_some_and(|state| state.user_id == id);
        let row_id = format!(
            "member-{}-{id}",
            if surface == MemberSurface::Server {
                "server"
            } else {
                "group"
            }
        );
        let face = self.avatar_in_row(&row_id, avatar.as_deref(), &name, 32.0, 12.0, Some(6.0), cx);
        let anchor = row_id.clone();
        let is_self = self.data().is_some_and(|data| data.me.id == id);
        let ink = member.color.map_or(Theme::text_secondary(), gpui::rgb);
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
                    .child(crate::name_style::name(id, name)),
            )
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
        let detail = if let Some(activity) = activity {
            let label = crate::i18n::format("member.playing", &[("name", &activity.name)]);
            let highlights = label.find(&activity.name).map(|start| {
                (
                    start..start + activity.name.len(),
                    gpui::HighlightStyle {
                        color: Some(Theme::text_secondary().into()),
                        font_weight: Some(FontWeight::MEDIUM),
                        ..Default::default()
                    },
                )
            });
            Some(
                div()
                    .flex()
                    .items_center()
                    .gap(px(4.0))
                    .max_w(px(140.0))
                    .min_w_0()
                    .child(icon("icons/solar-gamepad-bold.svg", 16.0, tw::green_500()).flex_none())
                    .child(
                        div()
                            .min_w_0()
                            .truncate()
                            .text_size(px(11.0))
                            .text_color(Theme::text_tertiary())
                            .child(gpui::StyledText::new(label).with_highlights(highlights)),
                    )
                    .into_any_element(),
            )
        } else {
            custom.map(|(text, emoji)| {
                let emoji = emoji.and_then(|emoji| {
                    let url = crate::friends::status::emoji_url(&emoji);
                    self.images.get_fit(&url, 16, cx)
                });
                div()
                    .flex()
                    .items_center()
                    .gap(px(4.0))
                    .min_w_0()
                    .truncate()
                    .text_size(px(11.0))
                    .text_color(Theme::text_tertiary())
                    .children(emoji.map(|image| {
                        gpui::img(image)
                            .size(px(16.0))
                            .flex_none()
                            .object_fit(gpui::ObjectFit::Contain)
                    }))
                    .child(div().min_w_0().truncate().child(text))
                    .into_any_element()
            })
        };
        let menu_member = member.clone();
        div()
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
            .child(crate::ui::anchor::surface_probe(anchor.clone()))
            .child(
                div().relative().size(px(32.0)).flex_none().child(face).child(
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

fn member_skeleton() -> AnyElement {
    let mut rows = div().w_full().flex().flex_col();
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
