//! The server page: channel list with the server card, and the open channel's messages (web
//! `ChannelSidebar`, chat; Slint client `home_navigation.rs`). Messages are read-only for now: the
//! composer needs the text input.
use crate::app_api::{Channel, ChannelCategory};
use crate::home::{Fetch, HomeView};
use crate::theme::Theme;
use crate::ui::tooltip::SimpleTooltip;
use crate::ui::MenuEntry;

use gpui::{
    div, prelude::*, px, AnyElement, AppContext, Context, ElementId, FontWeight, MouseButton, Pixels,
    Point, Rgba, SharedString, Window,
};
use serde_json::Value;
use std::cmp::Ordering;

mod header;
pub(crate) use header::mute_state;
mod not_in_list;
pub(crate) mod sidebar;

pub(crate) const CHANNEL_SIDE_PANEL_WIDTH: f32 = 288.0;

impl HomeView {
    pub(crate) fn active_guild_channel(&self) -> Option<&Channel> {
        let state = self.server.as_ref()?;
        let id = state.channel.as_deref()?;
        let Fetch::Ready(groups) = &state.channels else { return None };
        groups.iter().flat_map(|g| &g.channels).find(|c| c.id == id)
    }
}

/// Global channels (category "0") first and without a header, then the categories by fractional
/// position (`category_position` when one has none), channels by fractional position, then id.
pub fn order(categories: &mut [ChannelCategory]) {
    categories.sort_by(|a, b| {
        let (left_global, right_global) = (a.category_id == "0", b.category_id == "0");
        if left_global != right_global {
            return right_global.cmp(&left_global);
        }
        if left_global {
            return Ordering::Equal;
        }
        match (a.fractional_position.as_deref(), b.fractional_position.as_deref()) {
            (Some(left), Some(right)) if !left.is_empty() && !right.is_empty() => {
                left.cmp(right).then_with(|| a.category_id.cmp(&b.category_id))
            }
            _ => a
                .category_position
                .cmp(&b.category_position)
                .then_with(|| a.category_id.cmp(&b.category_id)),
        }
    });
    for category in categories.iter_mut() {
        category.channels.sort_by(|a, b| {
            let (left, right) = (
                if a.fractional_position.is_empty() {
                    "a0"
                } else {
                    a.fractional_position.as_str()
                },
                if b.fractional_position.is_empty() {
                    "a0"
                } else {
                    b.fractional_position.as_str()
                },
            );
            left.cmp(right).then_with(|| a.id.cmp(&b.id))
        });
    }
}

/// Channels that hold a plain message list.
fn is_text(channel: &Channel) -> bool {
    matches!(channel.channel_type.as_str(), "text" | "announcement" | "")
}

/// `lastVisitedChannelStore` of the web (persisted `guildId -> channelId`): the channel opened last in each
/// server, per account, so going back to a server opens it again.
fn last_channels_path(user: i64) -> Option<std::path::PathBuf> {
    Some(crate::platform::prefs_dir()?.join(format!("last-visited-channels-{user}.json")))
}

fn load_last_channels(user: i64) -> std::collections::HashMap<String, String> {
    last_channels_path(user)
        .and_then(|path| std::fs::read(path).ok())
        .and_then(|data| serde_json::from_slice(&data).ok())
        .unwrap_or_default()
}

/// `setLastVisitedChannel`: written only when it changes.
pub(crate) fn remember_channel(user: i64, guild: &str, channel: &str) {
    let mut channels = load_last_channels(user);
    if channels.get(guild).map(String::as_str) == Some(channel) {
        return;
    }
    channels.insert(guild.to_owned(), channel.to_owned());
    let Some(path) = last_channels_path(user) else { return };
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    if let Ok(data) = serde_json::to_vec(&channels) {
        let _ = std::fs::write(path, data);
    }
}

/// `findTargetChannel`: the channel opened last in the server while it still exists (a chat or a forum),
/// else the first chat channel.
pub fn entry_channel(user: Option<i64>, guild: &str, categories: &[ChannelCategory]) -> Option<String> {
    pick_entry_channel(user.and_then(|user| load_last_channels(user).remove(guild)), categories)
}

fn pick_entry_channel(last: Option<String>, categories: &[ChannelCategory]) -> Option<String> {
    last.filter(|last| {
        categories
            .iter()
            .flat_map(|category| category.channels.iter())
            .any(|channel| &channel.id == last && (is_text(channel) || channel.channel_type == "forum"))
    })
    .or_else(|| first_text_channel(categories))
}

pub fn first_text_channel(categories: &[ChannelCategory]) -> Option<String> {
    categories
        .iter()
        .flat_map(|category| category.channels.iter())
        .find(|channel| is_text(channel))
        .map(|channel| channel.id.clone())
}


impl HomeView {
    /// The channel sidebar and the chat area.
    pub fn server_page(&mut self, window: &Window, cx: &mut Context<Self>) -> (AnyElement, AnyElement) {
        if self.has_server_preview() {
            return (self.channel_sidebar(None, cx), self.discovery_chat(cx));
        }
        // With a thread open the page is still its channel's page, and the thread takes the side panel's place.
        let thread = self.thread_side_panel(window, cx);
        let channel = self.thread_split().map(|(parent, _)| parent);
        self.draw_pane(channel.as_deref(), |this| this.channel_page(thread, window, cx))
    }

    fn channel_page(&mut self, thread: Option<AnyElement>, window: &Window, cx: &mut Context<Self>) -> (AnyElement, AnyElement) {
        let Some(index) = self.server.as_ref().map(|state| state.guild) else {
            return (div().into_any_element(), div().into_any_element());
        };
        let (open_name, open_topic, open_avatar) = self.active_guild_channel()
            .map(|channel| (
                channel.name.clone(),
                channel.topic.clone().filter(|topic| !topic.is_empty()),
                channel.avatar_url.clone().filter(|url| !url.is_empty()),
            ))
            .unwrap_or_default();
        let sidebar = self.channel_sidebar(Some(index), cx);

        if let Some(page) = self.sidebar_orientation_page(cx) {
            return (sidebar, page);
        }

        // ---- forum channel: the forum panel replaces the chat content ----
        if self.server.as_ref().is_some_and(|state| state.forum.is_some()) {
            let content = self.forum_pane(cx);
            return (sidebar, content);
        }

        if self.server.as_ref().is_some_and(|state| state.channel.is_none()
            && matches!(&state.channels, Fetch::Ready(rows) if crate::url_channel::links_only(rows)))
        {
            return (sidebar, div().size_full().into_any_element());
        }

        // ---- the chat ----
        // Build the flattened chat items (incl. welcome / top skeletons), size the list with
        // scroll anchoring (`sync_chat_list`), and note whether we should fetch an older page.
        let meta = crate::chat::messages::ChatMeta {
            welcome_name: open_name.clone(),
            welcome_topic: open_topic.clone(),
            // A channel with its own picture shows it in the welcome header instead of the type icon.
            welcome_avatar: open_avatar,
            is_dm: false,
            is_group: false,
            is_forum: false,
            has_more: self.server.as_ref().is_some_and(|state| state.pagination.has_more),
            loading_older: self.server.as_ref().is_some_and(|state| state.pagination.loading_older),
            first_unread: self.open_scope().and_then(|(_, channel)| self.stores.new_message_markers.get(&channel).cloned()),
        };
        let own = self.data().map(|data| data.me.id.to_string());
        let pending = self.open_scope().map(|(_, channel)| channel);
        let pending = pending.as_ref().and_then(|channel| self.message_ui.pending_messages.get(channel));
        let (list_state, items, error, wants_older) = match self.server.as_mut() {
            Some(state) => {
                let list_state = state.messages_list.clone();
                match &state.messages {
                    Fetch::Ready(rows) => {
                        let items = rows.chat_rows(&meta, pending.map_or(&[][..], Vec::as_slice));
                        Self::sync_chat_list(&items, own.as_deref(), &mut state.pagination, &list_state);
                        let wants = Self::near_top_wants_older(&state.pagination, &list_state);
                        (list_state, Some(items), None, wants)
                    }
                    Fetch::Failed(error) => (list_state, None, Some(error.clone()), false),
                    Fetch::Loading => (list_state, None, None, false),
                }
            }
            None => return (sidebar, div().into_any_element()),
        };
        if wants_older {
            self.load_older_messages(cx);
        }
        let placeholder = crate::i18n::format("chat.placeholderChannel", &[("name", &open_name)]);
        // React shows no member/search side panel next to a stream.
        let is_stream = self.stream_native_visible_scope();
        let is_app = self.open_app_scope().is_some();
        let app_topic = is_app.then(|| open_topic.clone()).flatten();
        let is_voice = self.open_voice_scope().is_some();
        let floating_chat = is_voice || self.app_uses_floating_chat();
        let side_panel = if thread.is_some() { thread } else if is_stream || floating_chat { None } else { self.channel_side_panel(cx) };
        let stream_name = open_name.clone();
        let content = if floating_chat {
            // Room chat has its own channel header and floating message card.
            self.composer.update(cx, |input, cx| input.set_placeholder(placeholder, cx));
            let header = if self.selecting_messages() {
                self.message_selection_header(true, cx)
            } else {
                self.channel_chat_header("#", open_name, open_topic, cx)
            };
            let body = if self.search_visible() {
                self.search_panel(cx)
            } else {
                self.chat_body(items, meta, error, list_state, cx)
            };
            if is_voice {
                self.voice_chat_panel(header, body, cx)
            } else {
                crate::voice::panel::floating_chat(header, body).into_any_element()
            }
        } else {
            self.chat_pane("#", open_name, placeholder, side_panel, items, meta, error, list_state, cx)
        };
        let content = if is_stream { self.stream_pane(content, &stream_name, window, cx) } else { content };
        let content = if is_app { self.app_pane(content, &stream_name, app_topic, cx) } else { content };
        let content = if is_voice { self.voice_pane(content, &stream_name, cx) } else { content };
        (sidebar, content)
    }

