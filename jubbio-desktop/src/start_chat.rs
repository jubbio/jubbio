//! Find or start a chat. The chat directory and global message search share
//! one input, but only the active tab may navigate from asynchronous results.
use crate::app_api::AppApi;
use crate::home::HomeView;
use crate::input::{Edited, TextInput};
use crate::theme::{alpha, Theme};
use crate::ui::dialog::{dialog_title, Dialog};
use crate::ui::icon;
use crate::ui::presence::presence_badge;
use gpui::{
    div, prelude::*, px, list, AnyElement, Context, Entity, FontWeight, Rgba, SharedString, Window,
};

/// Open/close + transient UI state of the start-chat dialog.
pub struct StartChatState {
    pub(crate) messages: crate::chat::suggestions::MessageSearch,
    /// The search field (lower-cased into `query` on each edit).
    pub search: Entity<TextInput>,
    pub query: String,
    /// The user id a new DM is being created for (spinner on that row), as a string key.
    pub pending: Option<String>,
    pending_request: u64,
    /// Scroll handle for the virtualized list, so the thin overlay scrollbar can read its position.
    pub list_scroll: gpui::ListState,
    list_keys: Vec<String>,
}

impl StartChatState {
    pub fn new(cx: &mut Context<HomeView>) -> Self {
        let search = cx.new(|cx| {
            TextInput::new(crate::i18n::tr("sidebar.searchPlaceholder"), false, cx)
                .with_placeholder_alpha(1.0)
        });
        cx.subscribe(&search, |this, input, _: &Edited, cx| {
            if let Some(state) = this.start_chat.as_mut() {
                state.query = input.read(cx).text().trim().to_lowercase();
                state.list_scroll.scroll_to_reveal_item(0);
                this.restart_dm_search(cx);
                cx.notify();
            }
        })
        .detach();
        Self {
            messages: Default::default(),
            search,
            query: String::new(),
            pending: None,
            pending_request: 0,
            list_scroll: gpui::ListState::new(0, gpui::ListAlignment::Top, px(150.0)),
            list_keys: Vec::new(),
        }
    }
}

/// One row of the grouped list.
#[derive(Clone)]
struct Row {
    /// `"group:<channel>"`, `"friend:<user>"` or `"other:<user>"`.
    key: String,
    kind: Kind,
    /// The target: a channel id for a group / an existing DM, else `None` (start a new DM).
    channel: Option<String>,
    /// The user id for a friend / other (to start a DM), `0` for a group.
    user_id: i64,
    name: String,
    subtitle: String,
    avatar: Option<String>,
    is_group: bool,
    presence: i32,
    mobile_online: bool,
}

#[derive(PartialEq, Clone)]
enum Kind {
    Group,
    Friend,
    Other,
}

/// A flat entry in the virtualized list: either a section header or a result row. The whole list is
/// one `uniform_list`, so every entry is the same fixed height (the 48px row height); the header is
/// laid out within that slot.
#[derive(Clone)]
enum Item {
    Header(&'static str),
    Row(Row),
}

/// The React `getColorForId` hash → one of 14 pastel (bg 0.2 alpha, fg) pairs.
fn tint(id: &str) -> (Rgba, Rgba) {
    const PALETTE: [(u32, u32); 14] = [
        (0xf43f5e, 0xfb7185),
        (0xf97316, 0xfb923c),
        (0xf59e0b, 0xfbbf24),
        (0x84cc16, 0xa3e635),
        (0x10b981, 0x34d399),
        (0x14b8a6, 0x2dd4bf),
        (0x06b6d4, 0x22d3ee),
        (0x0ea5e9, 0x38bdf8),
        (0x3b82f6, 0x60a5fa),
        (0x6366f1, 0x818cf8),
        (0x8b5cf6, 0xa78bfa),
        (0xa855f7, 0xc084fc),
        (0xd946ef, 0xe879f9),
        (0xec4899, 0xf472b6),
    ];
    let hash = id.encode_utf16().fold(0i32, |hash, unit| {
        hash.wrapping_shl(5).wrapping_sub(hash).wrapping_add(unit as i32)
    });
    let (background, foreground) = PALETTE[hash.unsigned_abs() as usize % PALETTE.len()];
    (alpha(gpui::rgb(background), 0.2), gpui::rgb(foreground))
}

impl HomeView {
    /// Opens the start-chat dialog, resets the field and focuses it.
    pub(crate) fn open_start_chat(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let state = StartChatState::new(cx);
        state.search.update(cx, |input, cx| input.clear(cx));
        state.search.read(cx).focus(window);
        self.start_chat = Some(state);
        cx.notify();
    }

