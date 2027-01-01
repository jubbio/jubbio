use super::*;
use crate::{
    theme::{alpha, tw, Theme},
    ui::{GifHover, icon},
};
use gpui::{div, px, AnyElement, FontWeight, SharedString};
use std::{borrow::Cow, collections::HashSet};

#[derive(Clone)]
struct Suggestion {
    title: String,
    hint: String,
    icon: &'static str,
    color: gpui::Rgba,
    value: String,
    complete: bool,
    avatar: Option<String>,
}

pub(super) struct SelectedSearchFilter {
    pub(super) value: String,
    pub(super) label: String,
    pub(super) icon: &'static str,
    pub(super) color: gpui::Rgba,
}

const RAW_SEARCH: &str = "\u{0}raw-search";

impl HomeView {
    fn message_search_suggestions(&self, cx: &gpui::App) -> Vec<Suggestion> {
        let text = self.message_search.search_input.read(cx).text();
        let tail = text.rsplit_once(' ').map_or(text, |(_, tail)| tail);
        let filter = if self.message_search.submitted { None } else { active_filter(text) };
        let mut suggestions = Vec::new();
        if let Some((prefix, _, query)) = filter {
            let needle = query.to_lowercase();
            if prefix == "in" {
                if let Some((Some(guild), _)) = self.open_scope() {
                    let groups = self.channel_sync.list(&guild).map(Cow::Borrowed)
                        .or_else(|| self.known_channels(&guild).map(Cow::Owned));
                    if let Some(groups) = groups {
                        for row in groups.iter().flat_map(|group| &group.channels) {
                            if row.channel_type == "forum" || !row.name.to_lowercase().contains(&needle)
                                || row.effective_permissions.is_some_and(|mask| {
                                    !crate::permissions::has(mask, crate::permissions::VIEW_CHANNEL)
                                })
                            {
                                continue;
                            }
                            suggestions.push(Suggestion {
                                title: format!("#{}", row.name),
                                hint: crate::i18n::tr("search.filterChannel").to_owned(),
                                icon: crate::server::channel_icon(row),
                                color: tw::blue_400(),
                                value: format!("in:{}", row.id),
                                complete: true,
                                avatar: None,
                            });
                            if suggestions.len() == 24 {
                                break;
                            }
                        }
                    }
                }
            } else if matches!(prefix, "from" | "mentions") {
                let (key, icon, color) = if prefix == "from" {
                    ("from", "icons/solar-user-bold.svg", tw::green_400())
                } else {
                    ("mentions", "icons/solar-users-group-rounded-bold.svg", gpui::rgb(0x22d3ee))
                };
                if self.open_scope().is_some_and(|(guild, _)| guild.is_some()) {
                    let count = query.encode_utf16().count();
                    let result = self.message_search.member_search.as_ref().filter(|(term, _)| term == query);
                    if count < 3 || result.is_some_and(|(_, rows)| rows.is_none()) {
                        let title = if count < 3 {
                            crate::i18n::format("search.minChars", &[("count", "3")])
                        } else {
                            crate::i18n::tr("search.memberSearching").to_owned()
                        };
                        suggestions.push(Suggestion {
                            title, hint: String::new(), icon,
                            color: Theme::text_muted(), value: String::new(), complete: false,
                            avatar: None,
                        });
                    }
                    if let Some((_, Some(rows))) = result {
                        for user in rows.iter().take(24) {
                            let id = user.user_id.to_string();
                            suggestions.push(Suggestion {
                                title: user.display_name.clone().filter(|name| !name.is_empty()).unwrap_or_else(|| user.username.clone()),
                                hint: format!("@{}", user.username),
                                icon, color,
                                value: format!("{key}:{id}"), complete: true,
                                avatar: self.stores.users.get(&id).and_then(|row| row["avatar_url"].as_str())
                                    .filter(|url| !url.is_empty()).map(str::to_owned)
                                    .or_else(|| user.avatar_url.clone()),
                            });
                        }
                    }
                    suggestions.push(raw_suggestion(text));
                    return suggestions;
                }
                let matches_needle = |name: &str, username: &str| {
                    needle.is_empty()
                        || name.to_lowercase().contains(&needle)
                        || username.to_lowercase().contains(&needle)
                };
                let mut users = self
                    .stores
                    .users
                    .iter()
                    .filter_map(|(id, row)| {
                        let name = stored_search_name(row)?;
                        let username = row["username"].as_str().unwrap_or_default();
                        let avatar = row["avatar_url"].as_str();
                        matches_needle(name, username).then_some((Cow::Borrowed(id.as_str()), name, username, avatar))
                    })
                    .collect::<Vec<_>>();
                if let Some(data) = self.data() {
                    let mut seen = HashSet::new();
                    for friend in &data.friends {
                        if !seen.insert(friend.friend_id) {
                            continue;
                        }
                        let id = friend.friend_id.to_string();
                        if self.stores.users.get(&id).and_then(stored_search_name).is_some() {
                            continue;
                        }
                        let user = &friend.friend_metadata;
                        let name = if user.display_name.is_empty() { &user.username } else { &user.display_name };
                        if matches_needle(name, &user.username) {
                            users.push((Cow::Owned(id), name, &user.username, user.avatar_url.as_deref()));
                        }
                    }
                }
                users.sort_by(|a, b| a.1.cmp(b.1));
                for (id, name, username, avatar) in users.into_iter().take(24) {
                    suggestions.push(Suggestion {
                        title: name.to_owned(),
                        hint: format!("@{username}"),
                        icon, color,
                        value: format!("{key}:{id}"),
                        complete: true,
                        avatar: avatar.map(str::to_owned),
                    });
                }
            } else if prefix == "has" {
                for (value, key, hint, path) in [
                    (
                        "file",
                        "search.hasFile",
                        "search.hasFileHint", "icons/solar-file-text-bold-duotone.svg",
                    ),
                    (
                        "image",
                        "search.hasImage",
                        "search.hasImageHint", "icons/lucide-image.svg",
                    ),
                    (
                        "video",
                        "search.hasVideo",
                        "search.hasVideoHint", "icons/solar-videocamera-record-bold-duotone.svg",
                    ),
                    (
                        "link",
                        "search.hasLink",
                        "search.hasLinkHint", "icons/solar-global-bold-duotone.svg",
                    ),
                    (
                        "embed",
                        "search.hasEmbed",
                        "search.hasEmbedHint", "icons/solar-code-bold.svg",
                    ),
                ] {
                    if value.contains(&needle) || crate::i18n::tr(key).to_lowercase().contains(&needle) {
                        suggestions.push(Suggestion {
                            title: crate::i18n::tr(key).into(),
                            hint: crate::i18n::tr(hint).into(),
                            icon: path,
                            color: tw::amber_400(),
                            value: format!("has:{value}"),
                            complete: true,
                            avatar: None,
                        });
                    }
                }
            }
        } else {
            let needle = tail.to_lowercase();
            for (prefix, title, hint, path, color, complete) in [
                (
                    "from:",
                    "search.hintFrom",
                    "search.hintFromSub", "icons/solar-user-bold.svg",
                    tw::green_400(),
                    false,
                ),
                (
                    "in:",
                    "search.hintChannel",
                    "search.hintChannelSub", "icons/lucide-hash.svg",
                    tw::blue_400(),
                    false,
                ),
                (
                    "has:",
                    "search.hintHas",
                    "search.hintHasSub", "icons/solar-paperclip-bold-duotone.svg",
                    tw::amber_400(),
                    false,
                ),
                (
                    "mentions:",
                    "search.hintMentions",
                    "search.hintMentionsSub", "icons/solar-users-group-rounded-bold.svg",
                    gpui::rgb(0x22d3ee),
                    false,
                ),
                (
                    "pinned:true",
                    "search.hintPinned",
                    "search.prefixPinned", "icons/solar-pin-bold-duotone.svg",
                    tw::red_400(),
                    true,
                ),
                (
                    "bot:true",
                    "search.hintBot",
                    "search.prefixBot", "icons/solar-ghost-bold-duotone.svg",
                    tw::purple_400(),
                    true,
                ),
                (
                    "before:",
                    "search.hintBefore",
                    "search.hintBeforeSub", "icons/solar-clock-circle-bold-duotone.svg",
                    tw::orange_400(),
                    false,
                ),
                (
                    "after:",
                    "search.hintAfter",
                    "search.hintAfterSub", "icons/solar-clock-circle-bold-duotone.svg",
                    gpui::rgb(0x2dd4bf),
                    false,
                ),
            ] {
                if prefix == "in:" && self.open_scope().is_none_or(|s| s.0.is_none()) {
                    continue;
                }
                if self.message_search.filters_open || needle.is_empty()
                    || crate::i18n::tr(title).to_lowercase().contains(&needle)
                    || prefix.contains(&needle)
                    || crate::i18n::tr(hint).to_lowercase().starts_with(&needle)
                {
                    suggestions.push(Suggestion {
                        title: crate::i18n::tr(title).into(),
                        hint: crate::i18n::tr(hint).into(),
                        icon: path,
                        color,
                        value: prefix.into(),
                        complete,
                        avatar: None,
                    });
                }
            }
        }
        if filter.is_some() && !text.trim().is_empty() {
            suggestions.truncate(24);
            suggestions.push(raw_suggestion(text));
        } else {
            suggestions.truncate(25);
        }
        suggestions
    }
    fn apply_search_suggestion(&mut self, suggestion: Suggestion, window: &mut Window, cx: &mut Context<Self>) {
        if suggestion.value == RAW_SEARCH {
            self.message_search.raw_search = true;
            self.run_search(cx);
            return;
        }
        if suggestion.value.is_empty() { return; }
        self.message_search.raw_search = false;
        let input = self.message_search.search_input.clone();
        let text = input.read(cx).text().to_owned();
        let start = active_filter(&text).map(|(_, start, _)| start).unwrap_or_else(|| {
            if self.message_search.filters_open { text.len() } else { text.rfind(' ').map_or(0, |i| i + 1) }
        });
        let prefix = &text[..start];
        self.message_search.suggestion_index = 0;
        input.read(cx).focus(window);
        if suggestion.complete {
            self.select_search_filter(SelectedSearchFilter {
                value: suggestion.value,
                label: suggestion.title,
                icon: suggestion.icon,
                color: suggestion.color,
            }, prefix, cx);
            return;
        }
        let gap = if prefix.is_empty() || prefix.ends_with(char::is_whitespace) { "" } else { " " };
        input.update(cx, |input, cx| input.set_text(&format!("{prefix}{gap}{}", suggestion.value), cx));
        self.message_search.query_task = None;
        self.message_search.submitted = false;
        self.message_search.calendar_month = None;
        self.message_search.search_generation = self.message_search.search_generation.wrapping_add(1);
        self.refresh_search_members(cx);
        cx.notify();
    }