    pub(crate) fn channel_side_panel(&mut self, cx: &mut Context<Self>) -> Option<AnyElement> {
        if self.search_visible() {
            Some(self.search_panel(cx))
        } else if self.server_members_visible() {
            Some(self.members_panel(cx))
        } else {
            None
        }
    }

    /// The pin icon button in the channel header plus, when open, the pinned-messages popover
    /// anchored to its bottom-right (React `PinnedMessagesPopover` trigger + content, `align='end'`).
    pub(crate) fn pins_trigger(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let open = self.message_pins.open && self.message_pins.scope==self.open_scope();
        let tip = crate::i18n::tr("server.pinnedMessages");
        // React `IconButton` (36px): tertiary icon, interactive-hover on hover; the active (open)
        // state tints it accent over the accent-subtle surface.
        let button = div()
            .id("channel-pins-button")
            .size(px(36.0))
            .flex_none()
            .flex()
            .items_center()
            .justify_center()
            .rounded(px(6.0))
            .cursor_pointer()
            .when(open, |b| b.bg(Theme::accent_subtle()))
            .when(!open, |b| b.hover(|s| s.bg(Theme::interactive_hover())))
            .simple_tooltip_at(
                "channel-pins-button",
                [SharedString::from(tip.to_owned())],
                crate::ui::tooltip::Side::Bottom,
            )
            .child(crate::ui::icon(
                "icons/solar-pin-bold.svg",
                20.0,
                if open { Theme::accent_primary_text() } else { Theme::text_tertiary() },
            ))
            .on_click(cx.listener(|this, _, _, cx| this.toggle_pins(cx)))
            .child(crate::ui::anchor::surface_probe("channel-pins-button"));

        let popover = open.then(|| self.pins_popover(cx));
        div()
            .relative()
            .flex_none()
            .child(button)
            .children(popover)
            .into_any_element()
    }

    /// The pinned-messages popover body (React `PopoverContent`): a 420px / max-480px card anchored
    /// to the pin button's bottom-right, with a header (icon + title + count), the list of pinned
    /// messages, an empty state and a loading spinner.
    fn pins_popover(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let (count, body): (usize, AnyElement) = match Some(&self.message_pins.rows) {
            Some(Fetch::Ready(rows)) if rows.is_empty() => (0, self.pins_empty()),
            Some(Fetch::Ready(rows)) => {
                let rows = rows.clone();
                (rows.len(), self.pins_list(rows, cx))
            }
            Some(Fetch::Failed(error)) => (0, self.pins_message(error.clone())),
            _ => (0, self.pins_loading()),
        };
        let title = crate::i18n::tr("server.pinnedMessages");
        let count_label = (count > 0).then(|| {
            crate::i18n::format("server.messageCount", &[("count", &count.to_string())])
        });
        let scroll = self.message_pins.scroll.clone();

        // ---- header ----
        let header = div()
            .flex_none()
            .px(px(16.0))
            .py(px(12.0))
            .flex()
            .items_center()
            .gap(px(10.0))
            .border_b_1()
            .border_color(Theme::border_default())
            .child(
                div()
                    .size(px(32.0))
                    .flex_none()
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded(px(8.0))
                    .bg(Theme::accent_subtle())
                    .child(crate::ui::icon(
                        crate::ui::action_icons::PIN,
                        16.0,
                        Theme::accent_primary_text(),
                    )),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .child(
                        div()
                            .text_size(px(14.0))
                            .line_height(px(20.0))
                            .font(crate::theme::inter(FontWeight::SEMIBOLD))
                            .text_color(Theme::text_primary())
                            .child(SharedString::from(title.to_owned())),
                    )
                    .children(count_label.map(|label| {
                        div()
                            .text_size(px(12.0))
                            .line_height(px(16.0))
                            .text_color(Theme::text_muted())
                            .child(SharedString::from(label))
                    })),
            );

        // ---- scrollable content ----
        let content = div()
            .id("channel-pins-list")
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .track_scroll(&scroll)
            .p(px(8.0))
            .child(body);

        // The card: right-aligned under the pin button (React `align='end'`, `sideOffset` 10).
        // `defer(false)`: this trigger is already inside the deferred message surface, and a nested
        // `defer_draw` trips GPUI's assertion.
        let card = div()
            .w_full()
            .max_h(px(480.0))
            .flex()
            .flex_col()
            .overflow_hidden()
            .rounded(px(12.0))
            .border_1()
            .border_color(Theme::border_default())
            .bg(Theme::surface_raised())
            .shadow_lg()
            .child(header)
            .child(
                div()
                    .relative()
                    .flex_1()
                    .min_h_0()
                    .flex()
                    .flex_col()
                    .child(content)
                    .child(crate::ui::scrollbar::div_scrollbar("channel-pins-scrollbar", &scroll)),
            );

        let position = crate::ui::anchor::bounds("channel-pins-button")
            .map(|bounds| gpui::point(bounds.right() - px(420.0), bounds.bottom() + px(10.0)))
            .unwrap_or_default();
        let view = cx.entity();
        gpui::deferred(
            crate::ui::popover(position)
                .bare()
                .width(px(420.0))
                .defer(false)
                .on_dismiss(move |_, cx| {
                    view.update(cx, |this, cx| {
                        if this.message_pins.open {
                            this.message_pins.suppress_toggle = Some(
                                std::time::Instant::now() + std::time::Duration::from_millis(250),
                            );
                        }
                        this.message_pins.open = false;
                        cx.notify();
                    });
                })
                .child(card)
                .into_any_element(),
        )
        .with_priority(20)
        .into_any_element()
    }

    /// Centered loading spinner (React `loadingPins` branch).
    fn pins_loading(&self) -> AnyElement {
        div()
            .flex()
            .items_center()
            .justify_center()
            .py(px(48.0))
            .child(crate::ui::spinner("channel-pins-spinner", 24.0, Theme::accent_primary()))
            .into_any_element()
    }

    /// A plain text row (an error from the pins fetch).
    fn pins_message(&self, text: String) -> AnyElement {
        div()
            .px(px(12.0))
            .py(px(24.0))
            .text_size(px(13.0))
            .text_color(Theme::danger())
            .child(SharedString::from(text))
            .into_any_element()
    }

    /// Empty state (React `pinnedMessages.length === 0`): a large pin glyph, a title and a hint.
    fn pins_empty(&self) -> AnyElement {
        let title = crate::i18n::tr("server.noPinnedMessages");
        let desc = crate::i18n::tr("server.noPinnedMessagesDesc");
        div()
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .py(px(40.0))
            .px(px(24.0))
            .child(
                div()
                    .size(px(56.0))
                    .flex_none()
                    .flex()
                    .items_center()
                    .justify_center()
                    .mb(px(12.0))
                    .rounded(px(16.0))
                    .bg(crate::theme::alpha(Theme::surface_overlay(), 0.6))
                    .child(crate::ui::icon(
                        crate::ui::action_icons::PIN,
                        28.0,
                        Theme::text_muted(),
                    )),
            )
            .child(
                div()
                    .mb(px(4.0))
                    .text_size(px(14.0))
                    .font(crate::theme::inter(FontWeight::MEDIUM))
                    .text_color(Theme::text_secondary())
                    .child(SharedString::from(title.to_owned())),
            )
            .child(
                div()
                    .max_w(px(240.0))
                    .text_size(px(12.0))
                    .text_color(Theme::text_muted())
                    .text_center()
                    .child(SharedString::from(desc.to_owned())),
            )
            .into_any_element()
    }

    /// Pinned messages use the same content renderer as inbox previews and own their header actions.
    fn pins_list(&mut self, rows: Vec<crate::app_api::Message>, cx: &mut Context<Self>) -> AnyElement {
        let mut list = div().flex().flex_col().gap(px(6.0));
        for message in rows {
            list = list.child(self.pins_row(message, cx));
        }
        list.into_any_element()
    }