    pub(crate) fn close_start_chat(&mut self, cx: &mut Context<Self>) {
        if self.start_chat.is_some() {
            self.start_chat = None;
            cx.notify();
        }
    }

    /// Live presence (0 offline, 1 online, 2 idle, 3 dnd) for a user from the gateway store, else
    /// the snapshot from the DM participant list.
    fn presence_for(&self, user_id: i64, fallback: Option<&str>) -> (i32, bool) {
        let live = self
            .stores
            .presence
            .get(&user_id.to_string())
            .and_then(|row| row["status"].as_str().map(str::to_owned));
        let mobile = self
            .stores
            .presence
            .get(&user_id.to_string())
            .and_then(|row| row["mobile_online"].as_bool())
            .unwrap_or(false);
        let status = live.as_deref().or(fallback);
        let presence = match status {
            Some("online") => 1,
            Some("idle") => 2,
            Some("dnd") => 3,
            _ => 0,
        };
        (presence, mobile)
    }

    /// Builds the groups / friends / others buckets (React `useMemo`): groups and existing one-to-one
    /// DMs from the DM list, friends from the friend directory, and "others" = DM participants who are
    /// not friends. The current user is skipped everywhere.
    fn start_chat_rows(&self) -> Vec<Row> {
        let Some(data) = self.data() else { return Vec::new() };
        let me = data.me.id;

        // userId → channelId for the open one-to-one DMs.
        let mut user_channel: std::collections::HashMap<i64, String> = std::collections::HashMap::new();
        for dm in &data.dms {
            if !dm.is_group {
                if let Some(p) = dm.participant.as_ref() {
                    user_channel.entry(p.user_id).or_insert_with(|| dm.channel_id.clone());
                }
            }
        }
        let friend_ids: std::collections::HashSet<i64> = data.friends.iter().map(|f| f.friend_metadata.id).collect();

        let mut groups: Vec<Row> = Vec::new();
        let mut friends: Vec<Row> = Vec::new();
        let mut others: Vec<Row> = Vec::new();
        let mut seen_other: std::collections::HashSet<i64> = std::collections::HashSet::new();

        for dm in &data.dms {
            if dm.is_group {
                let count = dm.participants.len();
                groups.push(Row {
                    key: format!("group:{}", dm.channel_id),
                    kind: Kind::Group,
                    channel: Some(dm.channel_id.clone()),
                    user_id: 0,
                    name: dm
                        .name
                        .clone()
                        .unwrap_or_else(|| crate::i18n::tr("sidebar.group").to_owned()),
                    subtitle: crate::i18n::format("sidebar.memberCount", &[("count", &count.to_string())]),
                    avatar: dm.icon.clone(),
                    is_group: true,
                    presence: 0,
                    mobile_online: false,
                });
            }
        }

        for f in &data.friends {
            let m = &f.friend_metadata;
            if m.id <= 0 || m.id == me {
                continue;
            }
            let name = if m.display_name.is_empty() {
                m.username.clone()
            } else {
                m.display_name.clone()
            };
            let (presence, mobile) = self.presence_for(m.id, f.presence.as_ref().map(|p| p.status.as_str()));
            friends.push(Row {
                key: format!("friend:{}", m.id),
                kind: Kind::Friend,
                channel: user_channel.get(&m.id).cloned(),
                user_id: m.id,
                name,
                subtitle: format!("@{}", m.username),
                avatar: m.avatar_url.clone(),
                is_group: false,
                presence,
                mobile_online: mobile,
            });
        }

        // Existing direct channels win. Group-only members may start a new DM,
        // never use the group's channel as a direct conversation.
        let direct = data.dms.iter().filter(|dm| !dm.is_group)
            .filter_map(|dm| dm.participant.as_ref().map(|p| (p, Some(dm.channel_id.clone()))));
        let group_members = data.dms.iter().filter(|dm| dm.is_group)
            .flat_map(|dm| dm.participants.iter().map(|p| (p, None)));
        for (p, channel) in direct.chain(group_members) {
            if p.user_id <= 0 || p.user_id == me || friend_ids.contains(&p.user_id) || !seen_other.insert(p.user_id) {
                continue;
            }
            let name = if p.display_name.is_empty() {
                p.username.clone()
            } else {
                p.display_name.clone()
            };
            let (presence, mobile) = self.presence_for(p.user_id, p.presence.as_ref().map(|x| x.status.as_str()));
            others.push(Row {
                key: format!("other:{}", p.user_id),
                kind: Kind::Other,
                channel,
                user_id: p.user_id,
                name,
                subtitle: format!("@{}", p.username),
                avatar: p.avatar_url.clone(),
                is_group: false,
                presence,
                mobile_online: mobile,
            });
        }

        // Filter by query (name or username), then concat in section order.
        let q = self.start_chat.as_ref().map(|s| s.query.as_str()).unwrap_or("");
        let keep = |r: &Row| q.is_empty() || r.name.to_lowercase().contains(q) || r.subtitle.to_lowercase().contains(q);
        groups.retain(&keep);
        friends.retain(&keep);
        others.retain(&keep);

        let mut rows = Vec::new();
        rows.extend(groups);
        rows.extend(friends);
        rows.extend(others);
        rows
    }

