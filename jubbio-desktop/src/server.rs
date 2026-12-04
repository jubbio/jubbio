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

const CHANNEL_SIDE_PANEL_WIDTH: f32 = 288.0;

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
        let Some(index) = self.server.as_ref().map(|state| state.guild) else {
            return (div().into_any_element(), div().into_any_element());
        };
        let (open_name, open_topic, open_avatar) = self
            .server
            .as_ref()
            .and_then(|state| {
                let Fetch::Ready(categories) = &state.channels else { return None };
                let active = state.channel.as_deref()?;
                categories.iter().flat_map(|category| &category.channels).find(|channel| channel.id == active)
            })
            .map(|channel| (
                channel.name.clone(),
                channel.topic.clone().filter(|topic| !topic.is_empty()),
                channel.avatar_url.clone().filter(|url| !url.is_empty()),
            ))
            .unwrap_or_default();
        let sidebar = self.channel_sidebar(index, cx);

        if let Some(page) = self.sidebar_orientation_page(cx) {
            return (sidebar, page);
        }

        // ---- forum channel: the forum panel replaces the chat content ----
        if self.server.as_ref().is_some_and(|state| state.forum.is_some()) {
            let content = self.forum_pane(cx);
            return (sidebar, content);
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
        let is_voice = self.open_voice_scope().is_some();
        let side_panel = if is_stream || is_voice { None } else { self.channel_side_panel(cx) };
        let stream_name = open_name.clone();
        let content = if is_voice {
            // The floating voice chat uses the same channel header as text
            // channels, without its member button or a second nested page.
            self.composer.update(cx, |input, cx| input.set_placeholder(placeholder, cx));
            let header = self.channel_chat_header("#", open_name, open_topic, cx);
            let body = if self.search_visible() {
                self.search_panel(cx)
            } else {
                self.chat_body(items, meta, error, list_state, cx)
            };
            crate::voice::panel::floating_chat(header, body)
        } else {
            self.chat_pane("#", open_name, placeholder, side_panel, items, meta, error, list_state, cx)
        };
        let content = if is_stream { self.stream_pane(content, &stream_name, window, cx) } else { content };
        let content = if is_app { self.app_pane(content, &stream_name, cx) } else { content };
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
                        "icons/solar-pin-bold-duotone.svg",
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
                        "icons/solar-pin-bold-duotone.svg",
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

    /// The right-docked message search panel (React `SearchPanel` sidebar, first slice: plain
    /// content search). ~380px wide, bordered on the left, with a query input + close button on
    /// top, a result count, and the result list / loading / empty / hint states below.
    pub(crate) fn search_panel(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let input = Some(self.message_search.search_input.clone());
        let list_state = self.message_search.search_list.clone();

        // ---- top bar: magnifer + input + close ----
        let focus_input = input.clone();
        let search_row = div()
            .id("search-input-box")
            .flex_1()
            .min_w_0()
            .min_h(px(42.0)).py(px(6.0))
            .px(px(10.0))
            .flex()
            .items_center()
            .gap(px(6.0))
            .rounded(px(8.0))
            .bg(crate::theme::alpha(Theme::surface_inset(), 0.4))
            .border_1()
            .border_color(Theme::border_subtle())
            .when_some(focus_input, |d, input| {
                d.on_mouse_down(gpui::MouseButton::Left, move |_, window, cx| input.read(cx).focus(window))
            })
            .child(crate::ui::icon(
                "icons/solar-magnifer-bold-duotone.svg",
                16.0,
                Theme::text_muted(),
            ))
            .children(input.map(|input| {
                div()
                    .flex_1()
                    .min_w_0()
                    .text_size(px(13.0))
                    .text_color(Theme::text_secondary())
                    .child(input)
            }));

        let close = div()
            .id("search-close-button")
            .size(px(30.0))
            .flex_none()
            .flex()
            .items_center()
            .justify_center()
            .rounded(px(6.0))
            .cursor_pointer()
            .hover(|s| s.bg(Theme::interactive_hover()))
            .child(crate::ui::icon("icons/lucide-x.svg", 16.0, Theme::text_tertiary()))
            .on_click(cx.listener(|this, _, _, cx| this.close_search(cx)));

        let header = div()
            .flex_none()
            .px(px(12.0))
            .py(px(10.0))
            .flex()
            .items_center()
            .gap(px(8.0))
            .border_b_1()
            .border_color(Theme::border_default())
            .child(search_row)
            .child(close);

        // ---- filter chips row (React `SearchPanel` FILTER_DEFS pinned/bot + HAS_DEFS) ----
        let filters = if self.message_search.search.is_none(){self.search_suggestions(cx)}else{self.search_filters(cx)};

        // ---- result count line (React `search.resultCount`) ----
        let count_line = match self.message_search.search.as_ref() {
            Some(Fetch::Ready(response)) => Some(crate::i18n::format(
                "search.resultCount",
                &[("count", &response.total_count.to_string())],
            )),
            _ => None,
        };
        let count = count_line.map(|label| {
            div()
                .flex_none()
                .px(px(14.0))
                .py(px(8.0))
                .text_size(px(11.0))
                .font(crate::theme::inter(FontWeight::MEDIUM))
                .text_color(Theme::text_muted())
                .child(SharedString::from(label))
        });

        // ---- body: hint / loading / failed / empty / results ----
        let has_results = matches!(&self.message_search.search, Some(Fetch::Ready(response)) if !response.messages.is_empty());
        let body = match &self.message_search.search {
            Some(Fetch::Loading) => self.search_loading(),
            Some(Fetch::Failed(error)) => self.search_message(error.clone()),
            Some(Fetch::Ready(response)) if response.messages.is_empty() => self.search_empty(),
            Some(Fetch::Ready(_)) => self.search_results(list_state, cx),
            _ => div().into_any_element(),
        };

        let content = div()
            .id("search-results-list")
            .flex_1()
            .min_h(px(0.0))
            .flex()
            .flex_col()
            .when(!has_results, |content| content.p(px(8.0)))
            .child(body);

        let more = matches!(&self.message_search.search, Some(Fetch::Ready(response)) if response.next_offset.is_some());
        let panel = div()
            .id("message-search-panel")
            .debug_selector(|| "message-search-panel".into())
            .flex_1()
            .min_h_0()
            .flex()
            .flex_col()
            .rounded(px(8.0))
            .border_1()
            .border_color(crate::theme::alpha(Theme::border_strong(), 0.4))
            .bg(Theme::surface_raised())
            .overflow_hidden()
            .child(header)
            .child(filters)
            .children(count)
            .child(content)
            .when(more, |panel| {
                panel.child(
                    div()
                        .id("search-load-more")
                        .flex_none()
                        .py(px(10.0))
                        .text_center()
                        .text_size(px(12.0))
                        .text_color(Theme::text_link())
                        .cursor_pointer()
                        .child(crate::i18n::tr("search.loadMore"))
                        .on_click(cx.listener(|this, _, _, cx| this.search_more(cx))),
                )
            })
            .child(
                div()
                    .flex_none()
                    .px(px(14.0))
                    .py(px(8.0))
                    .border_t_1()
                    .border_color(Theme::border_subtle())
                    .text_size(px(10.0))
                    .text_color(Theme::text_muted())
                    .child(format!(
                        "↑↓ {}   ↵ {}   esc {}",
                        crate::i18n::tr("search.navigate"),
                        crate::i18n::tr("search.select"),
                        crate::i18n::tr("search.closeKey")
                    )),
            );
        div().w(px(if self.open_scope().is_some_and(|s|s.0.is_none()){320.0}else{CHANNEL_SIDE_PANEL_WIDTH})).h_full().flex_none().min_h_0().py(px(12.0)).pr(px(12.0)).flex().flex_col().child(panel).into_any_element()
    }

    /// The selectable filter chips row under the search input (React `SearchPanel` FILTER_DEFS
    /// `pinned`/`bot` toggles + HAS_DEFS attachment kinds). Each chip toggles a `SearchParams`
    /// field and re-runs the current query. An active chip uses the accent-subtle surface + accent
    /// text, matching the search-trigger button's active state.
    fn search_filters(&self, cx: &mut Context<Self>) -> AnyElement {
        use crate::rest::search::SearchParamsHas;
        let (pinned, bot, has) = (self.message_search.search_pinned, self.message_search.search_bot, self.message_search.search_has.clone());

        let pinned_chip = self.search_filter_chip(
            "search-filter-pinned",
            "icons/solar-pin-bold-duotone.svg",
            crate::i18n::tr("search.hintPinned").to_owned(),
            pinned,
            cx.listener(|this, _, _, cx| this.toggle_search_pinned(cx)),
        );
        let bot_chip = self.search_filter_chip(
            "search-filter-bot",
            "icons/solar-ghost-bold-duotone.svg",
            crate::i18n::tr("search.hintBot").to_owned(),
            bot,
            cx.listener(|this, _, _, cx| this.toggle_search_bot(cx)),
        );

        // Attachment-kind chips (React HAS_DEFS: file/image/video/link/embed), single-select.
        let has_defs: [(&'static str, &'static str, &'static str, SearchParamsHas); 5] = [
            ("search-filter-has-file", "icons/solar-file-text-bold-duotone.svg", "search.hasFile", SearchParamsHas::File),
            ("search-filter-has-image", "icons/lucide-image.svg", "search.hasImage", SearchParamsHas::Image),
            ("search-filter-has-video", "icons/solar-videocamera-record-bold-duotone.svg", "search.hasVideo", SearchParamsHas::Video),
            ("search-filter-has-link", "icons/solar-global-bold-duotone.svg", "search.hasLink", SearchParamsHas::Link),
            ("search-filter-has-embed", "icons/solar-link-bold-duotone.svg", "search.hasEmbed", SearchParamsHas::Embed),
        ];

        let mut row = div()
            .flex_none()
            .px(px(12.0))
            .py(px(8.0))
            .flex()
            .flex_wrap()
            .gap(px(6.0))
            .border_b_1()
            .border_color(Theme::border_subtle())
            .child(pinned_chip)
            .child(bot_chip);

        for (id, icon, key, kind) in has_defs {
            let active = has.as_ref() == Some(&kind);
            let chip = self.search_filter_chip(
                id,
                icon,
                crate::i18n::tr(key).to_owned(),
                active,
                cx.listener(move |this, _, _, cx| this.set_search_has(kind.clone(), cx)),
            );
            row = row.child(chip);
        }

        row.into_any_element()
    }

    /// One filter chip: icon + label, accent-subtle surface + accent text when active, hover tint
    /// otherwise (matching `search_trigger`).
    fn search_filter_chip(
        &self,
        id: &'static str,
        icon: &'static str,
        label: String,
        active: bool,
        on_click: impl Fn(&gpui::ClickEvent, &mut gpui::Window, &mut gpui::App) + 'static,
    ) -> AnyElement {
        let text_color = if active { Theme::accent_primary_text() } else { Theme::text_tertiary() };
        div()
            .id(id)
            .h(px(26.0))
            .px(px(8.0))
            .flex()
            .flex_none()
            .items_center()
            .gap(px(5.0))
            .rounded(px(6.0))
            .cursor_pointer()
            .border_1()
            .border_color(if active { Theme::accent_subtle() } else { Theme::border_subtle() })
            .when(active, |b| b.bg(Theme::accent_subtle()))
            .when(!active, |b| b.hover(|s| s.bg(Theme::interactive_hover())))
            .child(crate::ui::icon(icon, 14.0, text_color))
            .child(
                div()
                    .text_size(px(11.0))
                    .font(crate::theme::inter(FontWeight::MEDIUM))
                    .text_color(text_color)
                    .child(SharedString::from(label)),
            )
            .on_click(on_click)
            .into_any_element()
    }

    /// Centered loading spinner (React loading branch).
    fn search_loading(&self) -> AnyElement {
        div()
            .flex()
            .items_center()
            .justify_center()
            .py(px(48.0))
            .child(crate::ui::spinner("search-spinner", 24.0, Theme::accent_primary()))
            .into_any_element()
    }

    /// A plain error row.
    fn search_message(&self, text: String) -> AnyElement {
        div()
            .px(px(12.0))
            .py(px(24.0))
            .text_size(px(13.0))
            .text_color(Theme::danger())
            .child(SharedString::from(text))
            .into_any_element()
    }


    /// Empty state when a query returned no results (React `search.noResults`).
    fn search_empty(&self) -> AnyElement {
        let title = crate::i18n::tr("search.noResults");
        let desc = crate::i18n::tr("search.noResultsHint");
        self.search_placeholder("icons/solar-magnifer-bold-duotone.svg", title.to_owned(), desc.to_owned())
    }

    /// Shared centered icon + title + description placeholder.
    fn search_placeholder(&self, icon: &'static str, title: String, desc: String) -> AnyElement {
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
                    .child(crate::ui::icon(icon, 28.0, Theme::text_muted())),
            )
            .child(
                div()
                    .mb(px(4.0))
                    .text_size(px(14.0))
                    .font(crate::theme::inter(FontWeight::MEDIUM))
                    .text_color(Theme::text_secondary())
                    .child(SharedString::from(title)),
            )
            .child(
                div()
                    .max_w(px(240.0))
                    .text_size(px(12.0))
                    .text_color(Theme::text_muted())
                    .text_center()
                    .child(SharedString::from(desc)),
            )
            .into_any_element()
    }

    fn search_results(
        &self,
        state: gpui::ListState,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let view = cx.entity();
        let list = gpui::list(state.clone(), move |index, _, cx| {
            view.update(cx, |view, cx| {
                let Some(Fetch::Ready(results)) = &view.message_search.search else {
                    return div().into_any_element();
                };
                let Some(message) = results.messages.get(index).cloned() else {
                    return div().into_any_element();
                };
                div()
                    .when(index != 0, |row| row.pt(px(6.0)))
                    .child(view.search_row(message, view.message_search.active_result == Some(index), cx))
                    .into_any_element()
            })
        })
        .flex_1()
        .p(px(8.0));
        div()
            .relative()
            .flex_1()
            .min_h_0()
            .flex()
            .flex_col()
            .child(list)
            .child(crate::ui::scrollbar(
                "search-results-scrollbar",
                crate::ui::ScrollMetrics::from_list(&state),
                crate::ui::ScrollTarget::List(state),
            ))
            .into_any_element()
    }

    /// One search result row with a preview and a shortcut to the message.
    fn search_row(&mut self, message: crate::rest::search::SearchMessage, active: bool, cx: &mut Context<Self>) -> AnyElement {
        let author = &message.author;
        let name = author
            .display_name
            .as_deref()
            .filter(|value| !value.is_empty())
            .map(str::to_owned)
            .unwrap_or_else(|| {
                if author.username.is_empty() {
                    crate::i18n::tr("server.unknown").to_owned()
                } else {
                    author.username.clone()
                }
            });
        let avatar_url = author.avatar_url.clone();
        let time = chrono::DateTime::parse_from_rfc3339(&message.created_at)
            .map(|value| crate::dates::date_time(&value.with_timezone(&chrono::Local), crate::dates::DateStyle::Short))
            .unwrap_or_default();
        let jump_id = message.id.clone();
        let jump_channel=message.channel_id.clone();
        let forwarded = message.forwarded_from.as_ref();
        let text = if message.content.is_empty() {
            forwarded.and_then(|message| message.content.as_deref()).unwrap_or_default()
        } else {
            &message.content
        };
        let content = truncate_chars(text, 280);
        let has_content = !content.is_empty();
        let attachments = message.attachments.as_deref()
            .or_else(|| forwarded.and_then(|message| message.attachments.as_deref()))
            .unwrap_or_default();
        let has_embed = message.embeds.as_ref().is_some_and(|embeds| !embeds.is_empty());
        let type_label = match message.r#type.as_str() {
            "poll" => Some(crate::i18n::tr("search.poll")),
            "forward" => Some(crate::i18n::tr("search.forwarded")),
            _ => None,
        };
        let avatar = self.avatar(avatar_url.as_deref(), &name, 32.0, 13.0, cx);
        let row_id = SharedString::from(format!("search-row-{}", message.id));

        let (images, files): (Vec<_>, Vec<_>) = attachments.iter().partition(|item| {
            item.content_type.starts_with("image/") || item.content_type.starts_with("video/") && item.thumbnail_url.is_some()
        });
        let mut previews = div().flex().flex_wrap().items_center().gap(px(4.0));
        for item in images.iter().take(3) {
            let url = item.thumbnail_url.as_deref().unwrap_or(&item.url);
            let thumbnail = reqwest::Url::parse(url).ok().filter(|url| matches!(url.scheme(), "http" | "https"))
                .and_then(|url| self.images.get_cover(url.as_str(), 64, 44, cx));
            let frame = div().size(px(44.0)).rounded(px(4.0)).bg(Theme::surface_inset())
                .flex().items_center().justify_center();
            previews = previews.child(if let Some(image) = thumbnail {
                frame.child(crate::media::picture(image, format!("search-thumb-{}", item.id)).size_full().rounded(px(4.0)))
            } else {
                frame.child(crate::ui::icon("icons/solar-gallery-bold-duotone.svg", 16.0, Theme::text_muted()))
            });
        }
        if images.len() > 3 {
            previews = previews.child(div().text_size(px(11.0)).text_color(Theme::text_muted())
                .child(crate::i18n::format("search.moreImages", &[("count", &(images.len() - 3).to_string())])));
        }
        let mut file_rows = div().flex().flex_col().gap(px(2.0));
        for item in files.iter().take(2) {
            file_rows = file_rows.child(div().flex().items_center().gap(px(4.0)).text_size(px(11.0)).text_color(Theme::text_muted())
                .child(crate::ui::icon("icons/solar-paperclip-bold-duotone.svg", 12.0, Theme::text_muted()))
                .child(div().min_w_0().truncate().child(item.filename.clone())));
        }
        if files.len() > 2 {
            file_rows = file_rows.child(div().text_size(px(11.0)).text_color(Theme::text_muted())
                .child(crate::i18n::format("search.moreFiles", &[("count", &(files.len() - 2).to_string())])));
        }

        let body = div()
            .flex_1()
            .min_w_0()
            .flex()
            .flex_col()
            .gap(px(2.0))
            .child(
                div()
                    .flex()
                    .items_baseline()
                    .gap(px(8.0))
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
                            .flex_none()
                            .text_size(px(11.0))
                            .line_height(px(16.0))
                            .text_color(Theme::text_muted())
                            .child(SharedString::from(time)),
                    ),
            )
            .when(has_content, |d| {
                d.child(
                    div()
                        .text_size(px(13.0))
                        .line_height(px(18.0))
                        .text_color(Theme::text_secondary())
                        .child(SharedString::from(content)),
                )
            })
            .when_some(type_label, |row, label| row.child(div().text_size(px(11.0)).text_color(Theme::text_muted()).child(label)))
            .when(!has_content && type_label.is_none() && (has_embed || !attachments.is_empty()), |row| {
                row.child(div().text_size(px(12.0)).text_color(Theme::text_muted()).child(crate::i18n::tr("search.media")))
            })
            .when(!images.is_empty(), |row| row.child(previews))
            .when(!files.is_empty(), |row| row.child(file_rows));

        div()
            .debug_selector(|| format!("search-result-{}", message.id))
            .id(row_id)
            .rounded(px(8.0))
            .p(px(10.0))
            .cursor_pointer()
            .bg(crate::theme::alpha(Theme::surface_overlay(), 0.4))
            .when(active, |row| row.bg(Theme::interactive_hover()))
            .hover(|s| s.bg(crate::theme::alpha(Theme::surface_overlay(), 0.7)))
            .simple_tooltip(format!("search-jump-{}", message.id), crate::i18n::tr("search.jumpToMessage"))
            .child(div().flex().gap(px(10.0)).child(avatar).child(body))
            .on_click(cx.listener(move |this, _, window, cx| {
                this.open_search_result(&jump_channel, &jump_id, window, cx);
            }))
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