    /// One pinned-message row.
    fn pins_row(&mut self, message: crate::app_api::Message, cx: &mut Context<Self>) -> AnyElement {
        let id = message.id.clone();
        let name = message
            .author
            .as_ref()
            .map(|user| {
                if let Some(display) = user.display_name.as_deref().filter(|value| !value.is_empty()) {
                    display.to_owned()
                } else if !user.username.is_empty() {
                    user.username.clone()
                } else {
                    crate::i18n::tr("server.unknown").to_owned()
                }
            })
            .unwrap_or_else(|| crate::i18n::tr("server.unknown").to_owned());
        let avatar_url = message.author.as_ref().and_then(|user| user.avatar_url.clone());
        let time = chrono::DateTime::parse_from_rfc3339(&message.created_at)
            .map(|value| crate::dates::date_time(&value.with_timezone(&chrono::Local), crate::dates::DateStyle::Short))
            .unwrap_or_default();
        let avatar = self.avatar_shaped(avatar_url.as_deref(), &name, 32.0, 14.0, Some(8.0), cx);
        let previous_read_only = std::mem::replace(&mut self.message_ui.read_only, true);
        let body = self.message_preview_body(&message, cx);
        self.message_ui.read_only = previous_read_only;

        let row_id = SharedString::from(format!("pin-row-{id}"));
        let jump_label = crate::i18n::tr("server.jumpToMessage");
        let unpin_tip = crate::i18n::tr("chat.unpinMessage");

        // Keep the actions in the header so they don't cover message text or media.
        let unpin_id = id.clone();
        let unpin = div()
            .id(SharedString::from(format!("pin-unpin-{id}")))
            .flex()
            .items_center()
            .justify_center()
            .size(px(24.0))
            .rounded(px(6.0))
            .border_1()
            .border_color(Theme::border_subtle())
            .bg(Theme::surface_overlay())
            .cursor_pointer()
            .text_color(crate::theme::tw::red_300())
            .hover(|s| s.bg(crate::theme::alpha(crate::theme::tw::red_500(), 0.2)))
            .simple_tooltip_at(
                SharedString::from(format!("pin-unpin-tip-{id}")),
                [SharedString::from(unpin_tip.to_owned())],
                crate::ui::tooltip::Side::Top,
            )
            .child(crate::ui::icon("icons/lucide-x.svg", 14.0, crate::theme::tw::red_300()))
            .on_click(cx.listener(move |this, _, _, cx| this.unpin_message(unpin_id.clone(), cx)));

        let jump = div()
            .id(SharedString::from(format!("pin-jump-{id}")))
            .flex()
            .items_center()
            .gap(px(4.0))
            .px(px(8.0))
            .h(px(24.0))
            .rounded(px(6.0))
            .border_1()
            .border_color(Theme::border_subtle())
            .bg(Theme::surface_overlay())
            .cursor_pointer()
            .text_size(px(12.0))
            .text_color(Theme::text_secondary())
            .hover(|s| s.bg(Theme::surface_inset()))
            .child(SharedString::from(jump_label.to_owned()))
            .child(crate::ui::icon("icons/lucide-arrow-right.svg", 12.0, Theme::text_secondary()))
            .on_click(cx.listener({
                let jump_id = id.clone();
                move |this, _, _, cx| {
                    this.jump_from_pins(jump_id.clone(), cx);
                }
            }));

        let actions = div()
            .flex_none()
            .flex()
            .items_center()
            .gap(px(4.0))
            .when(self.message_can_pin(),|d|d.child(unpin))
            .child(jump);

        div()
            .id(row_id)
            .relative()
            .rounded(px(8.0))
            .p(px(10.0))
            .bg(crate::theme::alpha(Theme::surface_overlay(), 0.4))
            .hover(|s| s.bg(crate::theme::alpha(Theme::surface_overlay(), 0.7)))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.0))
                    .child(avatar)
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .flex_col()
                            .child(
                                div()
                                    .text_size(px(13.0))
                                    .line_height(px(18.0))
                                    .font(crate::theme::inter(FontWeight::SEMIBOLD))
                                    .text_color(Theme::text_primary())
                                    .truncate()
                                    .child(SharedString::from(name)),
                            )
                            .child(
                                div()
                                    .text_size(px(11.0))
                                    .line_height(px(14.0))
                                    .text_color(Theme::text_muted())
                                    .truncate()
                                    .child(SharedString::from(time)),
                            ),
                    )
                    .child(actions),
            )
            .child(div().mt(px(8.0)).w_full().min_w_0().child(body))
            .into_any_element()
    }

    /// The search icon button in the channel header (React `ChannelHeader` search toggle). Active
    /// (panel open) tints accent over the accent-subtle surface, like the pin button.
    pub(crate) fn search_trigger(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let open = self.search_visible();
        let tip = crate::i18n::tr(if open { "search.hideSearch" } else { "search.showSearch" });
        div()
            .id("channel-search-button")
            .size(px(36.0))
            .flex_none()
            .flex()
            .items_center()
            .justify_center()
            .rounded(px(6.0))
            .cursor_pointer()
            .when(open, |b| b.bg(Theme::accent_subtle()))
            .when(!open, |b| b.hover(|s| s.bg(Theme::interactive_hover())))
            .simple_tooltip_at(
                "channel-search-button",
                [SharedString::from(tip.to_owned())],
                crate::ui::tooltip::Side::Bottom,
            )
            .child(crate::ui::icon(
                "icons/solar-magnifer-bold.svg",
                20.0,
                if open { Theme::accent_primary_text() } else { Theme::text_tertiary() },
            ))
            .on_click(cx.listener(|this, _, window, cx| this.toggle_search(window, cx)))
            .into_any_element()
    }

}

#[cfg(test)]
#[gpui::test]
fn pins_render_rich_text_with_channel_names_from_the_current_server(cx: &mut gpui::TestAppContext) {
    use gpui::AppContext as _;

    cx.update(|cx| {
        jubbio_ui::init(cx);
        let view = cx.new(|cx| HomeView::create(cx, false));
        view.update(cx, |view, cx| {
            view.bench_start("chat-search".into(), cx);
            let state = view.server.as_mut().unwrap();
            state.set_channels(Fetch::Ready(vec![crate::app_api::ChannelCategory {
                channels: vec![crate::app_api::Channel {
                    id: "5490463146859180032".into(),
                    name: "destek".into(),
                    channel_type: "text".into(),
                    effective_permissions: Some(u64::MAX),
                    ..Default::default()
                }],
                ..Default::default()
            }]));
            view.message_ui.selection.key = "900".into();
            let message = crate::app_api::Message {
                id: "900".into(),
                content: "**Destek** için <#5490463146859180032>".into(),
                ..Default::default()
            };
            drop(view.pins_row(message, cx));
            assert_eq!(view.message_ui.selection.text, "Destek için #destek");
            assert!(!view.message_ui.read_only);
        });
    });
}

/// One row of the member list: a group header or a member.
#[derive(Clone)]
pub enum Line {
    /// Display title and a stable group key (presence status + role id) used to merge pages.
    Header(String, String),
    Member(Member),
}

#[derive(Clone)]
pub struct Member {
    pub role_ids: Vec<String>,
    pub user_id: i64,
    pub is_bot: bool,
    pub username: String,
    pub name: String,
    pub avatar: Option<String>,
    pub color: Option<u32>,
    pub status: String,
    pub mobile_online: Option<bool>,
    pub activities: Value,
    pub custom: Option<String>,
    pub custom_emoji: Option<String>,
    pub staff: Option<(String, String)>,
    pub booster: bool,
    pub timed_out: bool,
    pub owner: bool,
    pub joined_at: Option<String>,
    pub account_created_at: Option<String>,
    pub offline: bool,
}

pub(crate) fn member_of(row: &Value, status: &str, color: u32) -> Member {
    let pick = |keys: &[&str]| {
        keys.iter()
            .filter_map(|key| row[*key].as_str())
            .find(|text| !text.is_empty())
            .map(str::to_owned)
    };
    // React reads member identity as `String(m.user_id ?? m.id)` — same lenient fallback here.
    let id_of = |key: &str| row[key].as_i64().or_else(|| row[key].as_str().and_then(|s| s.parse().ok()));
    let custom = crate::profile_store::custom_status_patch(row, None)
        .filter(|value| !value.is_null())
        .or_else(|| crate::profile_store::custom_status_patch(&row["user_metadata"], None))
        .unwrap_or_default();
    Member {
        role_ids: crate::wire::rows(&row["roles"]).iter()
            .filter_map(|role| crate::wire::id(role.get("id").or_else(|| role.get("role_id")).unwrap_or(role))).collect(),
        user_id: id_of("user_id").or_else(|| id_of("id")).unwrap_or(0),
        is_bot: row["is_bot"].as_bool().unwrap_or(false),
        username: pick(&["username"]).unwrap_or_default(),
        name: pick(&["nickname", "display_name", "username"]).unwrap_or_default(),
        avatar: pick(&["avatar_url"]),
        color: (color != 0).then_some(color),
        status: row["presence"]["status"]
            .as_str()
            .or_else(|| row["presence"].as_str())
            .or_else(|| row["presence_status"].as_str())
            .unwrap_or(status)
            .to_owned(),
        mobile_online: row["presence"]["mobile_online"].as_bool(),
        activities: row["presence"].get("activities").or_else(|| row.get("activities")).cloned().unwrap_or(Value::Null),
        custom: custom["text"]
            .as_str()
            .filter(|text| !text.is_empty())
            .map(str::to_owned),
        custom_emoji: custom["emoji"].as_str().map(str::to_owned),
        staff: row["staff_badge"]["name"].as_str().zip(row["staff_badge"]["icon_url"].as_str())
            .map(|(name, url)| (name.to_owned(), url.to_owned())),
        booster: row["is_booster"].as_bool().unwrap_or(false),
        timed_out: row["is_timed_out"].as_bool().unwrap_or(false),
        owner: row["isOwner"].as_bool().unwrap_or(false) || row["is_owner"].as_bool().unwrap_or(false),
        joined_at: pick(&["joined_at", "guild_joined_at", "joinedAt"]),
        account_created_at: pick(&["created_at", "account_created_at"])
            .or_else(|| row["user"]["created_at"].as_str().filter(|text| !text.is_empty()).map(str::to_owned)),
        offline: status == "offline",
    }
}