    /// A click on a row: a group opens its channel; a friend/other with an existing channel opens it,
    /// otherwise a new DM is created for the user and opened once the server answers.
    fn start_chat_pick(&mut self, row_key: String, cx: &mut Context<Self>) {
        if self.start_chat.as_ref().is_none_or(|s| s.messages.active || s.pending.as_ref() == Some(&row_key)) {
            return;
        }
        let rows = self.start_chat_rows();
        let Some(row) = rows.into_iter().find(|r| r.key == row_key) else {
            return;
        };

        if let Some(channel) = row.channel {
            self.open_dm_by_channel(&channel, cx);
            self.close_start_chat(cx);
            return;
        }

        // No channel yet: start a DM for this user.
        let Some((session, me)) = self.data().map(|d| (d.session.clone(), d.me.id)) else { return };
        let user_id = row.user_id;
        if user_id <= 0 || user_id == me { return; }
        let request = crate::navigation::next_request_epoch();
        let generation = self.realtime.generation;
        if let Some(state) = self.start_chat.as_mut() {
            state.pending = Some(row.key.clone());
            state.pending_request = request;
        }
        cx.notify();
        let work = cx.background_spawn(async move {
            let api = AppApi::for_session(session, 0)?;
            crate::rest::dm::get_dm_channel_by_user_id(&api, user_id)
        });
        cx.spawn(async move |this, cx| {
            let result = work.await;
            let _ = this.update(cx, |this, cx| {
                if this.realtime.generation != generation || this.data().is_none_or(|d| d.me.id != me)
                    || !this.start_chat.as_ref().is_some_and(|s| !s.messages.active
                        && s.pending_request == request && s.pending.as_ref() == Some(&row_key))
                {
                    return;
                }
                match result {
                    Ok(dm) => {
                        // No list refetch (it would drop the last-message previews): the response is the
                        // row, the gateway's `dm_created` only adds what it lacks. `insert_dm` opens it.
                        this.nav.pending_dm = Some(dm.channel_id.clone());
                        let row = serde_json::to_value(&dm)
                            .ok()
                            .and_then(|value| serde_json::from_value::<crate::app_api::DMChannel>(value).ok());
                        match row {
                            Some(mut row) => {
                                if row.last_message_at.is_none() {
                                    row.last_message_at = Some(row.created_at.clone());
                                }
                                this.insert_dm(row, cx);
                            }
                            None => this.reload_dms(cx),
                        }
                        this.close_start_chat(cx);
                    }
                    Err(_) => {
                        if let Some(state) = this.start_chat.as_mut() {
                            state.pending = None;
                        }
                        this.toast(crate::auth::ToastKind::Error, crate::i18n::tr("dm.operationFailed"), "", cx);
                        cx.notify();
                    }
                }
            });
        })
        .detach();
    }

    /// Opens a DM by channel id when it is already in the list (groups and existing one-to-one DMs).
    pub(crate) fn open_dm_by_channel(&mut self, channel: &str, cx: &mut Context<Self>) {
        if let Some(index) = self
            .data()
            .and_then(|d| d.dms.iter().position(|dm| dm.channel_id == channel))
        {
            self.open_dm_by_user(index, cx);
        }
    }

