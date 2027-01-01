use super::*;
use crate::i18n::tr;
use crate::permissions::{MANAGE_CHANNELS, MANAGE_GUILD};
use crate::theme::alpha;
use gpui::{ClipboardItem, Entity, ScrollHandle};
use std::collections::HashSet;

mod dialogs;
mod drag;
pub(super) use drag::{DragLabel, VoiceDrag};
mod forum;
mod joined;
pub(crate) use joined::{JoinedThread, JoinedRequest};
mod thread_row;
mod orientation;
mod virtual_list;
pub(crate) use virtual_list::SidebarRowKey;
pub(crate) use virtual_list::SidebarRow;
pub(crate) use virtual_list::SidebarLayout;
use dialogs::Operation;
pub(crate) use dialogs::SidebarDialog;
pub(crate) use orientation::OrientationPanel;

/// The faces of the typing indicator in a channel row (`size-4 -space-x-1.5`).
const TYPING_AVATAR: f32 = 16.0;
const TYPING_STEP: f32 = 10.0;
const PLUS: &str = "icons/lucide-plus.svg";
const CHECK: &str = crate::ui::action_icons::READ;
const EDIT: &str = "icons/solar-pen-bold-duotone.svg";
const COPY: &str = crate::ui::action_icons::COPY;
const DELETE: &str = "icons/solar-trash-bin-trash-bold-duotone.svg";

fn collapse_path(user: i64) -> Option<std::path::PathBuf> {
    Some(crate::platform::prefs_dir()?.join(format!("collapsed-categories-{user}.json")))
}

pub(crate) fn load_collapsed_categories(user: Option<i64>) -> HashSet<String> {
    user.and_then(collapse_path)
        .and_then(|path| std::fs::read(path).ok())
        .and_then(|data| serde_json::from_slice(&data).ok())
        .unwrap_or_default()
}

impl HomeView {
    pub(crate) fn sidebar_socket_event(&mut self, kind: &str, data: &Value) {
        if kind.starts_with("forum_post_") || kind.starts_with("forum.post.") || kind.starts_with("forum_thread_") {
            if let Some(channel) = crate::wire::id(&data["channel_id"])
                .or_else(|| crate::wire::id(&data["post"]["channel_id"]))
            {
                self.invalidate_sidebar_forum(&channel);
            }
        }
        if matches!(kind, "onboarding_member_updated" | "channel_prefs_updated") {
            if let Some(guild) = crate::wire::id(&data["guild_id"]) {
                let patch = data.get("data").unwrap_or(data);
                if let Some(current) = self.stores.onboarding_details.get_mut(&guild) {
                    let revision = crate::wire::uint(&patch["revision"]).unwrap_or(current.state.revision as u64);
                    if revision >= current.state.revision as u64 {
                        if let Ok(mut state) = serde_json::to_value(&current.state) {
                            crate::wire::merge(&mut state, patch);
                            if let Ok(updated) = serde_json::from_value(state) {
                                current.state = updated;
                            }
                        }
                    }
                }
            }
        }
    }

    pub(super) fn open_sidebar_header_menu(
        &mut self,
        index: usize,
        fallback: Point<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.sidebar_header_menu_is_open() {
            self.open_menu = None;
            cx.notify();
            return;
        }
        let Some(guild) = self.channel_sidebar_guild() else {
            return;
        };
        let at = crate::ui::anchor::bounds("server-header-dropdown")
            .map(|bounds| {
                gpui::point(
                    bounds.left() + (bounds.size.width - px(232.0)) / 2.0,
                    bounds.bottom() + px(8.0),
                )
            })
            .unwrap_or(fallback);
        let entries = self.sidebar_header_menu_entries(&guild);
        self.show_menu(
            crate::menus::Owner::ChannelSidebarHeader(guild, index),
            entries,
            vec![],
            at,
            window,
            cx,
        );
    }

