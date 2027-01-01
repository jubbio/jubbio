use super::*;
use std::borrow::Cow;
use std::collections::{HashMap, HashSet};

#[cfg(test)]
mod context_menu_tests;

#[derive(PartialEq, Eq)]
pub(crate) enum SidebarRowKey<'a> {
    Header,
    Category(Cow<'a, str>),
    Entry(Cow<'a, str>),
    Channel { id: Cow<'a, str>, participants: usize, threads: usize },
    GlobalDrop,
    Empty,
    Loading,
    Error,
    Bottom(u16),
}

impl SidebarRowKey<'_> {
    fn into_owned(self) -> SidebarRowKey<'static> {
        match self {
            Self::Category(id) => SidebarRowKey::Category(Cow::Owned(id.into_owned())),
            Self::Channel { id, participants, threads } => SidebarRowKey::Channel { id: Cow::Owned(id.into_owned()), participants, threads },
            Self::Entry(id) => SidebarRowKey::Entry(Cow::Owned(id.into_owned())),
            Self::Header => SidebarRowKey::Header,
            Self::GlobalDrop => SidebarRowKey::GlobalDrop,
            Self::Empty => SidebarRowKey::Empty,
            Self::Loading => SidebarRowKey::Loading,
            Self::Error => SidebarRowKey::Error,
            Self::Bottom(height) => SidebarRowKey::Bottom(height),
        }
    }
}

pub(crate) enum SidebarRow {
    Header,
    Entry(String),
    Category {
        category: usize,
        folded: bool,
        manage: bool,
    },
    Channel {
        category: usize,
        channel: usize,
        manage: bool,
        move_members: bool,
        global: bool,
        has_participants: bool,
    },
    GlobalDrop,
    Empty {
        manage: bool,
    },
    Loading,
    Error(String),
    Bottom(f32),
}

pub(crate) struct SidebarLayout {
    guild: String,
    open: Option<String>,
    active_forum: Option<String>,
    collapsed: HashSet<String>,
    show_all: bool,
    manage: bool,
    move_members: bool,
    onboarding: Option<Value>,
    unread_revision: Option<(u64, u64)>,
    voice_channels: HashMap<String, Value>,
    rooms: Vec<String>,
    bottom: f32,
}

impl HomeView {
    pub(in crate::server) fn channel_sidebar(&mut self, index: Option<usize>, cx: &mut Context<Self>) -> AnyElement {
        if index.is_none() {
            let Some(guest) = self.discovery_sidebar() else { return div().into_any_element() };
            return self.channel_sidebar_list(None, guest.list.clone(), cx);
        }
        let Some(guild) = self.channel_sidebar_guild() else {
            return div().into_any_element();
        };
        self.load_sidebar_fuel(&guild, cx);
        self.load_joined_threads(&guild, cx);
        self.sync_sidebar_rows(&guild);
        let Some(state) = self.server.as_ref() else {
            return div().into_any_element();
        };
        let list = state.channels_list.clone();
        self.channel_sidebar_list(index, list, cx)
    }