    /// The start-chat dialog overlay: `None` when closed.
    pub(crate) fn start_chat_layer(&mut self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let state = self.start_chat.as_ref()?;
        let has_query = !state.query.is_empty();
        let has_text = !state.search.read(cx).text().is_empty();
        let rows = if state.messages.active { Vec::new() } else { self.start_chat_rows() };
        let this = cx.entity();

        // Keep both tabs and the search field visible on short screens.
        let header = div()
            .flex()
            .flex_col()
            .gap(px(4.0))
            .pl(px(16.0))
            .pr(px(56.0))
            .pt(px(16.0))
            .pb(px(12.0))
            .child(dialog_title(crate::i18n::tr("sidebar.searchOrStartChat"),
                if self.viewport_w < 640.0 { 16.0 } else { 18.0 }));

        // Search field (Slint: 32px rounded surface-inset with the magnifier + clear button).
        let search_input = self.start_chat.as_ref().map(|s| s.search.clone());
        let focus_input = search_input.clone();
        let clear_input = search_input.clone();
        let field = div()
            .px(px(16.0))
            .py(px(12.0))
            .border_b_1()
            .border_color(Theme::border_subtle())
            .child(
                crate::ui::Input::new("start-chat-field").height(36.0).icon("icons/solar-magnifer-bold-duotone.svg")
                    .when_some(focus_input, |d, input| {
                        d.on_press(move |_, window, cx| input.read(cx).focus(window))
                    })
                    .children(search_input).into_div()
                    .when(has_text, |d| {
                        d.child(
                            div()
                                .id("start-chat-clear")
                                .flex_none()
                                .cursor_pointer()
                                .child(icon("icons/lucide-x.svg", 16.0, Theme::text_muted()))
                                .when_some(clear_input, |d, input| {
                                    let this = this.clone();
                                    d.on_click(move |_, window, cx| {
                                        input.update(cx, |input, cx| {
                                            input.clear(cx);
                                            input.focus(window);
                                        });
                                        this.update(cx, |view, cx| {
                                            if let Some(state) = view.start_chat.as_mut() {
                                                state.query.clear();
                                                view.restart_dm_search(cx);
                                            }
                                            cx.notify();
                                        });
                                    })
                                }),
                        )
                    }),
            );

        // Content: empty state or the grouped list.
        let content = if self.start_chat.as_ref()?.messages.active {
            self.dm_search_results(cx)?
        } else if rows.is_empty() {
            div()
                .flex()
                .flex_col()
                .items_center()
                .justify_center()
                .gap(px(12.0))
                .py(px(48.0))
                .px(px(16.0))
                .child(
                    div()
                        .size(px(48.0))
                        .flex()
                        .items_center()
                        .justify_center()
                        .rounded_full()
                        .bg(alpha(Theme::surface_inset(), 0.4))
                        .child(icon(
                            "icons/solar-users-group-rounded-bold-duotone.svg",
                            20.0,
                            Theme::text_muted(),
                        )),
                )
                .child(
                    div()
                        .text_size(px(14.0))
                        .text_color(Theme::text_tertiary())
                        .child(SharedString::from(crate::i18n::tr(if has_query {
                            "common.noResults"
                        } else {
                            "sidebar.noChatsYet"
                        }))),
                )
                .into_any_element()
        } else {
            // Section labels and results have different heights, as in the React dialog.
            let items = Self::start_chat_items(&rows);
            let keys: Vec<String> = items.iter().map(|item| match item { Item::Header(key) => format!("header:{key}"), Item::Row(row) => row.key.clone() }).collect();
            let state = self.start_chat.as_mut()?;
            if state.list_keys != keys { state.list_scroll.reset(items.len()); state.list_keys = keys; }
            let scroll_handle = state.list_scroll.clone();
            let render = this.clone();
            let list = list(scroll_handle.clone(), move |i, _, cx| {
                render.update(cx, |this, cx| match &items[i] {
                    Item::Header(section) => this.start_chat_section_header(section),
                    Item::Row(row) => {
                        let pending = this.start_chat.as_ref().and_then(|s| s.pending.as_deref()).is_some_and(|key| key == row.key);
                        this.start_chat_row(row, pending, cx)
                    }
                })
            }).size_full();
            // Fixed-height scroll area for the list: the list virtualizes and scrolls
            // inside this definite 400px box; the dialog sizes itself to header + field + this box.
            // A thin overlay scrollbar sits over it, drawn only when the entries overflow.
            div()
                .relative()
                .h(px((self.viewport_h - 194.).clamp(120., 400.)))
                .overflow_hidden()
                .p(px(8.0))
                .child(list)
                .child(crate::ui::scrollbar(
                    "start-chat-scrollbar",
                    crate::ui::ScrollMetrics::from_list(&scroll_handle),
                    crate::ui::ScrollTarget::List(scroll_handle.clone()),
                ))
                .into_any_element()
        };

        let dismiss = this.clone();
        Some(
            Dialog::new("start-chat")
                .plain()
                .max_width(480.0)
                .on_dismiss(move |_, cx| {
                    dismiss.update(cx, |view, cx| view.close_start_chat(cx));
                })
                .child(header)
                .child(self.dm_search_tabs(cx))
                .child(field)
                .child(content)
                .into_any_element(),
        )
    }