    pub(super) fn select_search_filter(&mut self, filter: SelectedSearchFilter, prefix: &str, cx: &mut Context<Self>) {
        if let Some((key, _)) = filter.value.split_once(':') {
            self.message_search.selected_filters.retain(|old| {
                old.value.split_once(':').is_none_or(|(existing, _)| existing != key)
            });
        }
        self.message_search.selected_filters.push(filter);
        self.message_search.raw_search = false;
        self.message_search.calendar_month = None;
        self.message_search.search_input.update(cx, |input, cx| input.set_text(prefix, cx));
        self.update_search_placeholder(cx);
        self.refresh_search_members(cx);
        self.run_search(cx);
    }

    pub(super) fn update_search_placeholder(&self, cx: &mut Context<Self>) {
        let placeholder = if self.message_search.has_selected_filters() {
            format!("{}...", crate::i18n::tr("common.search"))
        } else {
            crate::i18n::tr("search.placeholder").to_owned()
        };
        self.message_search.search_input.update(cx, |input, cx| input.set_placeholder(placeholder, cx));
    }

    pub(super) fn selected_search_chips(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        self.message_search.selected_filters.iter().map(|filter| {
            let value = filter.value.clone();
            let remove_id = format!("search-remove-{value}");
            let color = filter.color;
            div()
                .id(SharedString::from(format!("search-selected-{value}")))
                .debug_selector(|| format!("search-selected-{value}"))
                .flex_none()
                .h(px(22.0))
                .flex()
                .items_center()
                .gap(px(4.0))
                .pl(px(6.0))
                .pr(px(4.0))
                .rounded(px(5.0))
                .bg(alpha(color, 0.15))
                .child(icon(filter.icon, 12.0, alpha(color, 0.7)).flex_none())
                .child(div().max_w(px(80.0)).truncate().text_size(px(12.0)).font_weight(FontWeight::MEDIUM).text_color(color).child(filter.label.clone()))
                .child(div().id("remove").debug_selector(|| remove_id).ml(px(2.0)).size(px(16.0)).flex_none().flex().items_center().justify_center()
                    .cursor_pointer().rounded(px(3.0)).hover(|button| button.bg(alpha(color, 0.16)))
                    .child(icon("icons/lucide-x.svg", 10.0, color))
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.message_search.selected_filters.retain(|filter| filter.value != value);
                        this.update_search_placeholder(cx);
                        this.message_search.search_input.read(cx).focus(window);
                        this.run_search(cx);
                    })))
                .into_any_element()
        }).collect()
    }

    pub(super) fn search_suggestions(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let suggestions = self.message_search_suggestions(cx);
        let mut list = div()
            .id("search-suggestions")
            .min_h_0()
            .max_h(px(440.0))
            .overflow_y_scroll()
            .flex()
            .flex_col();
        let text = self.message_search.search_input.read(cx).text();
        let prefix = if self.message_search.submitted { None } else { filter_prefix(text) };
        let header = if matches!(prefix, Some("from" | "mentions")) {
            "search.headerUsers"
        } else if prefix.is_some_and(|prefix| prefix.eq_ignore_ascii_case("in")) {
            "search.headerChannels"
        } else if prefix.is_some_and(|prefix| prefix.eq_ignore_ascii_case("has")) {
            "search.headerContentType"
        } else if prefix.is_some_and(|prefix| prefix.eq_ignore_ascii_case("before")) {
            "search.headerBeforeDate"
        } else if prefix.is_some_and(|prefix| prefix.eq_ignore_ascii_case("after")) {
            "search.headerAfterDate"
        } else {
            "search.headerFilters"
        };
        list = list.child(
            div()
                .px(px(12.0))
                .pt(px(8.0))
                .pb(px(4.0))
                .text_size(px(11.0))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(Theme::text_muted())
                .child(crate::i18n::tr(header)),
        );
        for (index, suggestion) in suggestions.into_iter().enumerate() {
            let active = index == self.message_search.suggestion_index;
            let value = suggestion.clone();
            let avatar_row = format!("search-member-{}", suggestion.value);
            let is_member = suggestion.value.starts_with("from:") || suggestion.value.starts_with("mentions:");
            let visual = if suggestion.complete && is_member {
                self.avatar_in_row(
                    &avatar_row, suggestion.avatar.as_deref().filter(|url| !url.is_empty()),
                    &suggestion.title, 32.0, 12.0, Some(6.0), cx,
                )
            } else {
                icon(suggestion.icon, 20.0, suggestion.color).into_any_element()
            };
            list = list.child(
                div()
                    .id(("search-suggestion", index))
                    .px(px(12.0))
                    .py(px(8.0))
                    .flex_none()
                    .cursor_pointer()
                    .flex()
                    .items_center()
                    .gap(px(10.0))
                    .when(active, |d| d.bg(alpha(Theme::accent_primary(), 0.1)))
                    .when(!active, |d| d.hover(|d| d.bg(alpha(Theme::surface_overlay(), 0.4))))
                    .when(suggestion.complete && is_member, |row| row.gif_hover(avatar_row))
                    .child(div().flex_none().child(visual))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .flex_col()
                            .gap(px(1.0))
                            .child(
                                div()
                                    .text_size(px(13.0))
                                    .line_height(px(16.0))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(if active { Theme::text_primary() } else { Theme::text_secondary() })
                                    .child(SharedString::from(suggestion.title)),
                            )
                            .child(
                                div()
                                    .text_size(px(11.0))
                                    .line_height(px(14.0))
                                    .text_color(Theme::text_muted())
                                    .child(suggestion.hint),
                            ),
                    )
                    .on_click(
                        cx.listener(move |this, _, window, cx| this.apply_search_suggestion(value.clone(), window, cx)),
                    ),
            );
        }
        list.into_any_element()
    }
    pub(crate) fn search_keyboard(&mut self, key: &str, window: &mut Window, cx: &mut Context<Self>) {
        let input = self.message_search.search_input.read(cx).text();
        if key == "backspace" && input.is_empty() && self.message_search.selected_filters.pop().is_some() {
            self.update_search_placeholder(cx);
            self.run_search(cx);
            cx.stop_propagation();
            return;
        }
        let filtering = self.message_search.filters_open
            || (!self.message_search.submitted && (filter_prefix(input).is_some() || partial_filter_prefix(input)));
        if let Some(Fetch::Ready(results)) = self.message_search.search.as_ref().filter(|_| !filtering) {
            if results.messages.is_empty() || !matches!(key, "up" | "down" | "enter") {
                return;
            }
            let active = self.message_search.active_result;
            if key == "enter" {
                let Some(message) = active.and_then(|index| results.messages.get(index)) else {
                    return;
                };
                let (channel, id) = (message.message.channel_id.clone(), message.message.id.clone());
                self.open_search_result(&channel, &id, window, cx);
            } else {
                // Keep source indices for pagination and the scroll anchor,
                // but only select cards that can still be displayed.
                let allowed = |index: &usize| results.messages.get(*index)
                    .is_some_and(|hit| self.search_row_allowed(&hit.message));
                let len = results.messages.len();
                let next = match active {
                    Some(i) if key == "up" => (0..i.min(len)).rev().find(allowed),
                    Some(i) => (i.saturating_add(1)..len).find(allowed),
                    None => (0..len).find(allowed),
                }.or_else(|| active.filter(allowed));
                self.message_search.active_result = next;
                if let Some(index) = next {
                    self.message_search.search_list.scroll_to_reveal_item(index);
                }
                cx.notify();
            }
            cx.stop_propagation();
            return;
        }
        if (!filtering && self.message_search.search.is_some())
            || !matches!(key, "up" | "down" | "tab" | "enter")
        {
            return;
        }
        let suggestions = self.message_search_suggestions(cx);
        if suggestions.is_empty() {
            return;
        }
        let selected = &suggestions[self.message_search.suggestion_index.min(suggestions.len() - 1)];
        if key == "enter" && self.message_search.suggestion_index == 0 {
            if !input.is_empty() && !self.message_search.filters_open && !partial_filter_prefix(input)
                && !(filter_prefix(input).is_some() && selected.complete && selected.value != RAW_SEARCH)
            {
                return;
            }
        }
        match key {
            "down" => {
                self.message_search.suggestion_index = (self.message_search.suggestion_index + 1).min(suggestions.len() - 1);
            }
            "up" => {
                self.message_search.suggestion_index = self.message_search.suggestion_index.saturating_sub(1);
            }
            "tab" | "enter" => {
                self.apply_search_suggestion(
                    selected.clone(),
                    window,
                    cx,
                );
            }
            _ => return,
        };
        cx.stop_propagation();
        cx.notify();
    }
}

fn stored_search_name(row: &serde_json::Value) -> Option<&str> {
    row["display_name"]
        .as_str()
        .filter(|name| !name.is_empty())
        .or_else(|| row["username"].as_str())
}

fn raw_suggestion(text: &str) -> Suggestion {
    Suggestion {
        title: format!("\"{}\"", text.trim()),
        hint: crate::i18n::tr("search.rawHint").to_owned(),
        icon: "icons/solar-magnifer-bold-duotone.svg",
        color: Theme::text_muted(),
        value: RAW_SEARCH.to_owned(),
        complete: true,
        avatar: None,
    }
}