    fn sync_sidebar_rows(&mut self, guild: &str) {
        let access = self.resolved_guild_access(guild);
        let manage = access.has(MANAGE_CHANNELS);
        let move_members = access.has(crate::permissions::MOVE_MEMBERS);
        let summary = self.stores.onboarding.get(guild);
        let Some(state) = self.server.as_ref() else {
            return;
        };
        // A thread beside its channel does not change the channel that is selected here.
        let split = self.thread_split().is_some();
        let primary = self.primary_channel();
        let open = primary.as_deref();
        let active_forum = state.forum.as_ref().filter(|_| !split).map(|forum| forum.channel.as_str());
        let unread_revision = (summary.is_some() || !state.collapsed_categories.is_empty())
            .then(|| (self.unread.sidebar_revision(), self.forum_unread.sidebar_revision));
        let roster = self.guild_voice_roster(guild);
        let voices = roster.as_deref();
        let bottom = if self.nav_vertical() && self.voice.status != crate::voice::VoiceStatus::Idle {
            208.0
        } else {
            112.0
        };
        let protected = self.protected_rooms(guild).unwrap_or_default();
        if state.sidebar_layout.as_ref().is_some_and(|layout| {
            layout.rooms.iter().map(String::as_str).eq(protected.iter().map(|room| room.id.as_str())) &&
            layout.guild == guild && layout.open.as_deref() == open
                && layout.active_forum.as_deref() == active_forum
                && layout.collapsed == state.collapsed_categories
                && layout.show_all == state.sidebar_show_all_channels
                && layout.manage == manage && layout.move_members == move_members
                && layout.onboarding.as_ref() == summary && layout.unread_revision == unread_revision
                && layout.bottom == bottom && layout.voice_channels.len() == voices.map_or(0, HashMap::len)
                && voices.is_none_or(|voices| voices.iter().all(|(user, row)| {
                    layout.voice_channels.get(user) == Some(&row["channel_id"])
                }))
        }) {
            return;
        }

        let mut rows = vec![SidebarRow::Header];
        let mut keys = vec![SidebarRowKey::Header];
        let mut voice_counts = HashMap::<String, usize>::new();
        let mut voice_channels = HashMap::new();
        for (user, row) in voices.into_iter().flatten() {
            voice_channels.insert(user.clone(), row["channel_id"].clone());
            if let Some(channel) = crate::wire::id(&row["channel_id"]) {
                *voice_counts.entry(channel).or_default() += 1;
            }
        }
        match &state.channels {
            Fetch::Ready(categories)
                if categories
                    .iter()
                    .any(|c| c.category_id != "0" || !c.channels.is_empty()) =>
            {
                if manage && categories.iter().all(|c| c.category_id != "0" || c.channels.is_empty()) {
                    rows.push(SidebarRow::GlobalDrop);
                    keys.push(SidebarRowKey::GlobalDrop);
                }
                for (category_index, category) in categories.iter().enumerate() {
                    let global = category.category_id == "0";
                    let folded = !global && state.collapsed_categories.contains(&category.category_id);
                    if !global {
                        rows.push(SidebarRow::Category {
                            category: category_index,
                            folded,
                            manage,
                        });
                        keys.push(SidebarRowKey::Category(Cow::Borrowed(&category.category_id)));
                    }
                    for (channel_index, channel) in self.admin_order_channels(guild, &category.category_id, &category.channels) {
                        let active = open == Some(channel.id.as_str()) || active_forum == Some(channel.id.as_str());
                        if !self.sidebar_channel_visible(summary, &channel.id, active, state.sidebar_show_all_channels)
                            || folded && !active && !self.sidebar_channel_unread(&channel.id)
                        {
                            continue;
                        }
                        let participants = voice_counts.get(&channel.id).copied().unwrap_or(0);
                        let mut threads_count = self.joined_threads(guild, &channel.id).len();
                        if global && channel.channel_type == "forum" {
                            if let Some(Fetch::Ready(threads)) =
                                self.stores.sidebar_forum_subscriptions.get(&channel.id)
                            {
                                threads_count = threads
                                    .iter()
                                    .filter(|thread| {
                                        !thread.is_archived || open == Some(thread.thread_channel_id.as_str())
                                    })
                                    .count();
                            }
                        }
                        rows.push(SidebarRow::Channel {
                            category: category_index,
                            channel: channel_index,
                            manage,
                            move_members,
                            global,
                            has_participants: participants != 0,
                        });
                        keys.push(SidebarRowKey::Channel { id: Cow::Borrowed(&channel.id), participants, threads: threads_count });
                    }
                }
            }
            Fetch::Ready(_) => {
                rows.push(SidebarRow::Empty { manage });
                keys.push(SidebarRowKey::Empty);
            }
            Fetch::Loading => {
                rows.push(SidebarRow::Loading);
                keys.push(SidebarRowKey::Loading);
            }
            Fetch::Failed(error) => {
                rows.push(SidebarRow::Error(error.clone()));
                keys.push(SidebarRowKey::Error);
            }
        }
        // A locked room may only be advertised in /tools. It is an entry action,
        // never a synthetic channel with history, drag targets or voice members.
        if let Fetch::Ready(categories) = &state.channels {
            if !protected.is_empty() {
                let mut listed: HashSet<_> = categories.iter()
                    .flat_map(|category| category.channels.iter().map(|channel| channel.id.as_str()))
                    .collect();
                let missing: Vec<_> = protected.iter().filter(|room| {
                    matches!(room.kind.as_str(), "voice" | "text")
                        && room.id.parse::<i64>().is_ok_and(|id| id > 0)
                        && listed.insert(room.id.as_str())
                        && self.sidebar_channel_visible(summary, &room.id, false, state.sidebar_show_all_channels)
                }).collect();
                if !missing.is_empty() {
                    if matches!(rows.last(), Some(SidebarRow::Empty { .. })) {
                        rows.pop();
                        keys.pop();
                    }
                    let at = rows.iter().position(|row| matches!(row, SidebarRow::Category { .. })).unwrap_or(rows.len());
                    rows.splice(at..at, missing.iter().map(|room| SidebarRow::Entry(room.id.clone())));
                    keys.splice(at..at, missing.iter().map(|room| SidebarRowKey::Entry(Cow::Borrowed(room.id.as_str()))));
                }
            }
        }
        rows.push(SidebarRow::Bottom(bottom));
        keys.push(SidebarRowKey::Bottom(bottom as u16));
        let old = &state.sidebar_row_keys;
        let changed = if old == &keys {
            drop(keys);
            None
        } else {
            let prefix = old.iter().zip(&keys).take_while(|(a, b)| a == b).count();
            let suffix = old[prefix..].iter().rev().zip(keys[prefix..].iter().rev())
                .take_while(|(a, b)| a == b).count();
            let next = keys.into_iter().map(SidebarRowKey::into_owned).collect();
            Some((prefix..old.len() - suffix, next, suffix))
        };
        let layout = SidebarLayout {
            rooms: protected.iter().map(|room| room.id.clone()).collect(),
            guild: guild.to_owned(), open: primary.clone(), active_forum: active_forum.map(str::to_owned),
            collapsed: state.collapsed_categories.clone(), show_all: state.sidebar_show_all_channels,
            manage, move_members, onboarding: summary.cloned(), unread_revision, voice_channels, bottom,
        };
        let Some(state) = self.server.as_mut() else { return };
        if let Some((range, next, suffix)) = changed {
            let next: Vec<_> = next;
            state.channels_list.splice(range.clone(), next.len() - range.start - suffix);
            state.sidebar_row_keys = next;
        }
        state.sidebar_rows = rows;
        state.sidebar_layout = Some(layout);
    }