    pub(crate) fn sidebar_header_menu_entries(&self, guild: &str) -> Vec<MenuEntry> {
        let rail = self.rail_menu_entries(guild);
        let get = |action: &str| rail.iter().find(|entry| entry.action.as_ref() == action).cloned();
        let mut entries: Vec<_> = ["fuel", "mark-read"].into_iter().filter_map(get).collect();
        let management: Vec<_> = ["applications", "server-settings", "invite"]
            .into_iter()
            .filter_map(get)
            .collect();
        if !management.is_empty() {
            entries.push(MenuEntry::separator());
            entries.extend(management);
        }
        entries.push(MenuEntry::separator());
        entries.extend(["notifications", "unmute", "mute"].into_iter().filter_map(get));
        entries.push(MenuEntry::separator());
        if let Some(leave) = get("leave") {
            entries.extend([leave, MenuEntry::separator()]);
        }
        entries.push(
            MenuEntry::item("server-profiles", tr("server.serverProfiles"))
                .icon("icons/solar-server-minimalistic-bold-duotone.svg"),
        );
        entries.extend(get("copy-id"));
        entries
    }

    pub(crate) fn sidebar_header_picked(
        &mut self,
        guild: String,
        index: usize,
        action: &str,
        menu: &Entity<crate::ui::Menu>,
        cx: &mut Context<Self>,
    ) {
        if self.channel_sidebar_guild().as_deref() != Some(guild.as_str()) {
            return;
        }
        if action == "server-profiles" {
            self.open_server_profile_settings(guild, cx);
        } else {
            self.rail_picked(guild, index, action, menu, cx);
        }
    }

    fn sidebar_channel_visible(&self, summary: Option<&Value>, id: &str, active: bool, show_all: bool) -> bool {
        let Some(summary) = summary else { return true };
        if summary["enabled"] == true
            && summary["guide_enabled"] == true
            && contains_id(&summary["resource_channel_ids"], id)
        {
            return false;
        }
        if active || show_all || self.sidebar_mentions(id) != 0 {
            return true;
        }
        if summary["enabled"] == true {
            !customized(summary) || contains_id(&summary["channel_ids"], id)
        } else {
            !contains_id(&summary["hidden_channel_ids"], id)
        }
    }

    fn sidebar_visibility_toggle(&self, guild: &str, cx: &mut Context<Self>) -> Option<AnyElement> {
        let state = self.server.as_ref()?;
        let summary = self.stores.onboarding.get(guild)?;
        if !customized(summary) || !(summary["enabled"] == true || self.resolved_guild_access(guild).has(MANAGE_GUILD))
        {
            return None;
        }
        Some(
            div()
                .id("sidebar-show-all-channels")
                .mx(px(12.0))
                .mt(px(4.0))
                .py(px(4.0))
                .text_center()
                .text_xs()
                .font_weight(FontWeight::MEDIUM)
                .underline()
                .text_color(Theme::accent_primary_text())
                .cursor_pointer()
                .hover(|s| s.opacity(0.8))
                .child(tr(if state.sidebar_show_all_channels {
                    "orientation.showMyChannels"
                } else {
                    "orientation.showAllChannels"
                }))
                .on_click(cx.listener(|this, _, _, cx| {
                    if let Some(state) = this.server.as_mut() {
                        state.sidebar_show_all_channels = !state.sidebar_show_all_channels;
                        cx.notify();
                    }
                }))
                .into_any_element(),
        )
    }