    /// Flattens the ordered rows into header/row entries, inserting a section header each time the
    /// bucket changes (groups → friends → others), matching the React section labels.
    fn start_chat_items(rows: &[Row]) -> Vec<Item> {
        let mut items = Vec::with_capacity(rows.len() + 3);
        let mut last_kind: Option<&'static str> = None;
        for row in rows {
            let section = match row.kind {
                Kind::Group => "sidebar.groups",
                Kind::Friend => "sidebar.friends",
                Kind::Other => "sidebar.others",
            };
            if last_kind != Some(section) {
                last_kind = Some(section);
                items.push(Item::Header(section));
            }
            items.push(Item::Row(row.clone()));
        }
        items
    }

    /// A section label (`sidebar.groups` / `.friends` / `.others`), laid out within the fixed row
    /// slot so it virtualizes alongside the rows.
    fn start_chat_section_header(&self, section: &'static str) -> AnyElement {
        div()
            .h(px(32.0))
            .flex()
            .items_center()
            .px(px(12.0))
            .child(
                div()
                    .text_size(px(12.0))
                    .font(crate::theme::inter(FontWeight::MEDIUM))
                    .text_color(Theme::text_secondary())
                    .child(SharedString::from(crate::i18n::tr(section))),
            )
            .into_any_element()
    }

    /// One list row: avatar (or group icon) + presence badge, name + subtitle, and the arrow chip /
    /// spinner on the right.
    fn start_chat_row(&mut self, row: &Row, pending: bool, cx: &mut Context<Self>) -> AnyElement {
        let (tint_bg, tint_fg) = tint(&row.key);
        let avatar: AnyElement = if row.is_group {
            let img = row
                .avatar
                .as_deref()
                .filter(|u| !u.is_empty())
                .and_then(|u| self.images.get_fit(u, 32, cx));
            let mut disc = div()
                .size(px(32.0))
                .flex_none()
                .flex()
                .items_center()
                .justify_center()
                .overflow_hidden()
                .rounded(px(8.0))
                .bg(Theme::surface_overlay());
            disc = match img {
                Some(picture) => disc.child(gpui::img(picture).size(px(32.0)).object_fit(gpui::ObjectFit::Cover)),
                None => disc.child(icon(
                    "icons/solar-users-group-rounded-bold-duotone.svg",
                    14.0,
                    Theme::text_tertiary(),
                )),
            };
            disc.into_any_element()
        } else {
            self.avatar(row.avatar.as_deref(), &row.name, 32.0, 12.0, cx)
        };

        let badge = (!row.is_group).then(|| {
            div().absolute().bottom(px(-2.0)).right(px(-2.0)).child(presence_badge(
                row.presence,
                row.mobile_online,
                14.0,
                3.0,
                Theme::surface_raised(),
            ))
        });

        let key = row.key.clone();
        div()
            .id(SharedString::from(row.key.clone()))
            .debug_selector(|| format!("start-chat-{}", row.key))
            .group(SharedString::from(format!("sc-{}", row.key)))
            .h(px(48.0))
            .w_full()
            .flex()
            .items_center()
            .gap(px(10.0))
            .px(px(12.0))
            .rounded(px(8.0))
            .cursor_pointer()
            .when(pending, |d| d.opacity(0.5))
            .hover(|s| s.bg(Theme::interactive_muted()))
            .child(div().relative().flex_none().child(avatar).children(badge))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .child(
                        div()
                            .truncate()
                            .text_size(px(14.0))
                            // Pin to React Tailwind `text-sm` leading (14/20) so name+subtitle sit
                            // tight; GPUI's default phi() line box otherwise pushes them apart.
                            .line_height(px(20.0))
                            .text_color(Theme::text_primary())
                            .child(crate::name_style::name(Some(row.user_id).filter(|id| *id > 0), row.name.clone())),
                    )
                    .child(
                        div()
                            .truncate()
                            .text_size(px(12.0))
                            .line_height(px(16.0))
                            .text_color(Theme::text_muted())
                            .child(SharedString::from(row.subtitle.clone())),
                    ),
            )
            .child(if pending {
                crate::ui::spinner(
                    SharedString::from(format!("sc-spin-{}", row.key)),
                    14.0,
                    Theme::border_default(),
                )
                .into_any_element()
            } else {
                div()
                    .size(px(24.0))
                    .flex_none()
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded_full()
                    .bg(tint_bg)
                    .opacity(0.0)
                    .group_hover(SharedString::from(format!("sc-{}", row.key)), |s| s.opacity(1.0))
                    .child(icon("icons/lucide-arrow-right.svg", 14.0, tint_fg))
                    .into_any_element()
            })
            .on_click(cx.listener(move |this, _, _, cx| this.start_chat_pick(key.clone(), cx)))
            .into_any_element()
    }
}