fn role_color(value: &Value) -> Option<u32> {
    crate::wire::uint(value)
        .or_else(|| u64::from_str_radix(value.as_str()?.strip_prefix('#')?, 16).ok())
        .filter(|color| (1..=0xffffff).contains(color))
        .map(|color| color as u32)
}

pub(crate) fn member_role_color(row: &Value, catalog: &std::collections::HashMap<&str, &Value>) -> Option<u32> {
    crate::wire::rows(&row["roles"])
        .iter()
        .filter_map(|reference| {
            let id = crate::wire::id(reference.get("id").or_else(|| reference.get("role_id")).unwrap_or(reference));
            let role = id.as_deref().and_then(|id| catalog.get(id).copied()).unwrap_or(reference);
            let color = role_color(&role["color"])?;
            let rank = crate::wire::uint(&role["position"]).filter(|rank| *rank > 0).unwrap_or(u64::MAX);
            let label = id.unwrap_or_else(|| role["name"].as_str().unwrap_or_default().to_owned());
            Some(((rank, label.len(), label), color))
        })
        .min_by(|(left, _), (right, _)| left.cmp(right))
        .map(|(_, color)| color)
        .or_else(|| role_color(&row["effective_role_color"]))
        .or_else(|| role_color(&row["_effectiveRoleColor"]))
}

/// `presence_groups` of the members response: online members by role, then the offline ones.
pub(crate) fn parse_members(raw: &Value, roles: &[(String, Value)]) -> Vec<Line> {
    let catalog = roles.iter().map(|(id, role)| (id.as_str(), role)).collect();
    let mut lines = Vec::new();
    let mut seen = std::collections::HashSet::new();
    let mut groups: Vec<_> = raw["presence_groups"].as_array().into_iter().flatten().collect();
    groups.sort_by_key(|group| group["status"] == "offline");
    for group in groups {
        let status = group["status"].as_str().unwrap_or("offline");
        let mut roles: Vec<_> = group["roles"].as_array().into_iter().flatten().collect();
        roles.sort_by_key(|role| {
            let position = role["role_position"].as_i64().unwrap_or(0);
            if position == 0 { i64::MAX } else { position }
        });
        for role in roles {
            let fallback = role_color(&role["role_color"]).unwrap_or_default();
            let members: Vec<_> = role["members"].as_array().into_iter().flatten()
                .map(|row| member_of(row, status, member_role_color(row, &catalog).unwrap_or(fallback)))
                .filter(|member| member.user_id > 0 && seen.insert(member.user_id)).collect();
            if members.is_empty() {
                continue;
            }
            let count = role["count"].as_u64().unwrap_or(members.len() as u64);
            let role_name = role["role_name"].as_str().unwrap_or("");
            let role_key = crate::wire::id(&role["role_id"]).filter(|id| !id.is_empty()).unwrap_or_else(|| role_name.to_owned());
            lines.push(Line::Header(
                format!("{} — {count}", if role_name == "all" { crate::i18n::tr("server.onlineMembers") } else { role_name }),
                format!("{status}:{role_key}"),
            ));
            lines.extend(
                members.into_iter().map(Line::Member),
            );
        }
        if let Some(members) = group["members"].as_array().filter(|members| !members.is_empty()) {
            let members: Vec<_> = members.iter()
                .map(|row| member_of(row, status, member_role_color(row, &catalog).unwrap_or_default()))
                .filter(|member| member.user_id > 0 && seen.insert(member.user_id)).collect();
            if members.is_empty() { continue; }
            let count = group["count"].as_u64().unwrap_or(members.len() as u64);
            lines.push(Line::Header(
                format!("{} — {count}", crate::i18n::tr(if status == "offline" { "server.offlineMembers" } else { "server.onlineMembers" })),
                format!("{status}:flat"),
            ));
            lines.extend(members.into_iter().map(Line::Member));
        }
    }
    lines
}

impl HomeView {
    pub fn load_members(&mut self, index: usize, channel: String, cx: &mut Context<Self>) {
        self.request_member_page(index, channel, None, cx);
    }

    pub(crate) fn load_more_members(&mut self, cx: &mut Context<Self>) {
        let Some(state) = self.server.as_ref() else { return };
        if state.members_loading_more { return; }
        let (Some(channel), Some(cursor)) = (self.primary_channel(), state.members_cursor.clone()) else { return };
        self.request_member_page(state.guild, channel, Some(cursor), cx);
    }

    fn request_member_page(&mut self, index: usize, channel: String, cursor: Option<String>, cx: &mut Context<Self>) {
        let Some(guild) = self.data().and_then(|data| data.guilds.get(index)).map(|guild| guild.id.clone()) else { return };
        let Some(state) = &mut self.server else { return };
        let request = crate::navigation::next_request_epoch();
        state.members_request = request;
        let revision = state.member_pages.revision;
        state.members_loading_more = true;
        let target = channel.clone();
        let page = cursor.clone();
        let request_guild = guild.clone();
        self.run_in_background(
            move |api| api.channel_members(&guild, &target, page.as_deref()),
            move |this, result, cx| {
                let Some(guild) = this.server.as_ref()
                    .and_then(|state| this.data()?.guilds.get(state.guild))
                    .filter(|guild| guild.id == request_guild)
                else { return };
                let hide_offline = guild.hide_offline;
                let roles = if result.is_ok() { this.guild_role_rows(&request_guild) } else { Vec::new() };
                if this.primary_channel().as_ref() != Some(&channel) { return; }
                let Some(state) = this.server.as_mut().filter(|state| state.members_request == request) else { return };
                state.members_loading_more = false;
                let page_failed = result.is_err();
                match result {
                    Ok(mut raw) => {
                        if hide_offline {
                            if let Some(groups) = raw["presence_groups"].as_array_mut() {
                                groups.retain(|group| group["status"] != "offline");
                            }
                        }
                        let mut rows = if cursor.is_some() {
                            let Fetch::Ready(current) = &mut state.members else { return };
                            std::mem::take(current)
                        } else {
                            state.member_pages = Default::default();
                            Vec::new()
                        };
                        state.members_cursor = crate::members_presence::next_cursor(&raw, cursor.as_deref());
                        let preserve_totals = cursor.is_some() && revision != state.member_pages.revision;
                        state.member_pages.merge(&mut rows, &raw, &roles, state.members_cursor.is_some(), preserve_totals);
                        for &id in &this.stores.profiles.deleted_bots {
                            state.member_pages.remove(&mut rows, id);
                        }
                        state.member_pages.reconcile(&mut rows, &this.stores.presence, hide_offline,
                            this.stores.guild_roles.get(&request_guild));
                        state.members = Fetch::Ready(rows);
                        if let Fetch::Ready(rows) = &state.members {
                            crate::members_sidebar::sync_list(&state.members_list, &mut state.members_keys, rows);
                        }
                    }
                    Err(error) if !matches!(state.members, Fetch::Ready(_)) => state.members = Fetch::Failed(error.message),
                    Err(_) => state.members_target = 0,
                }
                // After a presence refresh, keep fetching until the previously loaded depth is back.
                let loaded = match &state.members {
                    Fetch::Ready(rows) => rows.iter().filter(|line| matches!(line, Line::Member(_))).count(),
                    _ => 0,
                };
                let resume = state.members_cursor.is_some() && (loaded < state.members_target
                    || (loaded == 0 && matches!(state.members, Fetch::Ready(_)) && !page_failed));
                if !resume { state.members_target = 0; }
                cx.notify();
                if resume { this.load_more_members(cx); }
            },
            cx,
        );
    }

    pub fn members_panel(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let panel = self.member_sidebar(crate::members_sidebar::MemberSurface::Server, CHANNEL_SIDE_PANEL_WIDTH, cx);
        if let Some(probe) = self.tour_probe(crate::app_tour::Target::Members) {
            div().relative().h_full().flex_none().w(px(CHANNEL_SIDE_PANEL_WIDTH)).child(panel).child(probe).into_any_element()
        } else {
            panel
        }
    }