/// Truncate to at most `max` chars, appending an ellipsis (React `truncateText`).
fn truncate_chars(text: &str, max: usize) -> String {
    if text.chars().count() <= max {
        return text.to_owned();
    }
    let mut out: String = text.chars().take(max.saturating_sub(1)).collect();
    out.push('…');
    out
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
    Member {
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
        custom: row["custom_status"]["text"]
            .as_str()
            .filter(|text| !text.is_empty())
            .map(str::to_owned),
        custom_emoji: row["custom_status"]["emoji"].as_str().map(str::to_owned),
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

/// `presence_groups` of the members response: online members by role, then the offline ones.
pub fn parse_members(raw: &Value) -> Vec<Line> {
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
            let members: Vec<_> = role["members"].as_array().into_iter().flatten()
                .map(|row| member_of(row, status, role["role_color"].as_u64().unwrap_or(0) as u32))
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
            let members: Vec<_> = members.iter().map(|member| member_of(member, status, 0))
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

fn merge_member_page(current: &mut Vec<Line>, incoming: Vec<Line>) {
    let mut known: std::collections::HashSet<i64> = current.iter().filter_map(|line| match line {
        Line::Member(member) => Some(member.user_id),
        _ => None,
    }).collect();
    let mut groups: Vec<(String, String, Vec<Member>)> = Vec::new();
    for line in incoming {
        match line {
            Line::Header(title, key) => groups.push((title, key, Vec::new())),
            Line::Member(member) if known.insert(member.user_id) => {
                if let Some((_, _, members)) = groups.last_mut() { members.push(member); }
            }
            _ => {}
        }
    }
    for (title, key, members) in groups {
        if members.is_empty() { continue; }
        let start = current.iter().position(|line| matches!(line, Line::Header(_, existing) if *existing == key));
        match start {
            Some(start) => {
                let end = current.iter().enumerate().skip(start + 1).find_map(|(index, line)| matches!(line, Line::Header(..)).then_some(index)).unwrap_or(current.len());
                current.splice(end..end, members.into_iter().map(Line::Member));
            }
            None => {
                current.push(Line::Header(title, key));
                current.extend(members.into_iter().map(Line::Member));
            }
        }
    }
}

impl HomeView {
    pub fn load_members(&mut self, index: usize, channel: String, cx: &mut Context<Self>) {
        self.request_member_page(index, channel, None, cx);
    }

    pub(crate) fn load_more_members(&mut self, cx: &mut Context<Self>) {
        let Some(state) = self.server.as_ref() else { return };
        if state.members_loading_more { return; }
        let (Some(channel), Some(cursor)) = (state.channel.clone(), state.members_cursor.clone()) else { return };
        self.request_member_page(state.guild, channel, Some(cursor), cx);
    }

    fn request_member_page(&mut self, index: usize, channel: String, cursor: Option<String>, cx: &mut Context<Self>) {
        let Some(guild) = self.data().and_then(|data| data.guilds.get(index)).map(|guild| guild.id.clone()) else { return };
        let Some(state) = &mut self.server else { return };
        let request = crate::navigation::next_request_epoch();
        state.members_request = request;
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
                let Some(state) = this.server.as_mut().filter(|state| {
                    state.members_request == request && state.channel.as_deref() == Some(&channel)
                }) else { return };
                state.members_loading_more = false;
                match result {
                    Ok(mut raw) => {
                        if hide_offline {
                            if let Some(groups) = raw["presence_groups"].as_array_mut() {
                                groups.retain(|group| group["status"] != "offline");
                            }
                        }
                        let rows = parse_members(&raw);
                        if cursor.is_some() {
                            if let Fetch::Ready(current) = &mut state.members {
                                merge_member_page(current, rows);
                            }
                        } else {
                            state.members = Fetch::Ready(rows);
                        }
                        state.members_cursor = raw["page_info"]["has_next"].as_bool().unwrap_or(false)
                            .then(|| crate::wire::id(&raw["page_info"]["next_cursor"]))
                            .flatten().filter(|next| !next.is_empty() && Some(next) != cursor.as_ref());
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
                let resume = state.members_cursor.is_some() && loaded < state.members_target;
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

/// Channel type icon (`ChannelTypeIcons.icon`).
pub(crate) fn channel_icon(channel: &Channel) -> &'static str {
    match channel.channel_type.as_str() {
        "voice" | "announcement" => "icons/solar-volume-loud-bold-duotone.svg",
        "dm" | "forum" => "icons/solar-chat-round-bold-duotone.svg",
        "stage" => "icons/solar-radio-bold-duotone.svg",
        "rules" => "icons/solar-shield-bold-duotone.svg",
        "stream" => "icons/solar-clapperboard-play-bold-duotone.svg",
        "app" => "icons/solar-widget-bold-duotone.svg",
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
    /// `ChannelButton` (Slint): 44px row, 32px icon tile, name + topic, markers and the mention badge,
    /// with the unread pill at the row's left edge.
    fn channel_button(&mut self, channel: &Channel, selected: bool, manage: bool, can_move_voice: bool, has_participants: bool, cx: &mut Context<Self>) -> AnyElement {
        use crate::theme::{alpha, tw};
        let id = channel.id.clone();
        let menu_id = channel.id.clone();
        let menu_name = channel.name.clone();
        let menu_type = channel.channel_type.clone();
        // React routes every other channel type (rules included) to the chat view.
        let is_forum = channel.channel_type == "forum";
        let is_voice = channel.channel_type == "voice";
        let has_limit = is_voice || channel.channel_type == "stage";
        // Guild id of the open server, for a voice join. The voice roster lives per guild.
        let join_guild = self
            .server
            .as_ref()
            .and_then(|state| self.data().and_then(|data| data.guilds.get(state.guild)))
            .map(|guild| guild.id.clone());
        let join_name = channel.name.clone();
        let live = channel.channel_type == "stream" && self.server.as_ref()
            .and_then(|state| self.data()?.guilds.get(state.guild))
            .is_some_and(|guild| guild.is_live == Some(true));
        let row_group = SharedString::from(format!("channel-hover-{id}"));
        let actions = self.sidebar_channel_actions(channel, manage, row_group.clone(), cx);
        let typing = self.sidebar_typing(&id, cx);
        let guild_for_voice = join_guild.clone();
        let voice_target = channel.id.clone();
        // Roster of users currently in this voice channel (rendered under the row).
        let participants = if has_limit && has_participants {
            match &join_guild {
                Some(guild) => self.voice_participants(guild, &channel.id),
                None => Vec::new(),
            }
        } else {
            Vec::new()
        };
        let in_this_voice = self.voice.is_in(&channel.id);
        let mentions = self.sidebar_mentions(&channel.id);
        let unread = self.unread.channel(&id).unread > 0 || mentions > 0;
        let strong = selected || unread || live;
        let avatar_url = channel.avatar_url.as_deref().filter(|url| !url.is_empty());
        let tile = match avatar_url.and_then(|url| self.images.get(url, 32, cx)) {
            Some(picture) => crate::media::picture(picture, format!("channel-avatar-{}", channel.id)).size(px(32.0)).object_fit(gpui::ObjectFit::Cover).rounded(px(4.0)).into_any_element(),
            None => crate::ui::icon(
                channel_icon(channel),
                16.0,
                if live { tw::red_400() } else if unread && !selected { Theme::text_primary() } else { Theme::text_tertiary() },
            )
            .into_any_element(),
        };
        let pill = if mentions > 0 { 10.0 } else { 6.0 };
        let label = div().min_w_0().truncate().text_size(px(14.0)).line_height(px(18.0))
            .font(crate::theme::inter(FontWeight::MEDIUM))
            .text_color(if strong { Theme::text_primary() } else { Theme::text_tertiary() })
            .child(SharedString::from(channel.name.clone()));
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
            .h(px(44.0))
            // px = py (the 32px tile sits 6px from every edge)
            .px(px(6.0))
            .py(px(6.0))
            .flex()
            .items_center()
            .gap(px(12.0))
            .rounded(px(4.0))
            .cursor_pointer()
            .when(!live && (selected || in_this_voice), |row| row.bg(alpha(Theme::surface_overlay(), 0.8)).border_1().border_color(alpha(tw::white(), 0.06)))
            .when(!live && !selected && !in_this_voice, |row| row.hover(|style| style.bg(alpha(Theme::surface_overlay(), 0.5))))
            .when(live, |row| row.bg(gpui::linear_gradient(
                90.0,
                gpui::linear_color_stop(alpha(tw::red_400(), if selected { 0.2 } else { 0.10 }), 0.0),
                gpui::linear_color_stop(alpha(tw::red_400(), 0.0), 1.0),
            )))
            .child(
                div()
                    .relative()
                    .size(px(32.0))
                    .flex_none()
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded(px(4.0))
                    .bg(alpha(Theme::surface_inset(), 0.5))
                    .child(tile)
                    .when(avatar_url.is_some(), |tile| tile.child(
                        div().absolute().right(px(-6.0)).bottom(px(-6.0)).size(px(16.0))
                            .rounded_sm().bg(Theme::surface_base()).flex().items_center().justify_center()
                            .child(crate::ui::icon(channel_icon(channel), 10.0, Theme::text_tertiary())),
                    )),
            )
            .child(label)
            .when(live, |row| row.child(
                div().flex_none().flex().items_center().gap(px(4.0)).px(px(6.0)).py(px(2.0)).rounded_sm()
                    .bg(alpha(tw::red_400(), 0.15)).text_color(tw::red_400()).text_size(px(9.0)).font_weight(FontWeight::BOLD)
                    .child(div().size(px(6.0)).rounded_full().bg(tw::red_400()))
                    .child(crate::i18n::tr("creatorPanel.liveBadge")),
            ))
            .when(channel.is_nsfw, |row| row.child(crate::ui::icon("icons/lucide-triangle-alert.svg", 12.0, tw::orange_400())))
            .when(channel.is_private, |row| row.child(crate::ui::icon("icons/solar-lock-bold-duotone.svg", 14.0, Theme::text_muted())))
            .children(typing)
            .when(mentions > 0 && !selected, |row| {
                row.child(crate::home::count_badge(mentions as u64, Theme::surface_base()).metrics(20.0, 20.0, 12.0, 4.0))
            })
            .when_some(channel.user_limit.filter(|limit| has_limit && *limit > 0), |row, limit| {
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
                if is_forum {
                    this.open_forum_channel_by_user(id.clone(), cx);
                } else if is_voice {
                    // Join the voice channel (web `ChannelButton` handleClick -> joinVoiceChannel).
                    // `ChannelButton`: the click joins and opens the channel page.
                    if let Some(guild_id) = join_guild.clone() {
                        this.open_channel_by_user(id.clone(), cx);
                        if !this.voice.is_in(&id) {
                            this.sidebar_join_voice(guild_id, id.clone(), join_name.clone(), cx);
                        }
                    }
                } else {
                    this.open_channel_by_user(id.clone(), cx);
                }
            }))
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(move |this, event: &gpui::MouseDownEvent, window, cx| {
                    cx.stop_propagation();
                    this.open_channel_menu(menu_id.clone(), menu_name.clone(), menu_type.clone(), event.position, window, cx);
                }),
            )
            // unread pill (web `-left-3 rounded-r-full bg-white`)
            .when(unread && !selected, |row| {
                row.child(
                    div()
                        .absolute()
                        .left(px(-12.0))
                        .top(px((44.0 - pill) / 2.0))
                        .w(px(4.0))
                        .h(px(pill))
                        .rounded_r(px(2.0))
                        .bg(tw::white()),
                )
            });
        if !is_voice {
            return row.into_any_element();
        }
        // Voice channel with people in it: the channel row plus the participant list beneath it,
        // indented, each with a mic/deafen status icon (web renders VoiceChannelUsers under the row).
        let me_id = self.me_id();
        let mut list = div().flex().flex_col().gap(px(2.0)).pl(px(36.0));
        for person in &participants {
            let is_me = me_id.as_deref() == Some(person.user_id.as_str());
            let face = self.avatar(person.avatar_url.as_deref(), &person.name, 24.0, 11.0, cx);
            let user_id = person.user_id.parse::<i64>().ok();
            let bot = self.stores.users.get(&person.user_id).is_some_and(|row| row["is_bot"] == true || row["bot"] == true);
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
            let person_row = div()
                    .id(SharedString::from(format!("voice-participant-{}", person.user_id)))
                    .flex()
                    .items_center()
                    .gap(px(8.0))
                    .w_full()
                    .px(px(8.0))
                    .py(px(5.0))
                    .rounded(px(4.0))
                    .cursor_pointer()
                    // `opacity-100` while speaking, `opacity-60 hover:opacity-80` otherwise
                    .opacity(if person.speaking { 1.0 } else { 0.6 })
                    .hover(move |s| {
                        let s = s.bg(alpha(Theme::surface_inset(), 0.35));
                        if speaking_now { s } else { s.opacity(0.8) }
                    })
                    // `w-6 h-6 rounded-full ring-2`: the ring sits outside the 24px picture and takes no room
                    .child(
                        div()
                            .size(px(24.0))
                            .flex_none()
                            .child(
                                div()
                                    .size(px(28.0))
                                    .m(px(-2.0))
                                    .rounded_full()
                                    .border_2()
                                    .border_color(if person.speaking { Theme::accent_primary() } else { alpha(tw::black(), 0.0) })
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .child(div().size(px(24.0)).rounded_full().overflow_hidden().child(face)),
                            ),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .text_size(px(13.0))
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(if person.speaking { Theme::text_primary() } else { Theme::text_secondary() })
                            .child(crate::name_style::name(person.user_id.parse::<i64>().ok(), label.clone())),
                    )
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
                    })
                    .when(can_watch, |el| {
                        let (g, c, u, _) = hover_ids.clone();
                        el.on_hover(cx.listener(move |this, hovered: &bool, _, cx| this.sidebar_preview_hover(&g, &c, &u, *hovered, cx)))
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
    fn server_header_card(&mut self, index: usize, cx: &mut Context<Self>) -> AnyElement {
        use crate::theme::{alpha, tw};
        let Some(guild) = self.data().and_then(|data| data.guilds.get(index)).cloned() else {
            return div().into_any_element();
        };
        let has_banner = guild.banner_url.as_deref().is_some_and(|u| !u.is_empty());
        let banner = guild.banner_url.as_deref().filter(|u| !u.is_empty()).and_then(|url| self.images.get_cover(url, 240, 120, cx));
        let avatar_size = if has_banner { 64.0 } else { 48.0 };
        let avatar = guild.avatar_url.as_deref().and_then(|url| self.images.get(url, 64, cx));
        let initial = guild.name.chars().next().map(|c| c.to_uppercase().to_string()).unwrap_or_default();
        let members = guild
            .member_count
            .filter(|count| *count > 0)
            .map(|count| format!("{count} {}", crate::i18n::tr("server.members")));
        let card_h = if has_banner { 172.0 } else { 72.0 };
        let fuel_bar = self.sidebar_fuel_bar(&guild.id, cx);
        let pending = self.sidebar_pending_applications(&guild.id);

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

        div()
            .id("server-header-card")
            .flex_none()
            .relative()
            .mx(px(10.0))
            .my(px(10.0))
            .p(px(8.0))
            .rounded(px(12.0))
            .border_1()
            .border_color(alpha(Theme::border_strong(), 0.5))
            .child(
                div()
                    .id("server-header-inner")
                    .relative()
                    .children(self.tour_probe(crate::app_tour::Target::ServerHeader))
                    .h(px(card_h))
                    .w_full()
                    .rounded(px(8.0))
                    .overflow_hidden()
                    .cursor_pointer()
                    .bg(alpha(Theme::surface_overlay(), 0.5))
                    .hover(|s| s.bg(alpha(Theme::surface_overlay(), 0.62)))
                    .when(has_banner, |c| {
                        c.child(
                            div()
                                .absolute()
                                .top_0()
                                .left_0()
                                .w_full()
                                .h(px(120.0))
                                .rounded_t(px(8.0))
                                .bg(gpui::linear_gradient(
                                    135.0,
                                    gpui::linear_color_stop(alpha(Theme::accent_primary(), 0.2), 0.0),
                                    gpui::linear_color_stop(Theme::surface_inset(), 1.0),
                                ))
                                .children(banner.map(|picture| {
                                    crate::media::picture(picture, format!("channel-sidebar-banner-{}", guild.id)).absolute().inset_0().size_full().object_fit(gpui::ObjectFit::Cover).rounded_t(px(8.0))
                                }))
                                .child(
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
                                ),
                        )
                    })
                    // avatar (overlaps the banner by 20px)
                    .child(
                        div()
                            .absolute()
                            .left(px(12.0))
                            .top(px(if has_banner { 100.0 } else { 12.0 }))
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
                            .left(px(if has_banner { 88.0 } else { 72.0 }))
                            .right(px(if has_banner { 12.0 } else { 44.0 }))
                            .top(px(if has_banner { 120.0 } else { 0.0 }))
                            .h(px(if has_banner { 44.0 } else { 72.0 }))
                            .flex()
                            .flex_col()
                            .justify_center()
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap(px(6.0))
                                    .child(
                                        div()
                                            .min_w_0()
                                            .truncate()
                                            .text_size(px(15.0))
                                            // the default line height is far taller than the text: the two lines sit close together
                                            .line_height(px(18.0))
                                            .font(crate::theme::inter(FontWeight::SEMIBOLD))
                                            .text_color(Theme::text_primary())
                                            .child(SharedString::from(guild.name.clone())),
                                    )
                                    .when_some(pending, |row, count| row.child(crate::home::count_badge(count, Theme::surface_base())))
                                    .when(guild.is_verified == Some(true), |row| {
                                        row.child(badge("icons/solar-verified-check-bold.svg", Theme::accent_primary_text(), "server.verifiedServer", "verified"))
                                    })
                                    .when(guild.is_creator == Some(true), |row| {
                                        row.child(badge("icons/solar-clapperboard-play-bold-duotone.svg", tw::red_400(), "discover.creatorServer", "creator"))
                                    }),
                            )
                            .children(members.map(|members| {
                                div()
                                    .flex()
                                    .items_center()
                                    .gap(px(4.0))
                                    .child(crate::ui::icon("icons/solar-users-group-rounded-bold-duotone.svg", 14.0, Theme::text_secondary()))
                                    .child(
                                        div()
                                            .truncate()
                                            .text_size(px(12.0))
                                            .line_height(px(17.0))
                                            .font(crate::theme::inter(FontWeight::MEDIUM))
                                            .text_color(Theme::text_secondary())
                                            .child(SharedString::from(members)),
                                    )
                            })),
                    )
                    .when(!has_banner, |c| {
                        c.child(
                            div()
                                .absolute()
                                .right(px(8.0))
                                .top(px(22.0))
                                .size(px(28.0))
                                .flex()
                                .items_center()
                                .justify_center()
                                .child(crate::ui::icon("icons/solar-menu-dots-bold.svg", 16.0, Theme::text_secondary())),
                        )
                    })
                    .child(crate::ui::anchor::probe("server-header-dropdown"))
                    .on_click(cx.listener(move |this, event: &gpui::ClickEvent, window, cx| {
                        this.open_sidebar_header_menu(index, event.position(), window, cx);
                    }))
                    .on_mouse_down(MouseButton::Right, cx.listener(move |this, event: &gpui::MouseDownEvent, window, cx| {
                        cx.stop_propagation();
                        this.open_sidebar_header_menu(index, event.position, window, cx);
                    })),
            )
            .child(fuel_bar)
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