    fn sidebar_applications(&self, guild: &str, cx: &mut Context<Self>) -> Option<AnyElement> {
        let count = self.sidebar_pending_applications(guild)?;
        let guild = guild.to_owned();
        Some(
            div()
                .id("sidebar-applications")
                .mx(px(12.0))
                .mt(px(8.0))
                .px(px(12.0))
                .py(px(8.0))
                .flex()
                .items_center()
                .gap(px(8.0))
                .rounded(px(8.0))
                .cursor_pointer()
                .border_1()
                .border_color(alpha(Theme::accent_primary(), 0.22))
                .bg(alpha(Theme::accent_primary(), 0.08))
                .hover(|s| s.bg(Theme::interactive_hover()))
                .text_color(Theme::accent_primary_text())
                .child(crate::ui::icon(
                    "icons/solar-user-check-rounded-bold-duotone.svg",
                    16.0,
                    Theme::accent_primary_text(),
                ))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .text_xs()
                        .font_weight(FontWeight::MEDIUM)
                        .child(tr("serverSettings.onboarding.pendingApplications")),
                )
                .child(crate::home::count_badge(count, Theme::surface_base()))
                .child(crate::ui::icon(
                    "icons/lucide-chevron-right.svg",
                    14.0,
                    Theme::accent_primary_text(),
                ))
                .on_mouse_down(MouseButton::Right, |_, _, cx| cx.stop_propagation())
                .on_click(cx.listener(move |this, _, _, cx| this.open_guild_applications(guild.clone(), cx)))
                .into_any_element(),
        )
    }

    pub(super) fn sidebar_pending_applications(&self, guild: &str) -> Option<u64> {
        self.stores
            .pending_applications
            .get(guild)
            .copied()
            .filter(|count| *count != 0 && self.resolved_guild_access(guild).can_applications())
    }

    pub(crate) fn sidebar_join_voice(&mut self, guild: String, id: String, name: String, cx: &mut Context<Self>) {
        let target = (guild.clone(), id.clone(), name.clone());
        if self.guard_room(&guild, &id, true, move |this, cx| this.sidebar_join_voice(target.0, target.1, target.2, cx), cx) { return; }
        // the channel's own overrides decide; the server-wide permissions only where they are not known
        let mask = self.current_room(&guild, &id).and_then(|c| c.effective_permissions);
        let allowed = match mask {
            Some(mask) => {
                crate::chat::message_policy::channel_has_permission(Some(mask), crate::permissions::CONNECT)
            }
            None => self.resolved_guild_access(&guild).has(crate::permissions::CONNECT),
        };
        if allowed {
            self.join_voice(guild, id, name, cx);
        } else {
            self.voice.permission = Some(crate::voice::PermissionKind::Connect);
            cx.notify();
        }
    }

    fn sidebar_timeout(&self, guild: &str, cx: &mut Context<Self>) -> Option<AnyElement> {
        let timeout = self.stores.member_timeouts.get(guild)?;
        let remaining = timeout
            .until
            .checked_sub(chrono::Utc::now().timestamp() as u64)
            .filter(|seconds| *seconds > 0)?;
        let time = match remaining {
            0..=59 => format!("{remaining}{}", tr("time.secondsShort")),
            60..=3599 => format!(
                "{}{} {}{}",
                remaining / 60,
                tr("time.minutesShort"),
                remaining % 60,
                tr("time.secondsShort")
            ),
            3600..=86399 => format!(
                "{}{} {}{}",
                remaining / 3600,
                tr("time.hoursShort"),
                remaining / 60 % 60,
                tr("time.minutesShort")
            ),
            _ => format!(
                "{}{} {}{}",
                remaining / 86400,
                tr("time.daysShort"),
                remaining / 3600 % 24,
                tr("time.hoursShort")
            ),
        };
        let detail = timeout.reason.as_deref().map_or_else(
            || format!("{time} {}", tr("server.remaining")),
            |reason| format!("{time} {} · {reason}", tr("server.remaining")),
        );
        Some(
            div()
                .id("sidebar-timeout")
                .mx(px(10.0))
                .px(px(10.0))
                .py(px(8.0))
                .flex()
                .items_center()
                .gap(px(10.0))
                .rounded(px(8.0))
                .bg(alpha(Theme::surface_overlay(), 0.5))
                .cursor_pointer()
                .hover(|s| s.bg(alpha(Theme::surface_overlay(), 0.7)))
                .on_click(cx.listener({
                    let guild = guild.to_owned();
                    move |this, _, _, cx| this.open_timeout_modal(guild.clone(), cx)
                }))
                .child(
                    div()
                        .size(px(30.0))
                        .flex_none()
                        .flex()
                        .items_center()
                        .justify_center()
                        .rounded(px(8.0))
                        .bg(alpha(Theme::danger(), 0.2))
                        .child(crate::ui::icon("icons/lucide-clock-tooltip.svg", 16.0, Theme::danger())),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .flex()
                        .flex_col()
                        .child(
                            div()
                                .text_xs()
                                .font_weight(FontWeight::SEMIBOLD)
                                .child(tr("server.timedOut")),
                        )
                        .child(
                            div()
                                .truncate()
                                .text_size(px(11.0))
                                .text_color(Theme::text_muted())
                                .child(detail),
                        ),
                )
                .into_any_element(),
        )
    }

    pub(super) fn sidebar_fuel_bar(&self, guild: &str, raised: bool, cx: &mut Context<Self>) -> AnyElement {
        let row = self.stores.guild_fuel.get(guild);
        let tier = row
            .and_then(|row| crate::wire::uint(&row["boost_tier"]))
            .unwrap_or(0)
            .min(3);
        let level = row.and_then(|row| crate::wire::uint(&row["fuel_level"])).unwrap_or(0);
        let maximum = row
            .and_then(|row| crate::wire::uint(&row["tier_thresholds"]["tier3"]))
            .unwrap_or(100)
            .max(1);
        let tint = gpui::rgb(match tier {
            1 => 0x34d399,
            2 => 0xa78bfa,
            3 => 0xfbbf24,
            _ => 0xffffff,
        });
        let guild = guild.to_owned();
        div()
            .id("sidebar-fuel")
            .mt(px(8.0))
            .w_full()
            .px(px(10.0))
            .py(px(8.0))
            .flex()
            .items_center()
            .gap(px(10.0))
            .rounded(px(8.0))
            .cursor_pointer()
            .bg(alpha(Theme::surface_overlay(), 0.5))
            .hover(|s| s.bg(alpha(Theme::surface_overlay(), 0.7)))
            .child(
                div()
                    .size(px(30.0))
                    .flex_none()
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded(px(8.0))
                    .bg(alpha(tint, 0.3))
                    .text_color(tint)
                    .text_sm()
                    .font_weight(FontWeight::BOLD)
                    .child(tier.to_string()),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .gap(px(4.0))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .gap(px(4.0))
                            .child(
                                div().truncate().text_xs().font_weight(FontWeight::SEMIBOLD).child(
                                    crate::i18n::lookup(&format!("fuel.tierName{tier}"))
                                        .unwrap_or_else(|| tr("fuel.title")),
                                ),
                            )
                            .child(crate::ui::icon(
                                "icons/lucide-arrow-right.svg",
                                16.0,
                                Theme::text_muted(),
                            )),
                    )
                    .child(
                        div()
                            .w_full()
                            .h(px(8.0))
                            .rounded_full()
                            .bg(Theme::surface_inset())
                            .overflow_hidden()
                            .child(
                                div()
                                    .h_full()
                                    .w(gpui::relative((level as f32 / maximum as f32).min(1.0)))
                                    .rounded_full()
                                    .bg(tint),
                            ),
                    ),
            )
            .on_mouse_down(MouseButton::Right, |_, _, cx| cx.stop_propagation())
            .on_click(cx.listener(move |this, _, _, cx| this.open_guild_fuel(guild.clone(), cx)))
            .when(raised, |bar| bar.relative().child(crate::ui::raised_edge(8.0)))
            .into_any_element()
    }

    fn load_sidebar_fuel(&mut self, guild: &str, cx: &mut Context<Self>) {
        if self
            .stores
            .guild_fuel
            .get(guild)
            .is_some_and(|row| row["level_progress"].is_object())
            || !self.stores.sidebar_fuel_requested.insert(guild.to_owned())
        {
            return;
        }
        let guild = guild.to_owned();
        let target = guild.clone();
        let before = self.stores.guild_fuel.get(&guild).cloned();
        self.run_in_background(
            move |api| crate::rest::fuel::get_guild_fuel_status(&api, &target),
            move |this, result, cx| {
                if let Ok(status) = result {
                    if let Ok(mut row) = serde_json::to_value(status) {
                        if let Some(current) = this.stores.guild_fuel.get(&guild) {
                            if let Some(fields) = current.as_object() {
                                for (key, value) in fields {
                                    if before.as_ref().and_then(|old| old.get(key)) != Some(value) {
                                        row[key] = value.clone();
                                    }
                                }
                            }
                        }
                        this.stores.guild_fuel.insert(guild, row);
                        cx.notify();
                    }
                }
            },
            cx,
        );
    }

    pub(super) fn sidebar_typing(&mut self, channel: &str, cx: &mut Context<Self>) -> Option<AnyElement> {
        let typing = self.typing.get(channel)?;
        let me = self.me_id();
        let now = std::time::Instant::now();
        let users: Vec<_> = typing
            .iter()
            .filter(|(id, seen)| {
                me.as_deref() != Some(id.as_str()) && now.duration_since(**seen) < std::time::Duration::from_secs(10)
            })
            .take(3)
            .filter_map(|(id, _)| self.stores.users.get(id).cloned())
            .collect();
        let dot = || div().size(px(3.0)).rounded_full().bg(Theme::text_secondary());
        let avatars = users
            .into_iter()
            .enumerate()
            .map(|(index, row)| {
                let name = row["display_name"]
                    .as_str()
                    .or_else(|| row["username"].as_str())
                    .unwrap_or("?");
                div()
                    .absolute()
                    .top_0()
                    .left(px(index as f32 * TYPING_STEP))
                    .child(self.avatar(row["avatar_url"].as_str(), name, TYPING_AVATAR, 8.0, cx))
            })
            .collect::<Vec<_>>();
        if avatars.is_empty() {
            return None;
        }
        // The overlapping faces are placed by hand in a box of their exact width: with negative margins the layout
        // measures the stack narrower than it draws, and the faces spill out of the channel row.
        let stack = TYPING_AVATAR + (avatars.len() - 1) as f32 * TYPING_STEP;
        let selector = format!("sidebar-typing-{channel}");
        Some(
            div()
                .debug_selector(move || selector.clone())
                .flex_none()
                .flex()
                .items_center()
                .gap(px(4.0))
                .child(
                    div()
                        .flex_none()
                        .flex()
                        .items_center()
                        .gap(px(2.0))
                        .child(dot())
                        .child(dot())
                        .child(dot()),
                )
                .child(div().relative().flex_none().w(px(stack)).h(px(TYPING_AVATAR)).children(avatars))
                .into_any_element(),
        )
    }

    pub(super) fn sidebar_channel_actions(
        &self,
        channel: &Channel,
        manage: bool,
        group: SharedString,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let app = channel.channel_type == "app";
        let room_chat = app || matches!(channel.channel_type.as_str(), "voice" | "stage");
        if !room_chat && !manage {
            return None;
        }
        let id = channel.id.clone();
        let name = channel.name.clone();
        let kind = channel.channel_type.clone();
        let chat = id.clone();
        let chat_kind = if app { "app" } else { "voice" };
        let chat_selector = format!("sidebar-{chat_kind}-chat-{id}");
        let mut actions = div()
            .id("channel-actions")
            .absolute()
            .right(px(8.0))
            .top(px(8.0))
            .h(px(28.0))
            .flex()
            .items_center()
            .gap(px(2.0))
            .rounded(px(6.0))
            .bg(Theme::surface_overlay())
            .invisible()
            .group_hover(group, |s| s.visible());
        let button = |id, path, label| {
            div()
                .id(id)
                .size(px(26.0))
                .flex()
                .items_center()
                .justify_center()
                .rounded(px(6.0))
                .cursor_pointer()
                .hover(|s| s.bg(Theme::interactive_hover()))
                .child(crate::ui::icon(path, 14.0, Theme::text_secondary()))
                .simple_tooltip(id, label)
        };
        if room_chat {
            actions = actions.child(
                button(
                    if app { "app-chat" } else { "voice-chat" },
                    "icons/solar-chat-round-dots-bold-duotone.svg",
                    tr("server.openChat"),
                )
                .debug_selector(move || chat_selector.clone())
                .on_click(cx.listener(move |this, _, _, cx| {
                    cx.stop_propagation();
                    this.open_sidebar_room_chat(chat.clone(), app, cx);
                })),
            );
        }
        if manage {
            actions = actions.child(
                button(
                    "edit-channel",
                    "icons/solar-settings-bold.svg",
                    tr("server.channelSettings"),
                )
                .on_click(cx.listener(move |this, _, _, cx| {
                    cx.stop_propagation();
                    this.channel_menu_picked(id.clone(), name.clone(), kind.clone(), "channel-settings", cx);
                })),
            );
        }
        Some(actions.into_any_element())
    }

    fn sidebar_category_header(
        &self,
        category: &ChannelCategory,
        folded: bool,
        manage: bool,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let id = category.category_id.clone();
        let toggle_id = id.clone();
        let create_id = id.clone();
        let name = category.category_name.clone();
        let ink = alpha(Theme::text_tertiary(), 0.8);
        let header = div()
            .id(SharedString::from(format!("channel-category-{id}")))
            .flex()
            .items_center()
            .pl(px(12.0))
            .mb(px(2.0))
            .min_h(px(24.0))
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(move |this, e: &gpui::MouseDownEvent, window, cx| {
                    cx.stop_propagation();
                    if !this.has_server_preview() {
                        this.open_category_menu(id.clone(), name.clone(), e.position, window, cx);
                    }
                }),
            )
            .child(
                div()
                    .id("toggle")
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .items_center()
                    .gap(px(6.0))
                    .cursor_pointer()
                    .hover(|s| s.text_color(Theme::text_secondary()))
                    .text_color(ink)
                    .child(crate::ui::icon(
                        if folded {
                            "icons/lucide-chevron-right.svg"
                        } else {
                            "icons/lucide-chevron-down.svg"
                        },
                        14.0,
                        ink,
                    ))
                    .child(
                        div()
                            .min_w_0()
                            .truncate()
                            .text_size(px(13.0))
                            .child(category.category_name.clone()),
                    )
                    .on_click(cx.listener(move |this, _, _, cx| this.toggle_sidebar_category(&toggle_id, cx))),
            )
            .when(manage, |row| {
                row.child(
                    div()
                        .id("add")
                        .size(px(22.0))
                        .flex_none()
                        .flex()
                        .items_center()
                        .justify_center()
                        .rounded_sm()
                        .cursor_pointer()
                        .hover(|s| s.bg(alpha(Theme::surface_overlay(), 0.5)))
                        .simple_tooltip(format!("category-add-{create_id}"), tr("server.createChannel.title"))
                        .child(crate::ui::icon(PLUS, 14.0, ink))
                        .on_click(cx.listener(move |this, _, window, cx| {
                            this.open_sidebar_dialog(Operation::CreateChannel(Some(create_id.clone())), window, cx);
                        })),
                )
            });
        self.sidebar_sortable(
            drag::Item::Category(category.category_id.clone()),
            &category.category_name,
            header,
            manage,
            cx,
        )
    }

    fn toggle_sidebar_category(&mut self, id: &str, cx: &mut Context<Self>) {
        if self.has_server_preview() {
            return self.toggle_discovery_category(id, cx);
        }
        let path = self.data().and_then(|data| collapse_path(data.me.id));
        let Some(state) = self.server.as_mut() else { return };
        if !state.collapsed_categories.remove(id) {
            state.collapsed_categories.insert(id.to_owned());
        }
        if let Some(path) = path {
            if let Some(parent) = path.parent() {
                let _ = std::fs::create_dir_all(parent);
            }
            if let Ok(data) = serde_json::to_vec(&state.collapsed_categories) {
                let _ = std::fs::write(path, data);
            }
        }
        cx.notify();
    }

    pub(crate) fn channel_sidebar_guild(&self) -> Option<String> {
        let index = self.server.as_ref()?.guild;
        self.data()?.guilds.get(index).map(|guild| guild.id.clone())
    }

    pub(super) fn sidebar_channel_unread(&self, channel: &str) -> bool {
        let read = self.unread.channel(channel);
        read.unread != 0 || read.mentions != 0 || self.sidebar_thread_reads(channel).next().is_some()
    }

    fn sidebar_category_unread(&self, id: &str) -> Vec<String> {
        let Some(Fetch::Ready(categories)) = self.server.as_ref().map(|state| &state.channels) else {
            return vec![];
        };
        categories
            .iter()
            .find(|category| category.category_id == id)
            .into_iter()
            .flat_map(|category| &category.channels)
            .filter(|channel| channel.channel_type != "url" && self.sidebar_channel_unread(&channel.id))
            .flat_map(|channel| self.sidebar_read_ids(&channel.id))
            .collect()
    }

    fn sidebar_mark_read(&mut self, guild: String, channels: Vec<String>, cx: &mut Context<Self>) {
        if channels.is_empty() {
            return;
        }
        for batch in channels.chunks(100) {
            let channels = batch.to_vec();
            let guild = guild.clone();
            let checkpoints: Vec<_> = channels
                .iter()
                .map(|id| (id.clone(), self.unread.begin_read(id)))
                .collect();
            self.run_in_background(
                move |api| crate::rest::unread::acknowledge_guild_channels(&api, &guild, &channels),
                move |this, result, cx| {
                    if result.is_err() {
                        for (id, checkpoint) in checkpoints {
                            this.unread.rollback_read(&id, checkpoint);
                        }
                        cx.notify();
                    }
                },
                cx,
            );
        }
        cx.notify();
    }

    pub(super) fn channel_sidebar_menu_entries(&self, channel: &str, kind: &str) -> Vec<MenuEntry> {
        let mut entries = Vec::new();
        if kind != "url" {
            let mut notification = self.channel_notification_entries(channel);
            let mute = notification.pop();
            notification.pop();
            if matches!(kind, "voice" | "stage" | "app") {
                let action = if kind == "app" { "open-app-chat" } else { "open-voice-chat" };
                entries.push(MenuEntry::item(action, tr("server.openChat"))
                    .icon("icons/solar-chat-round-dots-bold-duotone.svg"));
                entries.push(MenuEntry::separator());
            }
            entries.extend([
                MenuEntry::item("mark-read", tr("server.markAsRead"))
                    .icon(CHECK)
                    .disabled(!self.sidebar_channel_unread(channel)),
                MenuEntry::separator(),
                MenuEntry::item("notification-settings", tr("notifications.settings"))
                    .icon("icons/solar-bell-bold-duotone.svg")
                    .submenu(notification)
                    .submenu_width(232.0),
            ]);
            entries.extend(mute);
        }
        let manage = self
            .channel_sidebar_guild()
            .is_some_and(|guild| self.resolved_guild_access(&guild).has(MANAGE_CHANNELS));
        let developer = self.message_developer_mode();
        if !entries.is_empty() && (manage || developer) {
            entries.push(MenuEntry::separator());
        }
        if manage {
            entries.push(MenuEntry::item("channel-settings", tr("server.editChannel")).icon(EDIT));
            entries.push(MenuEntry::item("clone-channel", tr("server.duplicateChannel.title")).icon(COPY));
            entries.push(MenuEntry::separator());
        }
        if kind != "url" {
            entries.push(MenuEntry::item("copy-channel-link", tr("guildTools.copyLink")).icon(COPY));
            let pinned = self.admin_channel_pinned(channel);
            // The web offers no pin on stages; one pinned earlier can still be released.
            if pinned || matches!(kind, "text" | "voice" | "announcement") {
                entries.push(
                    MenuEntry::item("personal-pin", tr(if pinned { "guildTools.unpin" } else { "guildTools.pin" }))
                        .icon(crate::ui::action_icons::PIN)
                        .description(tr("guildTools.pinHint")),
                );
            }
        }
        if developer {
            entries.push(MenuEntry::item("copy-id", tr("server.copyChannelId")).icon(COPY));
            if manage {
                entries.push(MenuEntry::separator());
            }
        }
        if manage {
            entries.push(
                MenuEntry::item("delete-channel", tr("server.deleteChannel"))
                    .icon(DELETE)
                    .destructive(),
            );
        }
        entries
    }

    pub(super) fn open_channel_menu(
        &mut self,
        id: String,
        name: String,
        kind: String,
        at: Point<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let entries = self.channel_sidebar_menu_entries(&id, &kind);
        if entries.is_empty() {
            return;
        }
        self.show_menu(
            crate::menus::Owner::Channel(id, name, kind),
            entries,
            vec![],
            at,
            window,
            cx,
        );
    }

    fn open_sidebar_room_chat(&mut self, channel: String, app: bool, cx: &mut Context<Self>) {
        let target = channel.clone();
        if self.guard_selected_room(&channel, move |this, cx| this.open_sidebar_room_chat(target, app, cx), cx) { return; }
        if self.open_scope().is_none_or(|(_, open)| open != channel) {
            self.open_channel_by_user(channel, cx);
        }
        if app {
            self.set_app_chat_open(true, cx);
        } else {
            self.voice.panel.chat_open = true;
            cx.notify();
        }
    }

    #[cfg(debug_assertions)]
    pub(crate) fn bench_sidebar_menu(&mut self, category: bool, cx: &mut Context<Self>) {
        let view = cx.entity();
        cx.defer(move |app| {
            for handle in app.windows() {
                let _ = handle.update(app, |root, window, app| {
                    if root.entity_id() != view.entity_id() { return }
                    view.update(app, |this, cx| {
                        if category {
                            this.open_category_menu("481".into(), "Topluluk".into(),
                                gpui::point(px(218.), px(204.)), window, cx);
                        } else {
                            this.open_channel_menu("482".into(), "tasarım".into(), "text".into(),
                                gpui::point(px(218.), px(276.)), window, cx);
                        }
                    });
                });
            }
        });
    }

    fn open_category_menu(
        &mut self,
        id: String,
        name: String,
        at: Point<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let manage = self
            .channel_sidebar_guild()
            .is_some_and(|guild| self.resolved_guild_access(&guild).has(MANAGE_CHANNELS));
        let developer = self.message_developer_mode();
        let mut entries = vec![MenuEntry::item("mark-read", tr("server.markCategoryAsRead"))
            .icon(CHECK)
            .disabled(self.sidebar_category_unread(&id).is_empty())];
        if manage || developer {
            entries.push(MenuEntry::separator());
        }
        if manage {
            entries.extend([
                MenuEntry::item("category-settings", tr("server.editCategory")).icon(EDIT),
                MenuEntry::separator(),
                MenuEntry::item("delete-category", tr("server.deleteCategory"))
                    .icon(DELETE)
                    .destructive(),
            ]);
        }
        if developer {
            if manage {
                entries.push(MenuEntry::separator());
            }
            entries.push(MenuEntry::item("copy-id", tr("server.copyCategoryId")).icon(COPY));
        }
        self.show_menu(crate::menus::Owner::Category(id, name), entries, vec![], at, window, cx);
    }

    pub(crate) fn channel_menu_picked(
        &mut self,
        id: String,
        name: String,
        kind: String,
        action: &str,
        cx: &mut Context<Self>,
    ) {
        let Some(guild) = self.channel_sidebar_guild() else {
            return;
        };
        let manage = self.resolved_guild_access(&guild).has(MANAGE_CHANNELS);
        if kind == "url" && !matches!(action, "channel-settings" | "clone-channel" | "copy-id" | "delete-channel") {
            return;
        }
        match action {
            "copy-channel-link" => self.admin_channel_action(&guild, &id, false, cx),
            "personal-pin" => self.admin_channel_action(&guild, &id, true, cx),
            "open-voice-chat" if matches!(kind.as_str(), "voice" | "stage") => self.open_sidebar_room_chat(id, false, cx),
            "open-app-chat" if kind == "app" => self.open_sidebar_room_chat(id, true, cx),
            "mark-read" => {
                if self.sidebar_channel_unread(&id) {
                    self.sidebar_mark_read(guild, self.sidebar_read_ids(&id), cx);
                }
            }
            "copy-id" if self.message_developer_mode() => cx.write_to_clipboard(ClipboardItem::new_string(id)),
            "channel-settings" if manage => self.open_channel_settings(guild, id, name, kind, cx),
            "clone-channel" if manage => self.set_sidebar_dialog(Operation::CloneChannel { id, name, kind: kind.to_string() }, cx),
            "delete-channel" if manage => self.set_sidebar_dialog(Operation::DeleteChannel { id, name }, cx),
            other if other.starts_with("level-") || other.starts_with("mute-") || other == "unmute" => {
                self.channel_notification_picked(guild, id, other, cx);
            }
            _ => {}
        }
    }

    pub(crate) fn category_menu_picked(&mut self, id: String, name: String, action: &str, cx: &mut Context<Self>) {
        let Some(guild) = self.channel_sidebar_guild() else {
            return;
        };
        let manage = self.resolved_guild_access(&guild).has(MANAGE_CHANNELS);
        match action {
            "mark-read" => self.sidebar_mark_read(guild, self.sidebar_category_unread(&id), cx),
            "copy-id" if self.message_developer_mode() => cx.write_to_clipboard(ClipboardItem::new_string(id)),
            "category-settings" if manage => self.open_category_settings(guild, id, name, cx),
            "delete-category" if manage => self.set_sidebar_dialog(Operation::DeleteCategory { id, name }, cx),
            _ => {}
        }
    }

    pub(crate) fn channel_sidebar_menu_picked(&mut self, action: &str, cx: &mut Context<Self>) {
        if let Some(operation) = create_operation(action) {
            self.set_sidebar_dialog(operation, cx);
        }
    }

    fn sidebar_create_from_menu(&mut self, action: &str, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(operation) = create_operation(action) {
            self.open_sidebar_dialog(operation, window, cx);
        }
    }
}

fn create_operation(action: &str) -> Option<Operation> {
    match action {
        "add-channel" => Some(Operation::CreateChannel(None)),
        "add-category" => Some(Operation::CreateCategory),
        _ => None,
    }
}

pub(crate) fn contains_id(value: &Value, id: &str) -> bool {
    value
        .as_array()
        .is_some_and(|ids| ids.iter().any(|value| crate::wire::id(value).as_deref() == Some(id)))
}

pub(crate) fn customized(summary: &Value) -> bool {
    let has_rows = |key: &str| summary[key].as_array().is_some_and(|rows| !rows.is_empty());
    if summary["enabled"] == true {
        summary["customized"] == true || !summary["completed_at"].is_null() || has_rows("channel_ids")
    } else {
        has_rows("hidden_channel_ids")
    }
}