    pub(crate) fn server_member_identity(&self, user_id: i64) -> Option<crate::app_api::DMParticipant> {
        let Fetch::Ready(lines) = &self.server.as_ref()?.members else { return None };
        let member = lines.iter().find_map(|line| match line {
            Line::Member(member) if member.user_id == user_id => Some(member),
            _ => None,
        })?;
        Some(crate::app_api::DMParticipant {
            user_id,
            username: member.username.clone(),
            display_name: member.name.clone(),
            avatar_url: member.avatar.clone(),
            is_bot: Some(member.is_bot),
            presence: Some(crate::app_api::Presence {
                status: member.status.clone(),
                mobile_online: member.mobile_online,
                ..Default::default()
            }),
            custom_status: (member.custom.is_some() || member.custom_emoji.is_some())
                .then(|| serde_json::json!({ "text": member.custom, "emoji": member.custom_emoji })),
            ..Default::default()
        })
    }
}

/// Side of a channel row's leading tile: the picture of a channel with an avatar and the icon tile of one without share it.
const CHANNEL_TILE: f32 = 24.0;
const CHANNEL_ICON_SIZE: f32 = 18.0;
/// Keep the tile centered 22px from the left edge of the row.
const CHANNEL_ROW_HORIZONTAL_PADDING: f32 = 22.0 - CHANNEL_TILE / 2.0;
/// Height of a channel row: the tile sits the same distance from the top, bottom and left.
const CHANNEL_ROW: f32 = 40.0;
const CHANNEL_ROW_RADIUS: f32 = 6.0;

/// Channel type icon (`ChannelTypeIcons.icon`).
pub(crate) fn channel_icon(channel: &Channel) -> &'static str {
    channel_type_icon(&channel.channel_type)
}

pub(crate) fn channel_type_icon(kind: &str) -> &'static str {
    match kind {
        "announcement" => "icons/solar-megaphone-bold-duotone.svg",
        "voice" => "icons/solar-volume-loud-bold-duotone.svg",
        "dm" | "forum" => "icons/solar-chat-round-bold-duotone.svg",
        "stage" => "icons/solar-microphone-bold-duotone.svg",
        "rules" => "icons/solar-shield-bold-duotone.svg",
        "stream" => "icons/solar-clapperboard-play-bold-duotone.svg",
        "app" => "icons/solar-widget-bold-duotone.svg",
        "url" => crate::url_channel::ICON,
        _ => "icons/lucide-hash.svg",
    }
}

pub(crate) fn channel_topic_preview(topic: &str) -> gpui::StyledText {
    use crate::chat::markdown::{tokenize_links, Token};

    let one_line = topic.split_whitespace().collect::<Vec<_>>().join(" ");
    let one_line = crate::chat::emoji::parse_shortcodes(&one_line);
    let mut text = String::with_capacity(one_line.len());
    let mut highlights = Vec::new();
    for token in tokenize_links(&one_line) {
        match token {
            Token::Text(value) => text.push_str(&value),
            Token::MdLink { text: label, .. } | Token::Url(label) => {
                let start = text.len();
                text.push_str(&label);
                highlights.push((start..text.len(), gpui::HighlightStyle {
                    color: Some(crate::theme::tw::blue_400().into()),
                    underline: Some(gpui::UnderlineStyle { thickness: px(1.0), ..Default::default() }),
                    ..Default::default()
                }));
            }
            _ => unreachable!("topic previews only tokenize links and plain text"),
        }
    }
    gpui::StyledText::new(text).with_highlights(highlights)
}

impl HomeView {
    fn sidebar_room_key(channel_id: &str) -> impl IntoElement {
        let id = channel_id.to_owned();
        div()
            .id(SharedString::from(format!("room-key-{id}")))
            .size(px(16.)).flex_none()
            .simple_tooltip(format!("room-key-tip-{id}"), crate::i18n::tr("guildTools.protectedRoom"))
            .debug_selector(move || format!("sidebar-key-{id}"))
            .child(crate::ui::icon(crate::ui::action_icons::KEY, 16., Theme::text_muted()))
    }

