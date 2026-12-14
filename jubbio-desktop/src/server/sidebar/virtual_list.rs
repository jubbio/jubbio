use super::*;
use std::borrow::Cow;
use std::collections::{HashMap, HashSet};

#[derive(PartialEq, Eq)]
pub(crate) enum SidebarRowKey<'a> {
    Header,
    Category(Cow<'a, str>),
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
    bottom: f32,
}

impl HomeView {
    pub(in crate::server) fn channel_sidebar(&mut self, index: usize, cx: &mut Context<Self>) -> AnyElement {
        let Some(guild) = self.channel_sidebar_guild() else {
            return div().into_any_element();
        };
        self.load_sidebar_fuel(&guild, cx);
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
        let open = state.channel.as_deref();
        let active_forum = state.forum.as_ref().map(|forum| forum.channel.as_str());
        let unread_revision = (summary.is_some() || !state.collapsed_categories.is_empty())
            .then(|| (self.unread.sidebar_revision(), self.forum_unread.sidebar_revision));
        let roster = self.guild_voice_roster(guild);
        let voices = roster.as_deref();
        let bottom = if self.nav_vertical() && self.voice.status != crate::voice::VoiceStatus::Idle {
            208.0
        } else {
            112.0
        };
        if state.sidebar_layout.as_ref().is_some_and(|layout| {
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
                    for (channel_index, channel) in category.channels.iter().enumerate() {
                        let active = open == Some(channel.id.as_str()) || active_forum == Some(channel.id.as_str());
                        if !self.sidebar_channel_visible(summary, &channel.id, active, state.sidebar_show_all_channels)
                            || folded && !active && !self.sidebar_channel_unread(&channel.id)
                        {
                            continue;
                        }
                        let participants = voice_counts.get(&channel.id).copied().unwrap_or(0);
                        let mut threads_count = 0;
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
            guild: guild.to_owned(), open: state.channel.clone(), active_forum: active_forum.map(str::to_owned),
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

    fn channel_sidebar_list(&self, index: usize, list: gpui::ListState, cx: &mut Context<Self>) -> AnyElement {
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
                cx.listener(|this, event: &gpui::MouseDownEvent, window, cx| {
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

    fn sidebar_virtual_row(&mut self, index: usize, row: usize, cx: &mut Context<Self>) -> AnyElement {
        let Some(state) = self.server.as_ref().filter(|state| state.guild == index) else {
            return div().into_any_element();
        };
        let Some(item) = state.sidebar_rows.get(row) else {
            return div().into_any_element();
        };
        match item {
            SidebarRow::Header => {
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
                    .children(applications)
                    .child(header)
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
                let Fetch::Ready(categories) = &state.channels else {
                    return div().into_any_element();
                };
                let Some(category) = categories.get(category) else {
                    return div().into_any_element();
                };
                div()
                    .w_full()
                    .pr(px(12.0))
                    .pt(px(10.0))
                    .child(self.sidebar_category_header(category, folded, manage, cx))
                    .into_any_element()
            }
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
                let Fetch::Ready(categories) = &state.channels else {
                    return div().into_any_element();
                };
                let Some(channel) = categories.get(category).and_then(|c| c.channels.get(channel)).cloned() else {
                    return div().into_any_element();
                };
                // the Channels & Roles page is a page of its own: while it is open no channel is the open one
                let selected = state.orientation.is_none() && state.channel.as_deref() == Some(channel.id.as_str());
                let active = state.channel.clone();
                let guild = self.channel_sidebar_guild();
                let button = self.channel_button(&channel, selected, manage, move_members, has_participants, cx);
                let button = self.sidebar_sortable(
                    drag::Item::Channel(channel.id.clone()),
                    &channel.name,
                    button,
                    manage,
                    cx,
                );
                let threads = if global && channel.channel_type == "forum" {
                    guild
                        .as_deref()
                        .and_then(|guild| self.sidebar_forum_threads(guild, &channel.id, active.as_deref(), cx))
                } else {
                    None
                };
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
                .p(px(12.0))
                .text_sm()
                .text_color(Theme::danger())
                .child(error.clone())
                .into_any_element(),
            SidebarRow::Bottom(height) => div().h(px(*height)).into_any_element(),
        }
    }
}