    fn channel_sidebar_list(&self, index: Option<usize>, list: gpui::ListState, cx: &mut Context<Self>) -> AnyElement {
        let view = cx.weak_entity();
        let body = gpui::list(list.clone(), move |row, _, cx| {
            view.update(cx, |this, cx| this.sidebar_virtual_row(index, row, cx))
                .unwrap_or_else(|_| div().into_any_element())
        })
        .size_full();
        div()
            .id("channels")
            .flex_1()
            .min_w_0()
            .h_full()
            .relative()
            .flex()
            .flex_col()
            .bg(Theme::surface_raised())
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(move |this, event: &gpui::MouseDownEvent, window, cx| {
                    if index.is_none() { return; }
                    let Some(guild) = this.channel_sidebar_guild() else {
                        return;
                    };
                    let access = this.resolved_guild_access(&guild);
                    let mut entries = vec![];
                    if access.has(MANAGE_CHANNELS) {
                        entries.push(MenuEntry::item("add-channel", tr("server.addChannel")).icon(PLUS));
                    }
                    if access.has(MANAGE_CHANNELS) || access.has(MANAGE_GUILD) {
                        entries.push(MenuEntry::item("add-category", tr("server.createCategory.title")).icon(PLUS));
                    }
                    if !entries.is_empty() {
                        this.show_menu(
                            crate::menus::Owner::ChannelSidebar,
                            entries,
                            vec![],
                            event.position,
                            window,
                            cx,
                        );
                    }
                }),
            )
            .children(self.tour_probe(crate::app_tour::Target::Channels))
            .child(body)
            .child(crate::ui::scrollbar(
                "server-channels-scrollbar",
                crate::ui::ScrollMetrics::from_list(&list),
                crate::ui::ScrollTarget::List(list),
            ))
            .into_any_element()
    }

    fn sidebar_room_entry(&self, id: &str, cx: &mut Context<Self>) -> AnyElement {
        let Some(guild) = self.channel_sidebar_guild() else {
            return div().into_any_element();
        };
        let Some(room) = self.protected_rooms(&guild).and_then(|rs| rs.iter().find(|r| r.id == id)) else {
            return div().into_any_element();
        };
        let id = id.to_owned();
        let name = room.name.clone();
        let voice = room.kind == "voice";
        let button = div()
            .id(SharedString::from(format!("room-entry-{id}")))
            .debug_selector({
                let id = id.clone();
                move || format!("sidebar-channel-{id}")
            })
            .mx(px(12.)).h(px(CHANNEL_ROW)).px(px(CHANNEL_ROW_HORIZONTAL_PADDING))
            .flex().items_center().gap(px(12.)).rounded(px(CHANNEL_ROW_RADIUS))
            .cursor_pointer().hover(|style| style.bg(alpha(Theme::surface_overlay(), 0.5)))
            .child(div().size(px(CHANNEL_TILE)).flex_none().flex().items_center().justify_center()
                .child(crate::ui::icon(channel_type_icon(&room.kind), CHANNEL_ICON_SIZE, Theme::text_tertiary())))
            .child(div().flex_1().min_w_0().truncate().text_size(px(13.))
                .font(crate::theme::inter(FontWeight::MEDIUM)).text_color(Theme::text_tertiary()).child(name.clone()))
            .when(room.is_nsfw, |row| row.child(
                div().id(SharedString::from(format!("room-age-{id}")))
                    .flex_none().flex().items_center().gap(px(4.))
                    .text_size(px(12.)).line_height(px(16.)).font_weight(FontWeight::SEMIBOLD)
                    .text_color(crate::theme::tw::orange_400())
                    .simple_tooltip(format!("room-age-tip-{id}"), tr("guildTools.restricted"))
                    .child(crate::ui::icon(crate::ui::action_icons::SECURITY_WARNING, 18., crate::theme::tw::orange_400()))
                    .child("18+"),
            ))
            .child(Self::sidebar_room_key(&id))
            .on_mouse_down(MouseButton::Right, |_, _, cx| cx.stop_propagation())
            .on_click(cx.listener(move |this, _, _, cx| {
                if this.channel_sidebar_guild().as_ref() != Some(&guild) { return; }
                if voice {
                    this.guild_open_voice(guild.clone(), id.clone(), name.clone(), cx);
                } else {
                    this.open_channel_by_user(id.clone(), cx);
                }
            }));
        div().w_full().pb(px(2.)).flex().flex_col().child(button).into_any_element()
    }

    fn sidebar_virtual_row(&mut self, index: Option<usize>, row: usize, cx: &mut Context<Self>) -> AnyElement {
        let primary = self.primary_channel();
        let thread = self.thread_split().map(|(_, thread)| thread);
        let (rows, categories, active, orientation) = match index {
            Some(index) => {
                let Some(state) = self.server.as_ref().filter(|state| state.guild == index) else {
                    return div().into_any_element();
                };
                let categories = match &state.channels {
                    Fetch::Ready(data) => Some(data.as_slice()),
                    _ => None,
                };
                (&state.sidebar_rows, categories, primary.as_deref(), state.orientation.is_some())
            }
            None => {
                let Some(guest) = self.discovery_sidebar() else { return div().into_any_element() };
                (&guest.rows, Some(guest.categories.as_slice()), guest.selected.as_deref(), false)
            }
        };
        let Some(item) = rows.get(row) else { return div().into_any_element() };
        match item {
            SidebarRow::Header => {
                let Some(index) = index else {
                    let Some(guild) = self.discovery_sidebar_guild() else { return div().into_any_element() };
                    return div().w_full().flex().flex_col().child(self.sidebar_guild_card(guild, None, cx)).into_any_element();
                };
                let Some(guild) = self.channel_sidebar_guild() else {
                    return div().into_any_element();
                };
                let applications = self.sidebar_applications(&guild, cx);
                let header = self.server_header_card(index, cx);
                let links = self.sidebar_orientation_links(&guild, cx);
                // React closes the orientation block (guide / channels & roles / show-all toggle) with
                // `<div role="separator" className="mt-1.5 h-px bg-border-strong/60" />` inside its `mx-3`.
                let separator = links.is_some().then(|| {
                    div().mx(px(12.0)).my(px(6.0)).h(px(1.0)).flex_none().bg(alpha(Theme::border_strong(), 0.6))
                });
                div()
                    .w_full()
                    .flex()
                    .flex_col()
                    // Row-specific handlers run first. Keep other header controls off the list menu.
                    .on_mouse_down(MouseButton::Right, |_, _, cx| cx.stop_propagation())
                    .children(applications)
                    .child(header)
                    .child(self.guild_event_button(&guild, cx))
                    .child(self.guild_admin_button(&guild, cx))
                    .children(links)
                    .children(self.sidebar_visibility_toggle(&guild, cx))
                    .children(separator)
                    .children(self.sidebar_timeout(&guild, cx))
                    .into_any_element()
            }
            SidebarRow::Category {
                category,
                folded,
                manage,
            } => {
                let (category, folded, manage) = (*category, *folded, *manage);
                let Some(category) = categories.and_then(|categories| categories.get(category)) else {
                    return div().into_any_element();
                };
                div()
                    .debug_selector(|| format!("sidebar-category-{}", category.category_id))
                    .w_full()
                    .pr(px(12.0))
                    .pt(px(10.0))
                    .child(self.sidebar_category_header(category, folded, manage, cx))
                    .into_any_element()
            }
            SidebarRow::Entry(id) => self.sidebar_room_entry(id, cx),
            SidebarRow::Channel {
                category,
                channel,
                manage,
                move_members,
                global,
                has_participants,
            } => {
                let (category, channel, manage, move_members, global, has_participants) =
                    (*category, *channel, *manage, *move_members, *global, *has_participants);
                let Some(channel) = categories.and_then(|categories| categories.get(category)).and_then(|c| c.channels.get(channel)).cloned() else {
                    return div().into_any_element();
                };
                // the Channels & Roles page is a page of its own: while it is open no channel is the open one
                let selected = !orientation && active == Some(channel.id.as_str());
                let active = thread.or_else(|| active.map(str::to_owned));
                let guild = self.channel_sidebar_guild();
                let button = self.channel_button(&channel, selected, manage, move_members, has_participants, cx);
                let button = self.sidebar_sortable(
                    drag::Item::Channel(channel.id.clone()),
                    &channel.name,
                    button,
                    manage,
                    cx,
                );
                let threads = guild.as_deref().filter(|_| index.is_some()).and_then(|guild| {
                    if global && channel.channel_type == "forum" {
                        self.sidebar_forum_threads(guild, &channel.id, active.as_deref(), cx)
                    } else {
                        let topics = self.joined_threads(guild, &channel.id).iter().map(|t| t.thread.clone()).collect();
                        self.sidebar_thread_rows(&channel.id, active.as_deref(), topics, false, cx)
                    }
                });
                div()
                    .w_full()
                    .pr(px(12.0))
                    .pb(px(2.0))
                    .flex()
                    .flex_col()
                    .child(button)
                    .children(threads)
                    .into_any_element()
            }
            SidebarRow::GlobalDrop => self
                .sidebar_sortable(drag::Item::Category("0".to_owned()), "", div().h(px(6.0)), true, cx)
                .into_any_element(),
            SidebarRow::Empty { manage } => {
                let manage = *manage;
                let mut empty = div()
                    .debug_selector(|| "sidebar-empty-content".into())
                    .on_mouse_down(MouseButton::Right, |_, _, cx| cx.stop_propagation())
                    .pl(px(28.0))
                    .pr(px(16.0))
                    .py(px(24.0))
                    .flex()
                    .flex_col()
                    .items_center()
                    .text_center()
                    .gap(px(12.0))
                    .child(crate::ui::icon(
                        "icons/solar-chat-round-bold-duotone.svg",
                        80.0,
                        Theme::text_tertiary(),
                    ))
                    .child(
                        div()
                            .text_lg()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(Theme::text_secondary())
                            .child(tr("server.emptyHere")),
                    )
                    .child(
                        div()
                            .text_sm()
                            .text_color(Theme::text_muted())
                            .child(tr("server.noChannelsOrCategories")),
                    );
                if manage {
                    for (id, key) in [
                        ("add-channel", "server.addChannel"),
                        ("add-category", "server.createCategory.title"),
                    ] {
                        empty = empty.child(crate::ui::dialog::DialogButton::new(id, tr(key)).on_click(
                            cx.listener(move |this, _, window, cx| this.sidebar_create_from_menu(id, window, cx)),
                        ));
                    }
                }
                empty.into_any_element()
            }
            SidebarRow::Loading => {
                let mut group = div()
                    .debug_selector(|| "sidebar-channel-skeleton".into())
                    .on_mouse_down(MouseButton::Right, |_, _, cx| cx.stop_propagation())
                    .pl(px(20.0))
                    .pr(px(12.0))
                    .py(px(6.0))
                    .flex()
                    .flex_col()
                    .gap(px(2.0));
                for width in [76.0, 110.0, 94.0, 120.0, 80.0, 110.0] {
                    group = group.child(
                        div()
                            .h(px(40.0))
                            .flex()
                            .items_center()
                            .gap(px(12.0))
                            .child(div().size(px(24.0)).rounded_sm().bg(Theme::surface_inset()))
                            .child(div().w(px(width)).h(px(12.0)).rounded_sm().bg(Theme::surface_inset())),
                    );
                }
                group.into_any_element()
            }
            SidebarRow::Error(error) => div()
                .on_mouse_down(MouseButton::Right, |_, _, cx| cx.stop_propagation())
                .p(px(12.0))
                .text_sm()
                .text_color(Theme::danger())
                .child(error.clone())
                .into_any_element(),
            SidebarRow::Bottom(height) => div()
                .debug_selector(|| "sidebar-bottom-space".into())
                .w_full()
                .h(px(*height))
                .into_any_element(),
        }
    }
}