    /// Sidebar channel row with an avatar or type icon, name, topic and unread indicators.
    fn channel_button(&mut self, channel: &Channel, selected: bool, manage: bool, can_move_voice: bool, has_participants: bool, cx: &mut Context<Self>) -> AnyElement {
        use crate::theme::{alpha, tw};
        let id = channel.id.clone();
        let menu_id = channel.id.clone();
        let menu_name = channel.name.clone();
        let menu_type = channel.channel_type.clone();
        let is_url = channel.channel_type == "url";
        let is_forum = channel.channel_type == "forum";
        let is_voice = matches!(channel.channel_type.as_str(), "voice" | "stage");
        let is_stage = channel.channel_type == "stage";
        // Guild id of the open server, for a voice join. The voice roster lives per guild.
        let join_guild = self
            .server
            .as_ref()
            .and_then(|state| self.data().and_then(|data| data.guilds.get(state.guild)))
            .map(|guild| guild.id.clone());
        let protected = self.role_preview_locked(&channel.id) || join_guild.as_deref().and_then(|guild| self.protected_rooms(guild))
            .is_some_and(|rooms| rooms.iter().any(|room| room.id == channel.id));
        let join_name = channel.name.clone();
        let live = channel.channel_type == "stream" && self.server.as_ref()
            .and_then(|state| self.data()?.guilds.get(state.guild))
            .is_some_and(|guild| guild.is_live == Some(true));
        let row_group = SharedString::from(format!("channel-hover-{id}"));
        let guest = self.has_server_preview();
        let actions = if guest { None } else { self.sidebar_channel_actions(channel, manage, row_group.clone(), cx) };
        let typing = if guest { None } else { self.sidebar_typing(&id, cx) };
        let guild_for_voice = join_guild.clone();
        let voice_target = channel.id.clone();
        // Roster of users currently in this voice channel (rendered under the row).
        let participants = if is_voice && has_participants {
            match &join_guild {
                Some(guild) => self.voice_participants(guild, &channel.id),
                None => Vec::new(),
            }
        } else {
            Vec::new()
        };
        let stage_topic = join_guild.as_deref().filter(|_| is_stage && !guest).and_then(|guild| {
            self.stage_live_topic(guild, &channel.id, !participants.is_empty(), cx)
        });
        let in_this_voice = !guest && self.voice.is_in(&channel.id);
        let mentions = if guest || is_url { 0 } else { self.sidebar_mentions(&channel.id) };
        let unread = !guest && !is_url && self.sidebar_channel_unread(&id);
        let strong = selected || unread || live || stage_topic.is_some();
        let avatar_url = channel.avatar_url.as_deref().filter(|url| !url.is_empty());
        let tile = match avatar_url.and_then(|url| self.images.get(url, 56, cx)) {
            Some(picture) => crate::media::picture(picture, format!("channel-avatar-{}", channel.id)).size(px(CHANNEL_TILE)).object_fit(gpui::ObjectFit::Cover).rounded(px(4.0)).into_any_element(),
            None => crate::ui::icon(
                channel_icon(channel),
                CHANNEL_ICON_SIZE,
                if live { tw::red_400() } else if unread && !selected { Theme::text_primary() } else { Theme::text_tertiary() },
            )
            .into_any_element(),
        };
        let pill = if mentions > 0 { 10.0 } else { 6.0 };
        // channel names carry emoji ("📚 rules"): drawn as the Twemoji pictures like everywhere else
        let name_content: AnyElement = if crate::chat::emoji::segments(&channel.name).iter().any(|segment| matches!(segment, crate::chat::emoji::Segment::Emoji(_))) {
            let mut row = div().flex().items_center().whitespace_nowrap();
            for (index, segment) in crate::chat::emoji::segments(&channel.name).into_iter().enumerate() {
                row = match segment {
                    crate::chat::emoji::Segment::Text(text) => row.child(SharedString::from(text.to_owned())),
                    crate::chat::emoji::Segment::Emoji(native) => {
                        let url = crate::chat::emoji::twemoji_url(native);
                        let picture = match self.images.get_fit_playing(&url, 32, false, cx) {
                            Some(image) => crate::media::picture(image, format!("channel-name-emoji-{}-{index}", channel.id))
                                .size(px(16.0)).flex_none().object_fit(gpui::ObjectFit::Contain).into_any_element(),
                            None => div().size(px(16.0)).flex_none().into_any_element(),
                        };
                        row.child(div().flex_none().mx(px(1.0)).child(picture))
                    }
                };
            }
            row.into_any_element()
        } else {
            SharedString::from(channel.name.clone()).into_any_element()
        };
        let label = div().min_w_0().truncate().text_size(px(13.0)).line_height(px(18.0))
            .font(crate::theme::inter(FontWeight::MEDIUM))
            .text_color(if strong { Theme::text_primary() } else { Theme::text_tertiary() })
            .child(name_content);
        let label = if let Some(topic) = channel.topic.as_deref().filter(|topic| !topic.trim().is_empty()) {
            div().flex_1().min_w_0().flex().flex_col().justify_center().child(label.w_full())
                .child(div().w_full().min_w_0().truncate().text_size(px(11.0)).line_height(px(14.0))
                    .font(crate::theme::inter(FontWeight::MEDIUM))
                    .text_color(Theme::text_muted()).child(channel_topic_preview(topic)))
                .into_any_element()
        } else {
            label.flex_1().into_any_element()
        };
        let row = div()
            .id(ElementId::Name(SharedString::from(format!("channel-{}", channel.id))))
            .debug_selector({
                let id = channel.id.clone();
                move || format!("sidebar-channel-{id}")
            })
            .group(row_group)
            .relative()
            .ml(px(12.0))
            .flex_none()
            .h(px(CHANNEL_ROW))
            .px(px(CHANNEL_ROW_HORIZONTAL_PADDING))
            .py(px(4.0))
            .flex()
            .items_center()
            .gap(px(12.0))
            .rounded(px(CHANNEL_ROW_RADIUS))
            .cursor_pointer()
            .when(!live && (selected || in_this_voice), |row| {
                row.bg(alpha(Theme::surface_overlay(), 0.8))
                    .child(crate::ui::raised_edge(CHANNEL_ROW_RADIUS).active())
            })
            .when(!live && !selected && !in_this_voice, |row| row.hover(|style| style.bg(alpha(Theme::surface_overlay(), 0.5))))
            .when(live, |row| row.bg(gpui::linear_gradient(
                90.0,
                gpui::linear_color_stop(alpha(tw::red_400(), if selected { 0.2 } else { 0.10 }), 0.0),
                gpui::linear_color_stop(alpha(tw::red_400(), 0.0), 1.0),
            )))
            .child(
                div()
                    .relative()
                    .size(px(CHANNEL_TILE))
                    .flex_none()
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(tile)
                    .when(avatar_url.is_some(), |tile| tile.child(
                        div().absolute().right(px(-6.0)).bottom(px(-6.0)).size(px(16.0))
                            .rounded_sm().bg(Theme::surface_base()).flex().items_center().justify_center()
                            .child(crate::ui::icon(channel_icon(channel), 10.0, Theme::text_tertiary())),
                    )),
            )
            .child(label)
            .when_some(stage_topic, |row, topic| row.child(
                div().id(SharedString::from(format!("stage-live-{}", channel.id)))
                    .flex_none().rounded(px(6.)).px(px(6.)).text_size(px(10.)).line_height(px(18.))
                    .font_weight(FontWeight::BOLD).bg(alpha(Theme::status_error(), 0.15)).text_color(Theme::status_error())
                    .simple_tooltip(format!("stage-live-topic-{}", channel.id), topic)
                    .child(crate::i18n::tr("stage.live")),
            ))
            .when(live, |row| row.child(
                div().flex_none().flex().items_center().gap(px(4.0)).px(px(6.0)).py(px(2.0)).rounded_sm()
                    .bg(alpha(tw::red_400(), 0.15)).text_color(tw::red_400()).text_size(px(9.0)).font_weight(FontWeight::BOLD)
                    .child(div().size(px(6.0)).rounded_full().bg(tw::red_400()))
                    .child(crate::i18n::tr("creatorPanel.liveBadge")),
            ))
            .when(channel.is_nsfw, |row| row.child(
                div().id(SharedString::from(format!("room-age-{}", channel.id)))
                    .flex_none().flex().items_center().gap(px(4.))
                    .text_size(px(12.)).line_height(px(16.)).font_weight(FontWeight::SEMIBOLD)
                    .text_color(tw::orange_400())
                    .simple_tooltip(format!("room-age-tip-{}", channel.id), crate::i18n::tr("guildTools.restricted"))
                    .child(crate::ui::icon(crate::ui::action_icons::SECURITY_WARNING, 18., tw::orange_400()))
                    .child("18+"),
            ))
            .when(protected, |row| row.child(Self::sidebar_room_key(&channel.id)))
            .when(channel.is_private, |row| row.child(crate::ui::icon(crate::ui::action_icons::LOCK, 16.0, Theme::text_muted())))
            .children(typing)
            .when(mentions > 0 && (!selected || is_forum), |row| {
                let channel = channel.id.clone();
                row.child(div().flex_none()
                    .debug_selector(move || format!("sidebar-channel-mention-{channel}-{mentions}-{selected}"))
                    .child(crate::ui::UnreadBadge::mention(mentions)))
            })
            .when_some(channel.user_limit.filter(|limit| is_voice && *limit > 0), |row, limit| {
                let count = participants.len() as i64;
                let full = count >= limit;
                // `text-[11px] font-medium tabular-nums leading-none`: two segments, the people in the room and the limit
                let (first_bg, first_fg) = if full {
                    (alpha(tw::red_500(), 0.25), tw::red_300())
                } else if count > 0 {
                    (alpha(gpui::rgb(0x6366f1), 0.2), gpui::rgb(0xa5b4fc).into())
                } else {
                    (alpha(Theme::surface_inset(), 0.25), Theme::text_secondary().into())
                };
                let (second_bg, second_fg) = if full { (alpha(gpui::rgb(0x7f1d1d), 0.4), alpha(tw::red_400(), 0.6)) } else { (alpha(Theme::surface_base(), 0.5), Theme::text_muted()) };
                row.child(div().flex_none().flex().items_center().rounded_full().border_1()
                    // overflow_hidden clips as a plain rect (no corner radii), so round the segments directly
                    .border_color(if full { alpha(tw::red_500(), 0.3) } else { Theme::border_subtle() })
                    .text_size(px(11.0))
                    .line_height(px(11.0))
                    .font(crate::theme::tabular(crate::theme::inter(FontWeight::MEDIUM)))
                    .child(div().px(px(6.0)).py(px(3.0)).rounded_l_full().bg(first_bg).text_color(first_fg).child(count.to_string()))
                    .child(div().px(px(6.0)).py(px(3.0)).rounded_r_full().bg(second_bg).text_color(second_fg).child(limit.to_string())))
            })
            .children(actions)
            .on_click(cx.listener(move |this, _, _, cx| {
                if guest {
                    this.select_discovery_channel(&id, cx);
                } else if is_url {
                    this.request_channel_url(id.clone(), cx);
                } else if is_forum {
                    this.open_forum_channel_by_user(id.clone(), cx);
                } else if is_voice {
                    // Join the voice channel (web `ChannelButton` handleClick -> joinVoiceChannel).
                    // `ChannelButton`: the click joins and opens the channel page.
                    if let Some(guild_id) = join_guild.clone() {
                        this.guild_open_voice(guild_id, id.clone(), join_name.clone(), cx);
                    }
                } else {
                    this.open_channel_by_user(id.clone(), cx);
                }
            }))
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(move |this, event: &gpui::MouseDownEvent, window, cx| {
                    cx.stop_propagation();
                    if !guest {
                        this.open_channel_menu(menu_id.clone(), menu_name.clone(), menu_type.clone(), event.position, window, cx);
                    }
                }),
            )
            // unread pill (web `-left-3 rounded-r-full bg-white`)
            .when(unread && !selected, |row| {
                row.child(
                    div()
                        .absolute()
                        .left(px(-12.0))
                        .top(px((CHANNEL_ROW - pill) / 2.0))
                        .w(px(4.0))
                        .h(px(pill))
                        .rounded_r(px(2.0))
                        .bg(tw::white()),
                )
            });
        if guest || !is_voice {
            return row.into_any_element();
        }
        // Voice channel with people in it: the channel row plus the participant list beneath it,
        // indented, each with a mic/deafen status icon (web renders VoiceChannelUsers under the row).
        let me_id = self.me_id();
        // Channel inset (12px) plus VoiceChannelParticipants' pl-3 and pr-2.
        let mut list = div().flex().flex_col().gap(px(2.0)).pl(px(24.0)).pr(px(8.0));
        for person in &participants {
            let is_me = me_id.as_deref() == Some(person.user_id.as_str());
            use crate::ui::GifHover;
            let row_key = format!("voice-participant-{}", person.user_id);
            let animate = (person.speaking && !person.self_mute) || crate::ui::gif::hovered(&row_key);
            let face = self.voice_avatar(person.avatar_url.as_deref(), &person.name, 24.0, 11.0, animate, cx);
            let user_id = person.user_id.parse::<i64>().ok();
            let bot = self.stores.users.get(&person.user_id).is_some_and(|row| row["is_bot"] == true || row["bot"] == true);
            let face = crate::profile_effects::avatar(if bot || self.stores.blocked_users.contains_key(&person.user_id) { 0 } else { user_id.unwrap_or_default() },
                24., face, self.voice.prefs.avatar_animation.playing(animate));
            let payload = guild_for_voice.as_ref().filter(|_| can_move_voice && !is_me).map(|guild| sidebar::VoiceDrag {
                guild: guild.clone(), source: voice_target.clone(), user: person.user_id.clone(), name: person.name.clone(),
            });
            let label = if person.name.is_empty() {
                SharedString::from(crate::i18n::tr("common.loading"))
            } else {
                SharedString::from(person.name.clone())
            };
            let status_icon = if person.self_deaf {
                Some("icons/jubbio-headphones-bold-muted-18.svg")
            } else if person.self_mute {
                Some("icons/jubbio-microphone-bold-muted-18.svg")
            } else {
                None
            };
            let can_watch = person.streaming && !is_me && guild_for_voice.as_deref().is_some_and(|guild| {
                let access = self.resolved_guild_access(guild);
                access.owner || (access.has(crate::permissions::VIEW_CHANNEL) && access.has(crate::permissions::CONNECT))
            });
            let hover_ids = (guild_for_voice.clone().unwrap_or_default(), channel.id.clone(), person.user_id.clone(), person.name.clone());
            // `VoiceParticipantDuration`: the time in the room right after the name
            let duration = guild_for_voice.as_deref().and_then(|guild| self.voice_duration_text(guild, &channel.id, &person.user_id));
            if duration.is_some() {
                self.voice_sidebar_clock(cx);
            }
            let speaking_now = person.speaking;
            let preview_hover = cx.listener({
                let (g, c, u, _) = hover_ids.clone();
                move |this, hovered: &bool, _, cx| if can_watch {
                    this.sidebar_preview_hover(&g, &c, &u, *hovered, cx);
                }
            });
            let person_row = div()
                    .id(SharedString::from(row_key.clone()))
                    .debug_selector({
                        let row_key = row_key.clone();
                        move || row_key
                    })
                    .gif_hover_with(row_key, preview_hover)
                    .flex()
                    .items_center()
                    .gap(px(8.0))
                    .w_full()
                    .px(px(8.0))
                    .py(px(5.0))
                    .rounded(px(4.0))
                    .cursor_pointer()
                    // `opacity-100` while speaking, `opacity-60 hover:opacity-80` otherwise
                    .opacity(if speaking_now { 1.0 } else { 0.6 })
                    .hover(move |s| {
                        let s = s.bg(alpha(Theme::surface_inset(), 0.35));
                        if speaking_now { s } else { s.opacity(0.8) }
                    })
                    // `w-6 h-6 rounded-full ring-2`: the ring sits outside the 24px picture and takes no room
                    .child(
                        div().relative()
                            .size(px(24.0))
                            .flex_none()
                            .child(face)
                            .when(speaking_now, |avatar| avatar.child(
                                div()
                                    .debug_selector(|| format!("sidebar-speaker-{}", person.user_id))
                                    .absolute().left(px(-2.0)).top(px(-2.0))
                                    .size(px(28.0))
                                    .rounded_full()
                                    .border_2()
                                    .border_color(Theme::accent_primary()),
                            )),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .text_size(px(13.0))
                            .line_height(px(18.0))
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(if speaking_now { Theme::text_primary() } else { Theme::text_secondary() })
                            .child(crate::name_style::name(person.user_id.parse::<i64>().ok(), label.clone())),
                    )
                    .children(guild_for_voice.as_deref().and_then(|guild| self.voice_app_badge(guild, &channel.id, &person.user_id, cx)))
                    .children(duration.map(|text| {
                        div()
                            .flex_none()
                            .text_size(px(10.0))
                            .font(crate::theme::tabular(crate::theme::inter(FontWeight::MEDIUM)))
                            .text_color(Theme::text_muted())
                            .child(SharedString::from(text))
                    }))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(4.0))
                            .when(person.streaming, |el| el.child(div().rounded(px(4.0)).px(px(6.0)).py(px(2.0))
                                .bg(tw::red_500()).text_color(tw::white()).text_size(px(11.0)).line_height(px(11.0)).font_weight(FontWeight::BOLD)
                                .child(crate::i18n::tr("server.live"))))
                            .when(person.video, |el| el.child(crate::ui::icon("icons/solar-videocamera-record-bold.svg", 18.0, Theme::accent_primary_text())))
                            .when_some(status_icon, |el, icon| {
                                el.child(crate::ui::icon(icon, 18.0, alpha(Theme::text_primary(), 0.4)))
                            }),
                    )
                    .when_some(user_id, |el, user| el.on_click(cx.listener(move |this, _, _, cx| {
                        this.open_profile_modal_for(user, bot, is_me, cx);
                    })))
                    .on_mouse_down(MouseButton::Right, |_, _, cx| cx.stop_propagation())
                    .when_some(payload, |el, payload| {
                        el.on_drag(payload, |drag, _, _, cx| cx.new(|_| sidebar::DragLabel(drag.name.clone())))
                    });
            if can_watch {
                // `StreamPreviewHover`: the thumbnail card on the right, opening after 350 ms
                let (g, c, u, n) = hover_ids;
                let content = self.sidebar_preview_card(&g, &c, &u, &n, cx);
                let mut card = crate::ui::HoverCard::new(SharedString::from(format!("stream-preview-{u}")), person_row)
                    .width(280.0)
                    .side(crate::ui::HoverSide::Right)
                    .align(crate::ui::HoverAlign::Start)
                    .side_offset(8.0)
                    .padding(8.0)
                    .delays(350, 150);
                for element in content {
                    card = card.child(element);
                }
                list = list.child(card);
            } else {
                list = list.child(person_row);
            }
        }
        div()
            .id(SharedString::from(format!("voice-drop-{voice_target}")))
            .flex_none()
            .flex()
            .flex_col()
            .child(row)
            .when(!participants.is_empty(), |el| el.child(list))
            .drag_over::<sidebar::VoiceDrag>({
                let target = voice_target.clone();
                move |style, drag, _, _| if target != drag.source && guild_for_voice.as_deref() == Some(drag.guild.as_str()) {
                    style.bg(alpha(Theme::accent_primary(), 0.14)).rounded_sm()
                } else { style }
            })
            .on_drop(cx.listener(move |this, drag: &sidebar::VoiceDrag, _, cx| {
                this.move_sidebar_voice_user(drag, &voice_target, cx);
            }))
            .into_any_element()
    }

    /// `ServerHeader` (Slint): the server card at the top of the channel list - banner, avatar, name
    /// with the verified / creator badges, member count. Clicking opens the server menu.
    pub(crate) fn server_header_card(&mut self, index: usize, cx: &mut Context<Self>) -> AnyElement {
        let Some(guild) = self.data().and_then(|data| data.guilds.get(index)).cloned() else {
            return div().into_any_element();
        };
        self.sidebar_guild_card(guild, Some(index), cx)
    }

    fn sidebar_guild_card(&mut self, guild: crate::app_api::GuildSummary, index: Option<usize>, cx: &mut Context<Self>) -> AnyElement {
        use crate::theme::{alpha, tw};
        let has_banner = guild.banner_url.as_deref().is_some_and(|u| !u.is_empty());
        let banner = guild.banner_url.as_deref().filter(|u| !u.is_empty()).and_then(|url| self.images.get_cover(url, 240, 120, cx));
        let vertical = self.nav_vertical();
        let sidebar_w = self.panel_width(self.viewport_w, vertical, true) - if vertical { 72.0 } else { 0.0 };
        let narrow = sidebar_w < 248.0;
        let banner_h = if has_banner { 120.0 } else { 0.0 };
        let details_h = if has_banner { 64.0 } else { 72.0 };
        let avatar_size = match (has_banner, narrow) {
            (true, false) => 64.0,
            (false, true) => 36.0,
            _ => 48.0,
        };
        let inset = if narrow { 8.0 } else { 12.0 };
        let avatar_gap = if narrow { 10.0 } else { 14.0 };
        let item_gap = if narrow { 6.0 } else { 8.0 };
        let menu_inset = if narrow { 4.0 } else { 8.0 };
        let avatar = guild.avatar_url.as_deref().and_then(|url| self.images.get(url, 64, cx));
        let initial = guild.name.chars().next().map(|c| c.to_uppercase().to_string()).unwrap_or_default();
        let members = guild
            .member_count
            .filter(|count| *count > 0)
            .map(|count| format!("{count} {}", crate::i18n::tr("server.members")));
        let fuel_bar = index.map(|_| self.sidebar_fuel_bar(&guild.id, has_banner, cx));
        let pending = index.and_then(|_| self.sidebar_pending_applications(&guild.id));

        let face = match avatar {
            Some(picture) => crate::media::picture(picture, format!("channel-sidebar-avatar-{}", guild.id)).size(px(avatar_size)).object_fit(gpui::ObjectFit::Cover).rounded(px(12.0)).into_any_element(),
            None => div()
                .size_full()
                .flex()
                .items_center()
                .justify_center()
                .text_size(px(20.0))
                .font(crate::theme::inter(FontWeight::BOLD))
                .text_color(Theme::text_secondary())
                .child(SharedString::from(initial))
                .into_any_element(),
        };
        let badge = |icon: &'static str, tint: Rgba, label: &'static str, id: &'static str| {
            div()
                .id(id)
                .size(px(16.0))
                .flex_none()
                .child(crate::ui::icon(icon, 16.0, tint))
                .simple_tooltip(format!("server-header-{id}"), crate::i18n::tr(label))
        };

        let tag = index.and_then(|_| crate::server_tag::guild_style(&guild.id));
        let has_marks = pending.is_some() || guild.is_verified == Some(true) || guild.is_creator == Some(true);
        // Keep the title and tag together. Status icons share the count line when space is tight.
        let add_marks = |row: gpui::Div| row
            .when_some(pending, |row, count| row.child(crate::home::count_badge(count, Theme::surface_base())))
            .when(guild.is_verified == Some(true), |row| {
                row.child(badge("icons/solar-verified-check-bold.svg", Theme::accent_primary_text(), "server.verifiedServer", "verified"))
            })
            .when(guild.is_creator == Some(true), |row| {
                row.child(badge("icons/solar-clapperboard-play-bold-duotone.svg", tw::red_400(), "discover.creatorServer", "creator"))
            });

        div()
            .id("server-header-card")
            .flex_none()
            .relative()
            .mx(px(10.0))
            .my(px(10.0))
            .p(px(8.0))
            .rounded(px(12.0))
            .when(!has_banner, |card| {
                card.border_1().border_flat().border_color(alpha(Theme::border_strong(), 0.5))
            })
            .child(
                div()
                    .id("server-header-inner")
                    .relative()
                    .children(self.tour_probe(crate::app_tour::Target::ServerHeader))
                    .debug_selector(|| "server-header-surface".into())
                    .h(px(banner_h + details_h))
                    .w_full()
                    .rounded(px(8.0))
                    .overflow_hidden()
                    .bg(alpha(Theme::surface_overlay(), 0.5))
                    .when(index.is_some(), |d| d.cursor_pointer().hover(|s| s.bg(alpha(Theme::surface_overlay(), 0.62))))
                    .when(has_banner, |c| {
                        c.child(
                            div()
                                .absolute()
                                .top_0()
                                .left_0()
                                .w_full()
                                .h(px(banner_h))
                                .debug_selector(|| "server-header-banner".into())
                                .rounded(px(8.0))
                                .bg(gpui::linear_gradient(
                                    135.0,
                                    gpui::linear_color_stop(alpha(Theme::accent_primary(), 0.2), 0.0),
                                    gpui::linear_color_stop(Theme::surface_inset(), 1.0),
                                ))
                                .children(banner.map(|picture| {
                                    crate::media::picture(picture, format!("channel-sidebar-banner-{}", guild.id)).absolute().inset_0().size_full().object_fit(gpui::ObjectFit::Cover).rounded(px(8.0))
                                }))
                                .when(index.is_some(), |card| card.child(
                                    div()
                                        .absolute()
                                        .top(px(8.0))
                                        .right(px(8.0))
                                        .size(px(28.0))
                                        .flex()
                                        .items_center()
                                        .justify_center()
                                        .rounded(px(6.0))
                                        .bg(alpha(tw::black(), 0.2))
                                        .child(crate::ui::icon("icons/solar-menu-dots-bold.svg", 16.0, tw::white())),
                                ))
                                .child(crate::ui::raised_edge(8.0)),
                        )
                    })
                    // The large avatar overlaps the banner. Smaller avatars center on the two text rows.
                    .child(
                        div()
                            .absolute()
                            .debug_selector(|| "server-header-avatar".into())
                            .left(px(inset))
                            .bottom(px(if has_banner && !narrow { 12.0 } else { (details_h - avatar_size) / 2.0 }))
                            .size(px(avatar_size))
                            .flex()
                            .items_center()
                            .justify_center()
                            .rounded(px(12.0))
                            .bg(Theme::surface_raised())
                            .when(has_banner, |a| a.border_3().border_color(Theme::surface_raised()))
                            .child(face),
                    )
                    // name + badges, member count
                    .child(
                        div()
                            .absolute()
                            .left(px(inset + avatar_size + avatar_gap))
                            .right(px(if has_banner || index.is_none() { inset } else { menu_inset + 28.0 + item_gap }))
                            .top(px(banner_h))
                            .h(px(details_h))
                            .flex()
                            .flex_col()
                            .justify_center()
                            .gap(px(4.0))
                            .child(
                                div()
                                    .debug_selector(|| "server-header-title".into())
                                    .flex()
                                    .items_center()
                                    .gap(px(item_gap))
                                    .child(
                                        div()
                                            .debug_selector(|| "server-header-name".into())
                                            .min_w_0()
                                            .truncate()
                                            .text_size(px(15.0))
                                            .line_height(px(20.0))
                                            .font(crate::theme::inter(FontWeight::SEMIBOLD))
                                            .text_color(Theme::text_primary())
                                            .child(SharedString::from(guild.name.clone())),
                                    )
                                    .children(tag.as_ref().map(|style| {
                                        crate::server_tag::badge(style).debug_selector(|| format!("header-server-tag-{}", style.tag))
                                    }))
                                    .when(tag.is_none(), add_marks),
                            )
                            .when(members.is_some() || (tag.is_some() && has_marks), |info| {
                                info.child(div().debug_selector(|| "server-header-meta".into()).flex().items_center().gap(px(item_gap))
                                    .when(tag.is_some(), add_marks)
                                    .children(members.map(|members| {
                                        div()
                                            .min_w_0()
                                            .flex()
                                            .items_center()
                                            .gap(px(4.0))
                                            .child(crate::ui::icon("icons/solar-users-group-rounded-bold-duotone.svg", 14.0, Theme::text_secondary()))
                                            .child(
                                                div()
                                                    .min_w_0()
                                                    .truncate()
                                                    .text_size(px(12.0))
                                                    .line_height(px(18.0))
                                                    .font(crate::theme::inter(FontWeight::MEDIUM))
                                                    .text_color(Theme::text_secondary())
                                                    .child(SharedString::from(members)),
                                            )
                                    })))
                            }),
                    )
                    .when(!has_banner && index.is_some(), |c| {
                        c.child(
                            div()
                                .absolute()
                                .right(px(menu_inset))
                                .top(px((details_h - 28.0) / 2.0))
                                .size(px(28.0))
                                .flex()
                                .items_center()
                                .justify_center()
                                .child(crate::ui::icon("icons/solar-menu-dots-bold.svg", 16.0, Theme::text_secondary())),
                        )
                    })
                    .when_some(index, |card, index| card
                        .child(crate::ui::anchor::probe("server-header-dropdown"))
                        .on_click(cx.listener(move |this, event: &gpui::ClickEvent, window, cx| {
                            this.open_sidebar_header_menu(index, event.position(), window, cx);
                        }))
                        .on_mouse_down(MouseButton::Right, cx.listener(move |this, event: &gpui::MouseDownEvent, window, cx| {
                            cx.stop_propagation();
                            this.open_sidebar_header_menu(index, event.position, window, cx);
                        }))),
            )
            .children(fuel_bar)
            .into_any_element()
    }
}

#[cfg(test)]
mod owner_tests {
    use super::member_of;

    #[test]
    fn member_owner_and_server_dates_come_from_the_member_row() {
        let row = serde_json::json!({
            "user_id": 7,
            "is_owner": true,
            "joined_at": "2024-03-21T10:20:30Z",
            "created_at": "2023-01-02T03:04:05Z"
        });
        let member = member_of(&row, "online", 0);
        assert!(member.owner);
        assert_eq!(member.joined_at.as_deref(), Some("2024-03-21T10:20:30Z"));
        assert_eq!(member.account_created_at.as_deref(), Some("2023-01-02T03:04:05Z"));
    }

    #[test]
    fn offline_member_names_use_the_highest_colored_role_or_the_effective_color() {
        let roles = vec![
            ("10".into(), serde_json::json!({"position": 0, "color": "#112233"})),
            ("20".into(), serde_json::json!({"position": 2, "color": "#334455"})),
            ("30".into(), serde_json::json!({"position": 1, "color": 0})),
        ];
        let raw = serde_json::json!({"presence_groups":[
            {"status":"online","roles":[{"role_name":"Mods","role_color":4478310,"members":[{"id":1}]}]},
            {"status":"offline","members":[
                {"id":2,"roles":["10",30,{"id":"20","color":"#ffffff"}]},
                {"id":3,"roles":[{"id":"40","position":1,"color":"#778899"}]},
                {"id":4,"roles":["missing"],"effective_role_color":11259375},
                {"id":5,"roles":["30"],"_effectiveRoleColor":"#123456"},
                {"id":6,"roles":[]},
            ]}
        ]});
        let rows = super::parse_members(&raw, &roles);
        let colors: Vec<_> = rows.iter().filter_map(|row| match row {
            super::Line::Member(member) => Some((member.user_id, member.offline, member.color)),
            _ => None,
        }).collect();
        assert_eq!(colors, [
            (1, false, Some(0x445566)),
            (2, true, Some(0x334455)),
            (3, true, Some(0x778899)),
            (4, true, Some(0xabcdef)),
            (5, true, Some(0x123456)),
            (6, true, None),
        ]);
    }
}

#[cfg(test)]
#[test]
fn entering_a_server_opens_its_last_channel_while_it_still_exists() {
    let channel = |id: &str, kind: &str| Channel { id: id.into(), channel_type: kind.into(), ..Default::default() };
    let categories = vec![ChannelCategory {
        channels: vec![channel("general", "text"), channel("lounge", "voice"), channel("ideas", "forum"), channel("news", "announcement")],
        ..Default::default()
    }];
    assert_eq!(pick_entry_channel(Some("news".into()), &categories).as_deref(), Some("news"));
    assert_eq!(pick_entry_channel(Some("ideas".into()), &categories).as_deref(), Some("ideas"));
    // a deleted channel, or one that is not a chat (voice), falls back to the first chat channel
    assert_eq!(pick_entry_channel(Some("gone".into()), &categories).as_deref(), Some("general"));
    assert_eq!(pick_entry_channel(Some("lounge".into()), &categories).as_deref(), Some("general"));
    assert_eq!(pick_entry_channel(None, &categories).as_deref(), Some("general"));
}
