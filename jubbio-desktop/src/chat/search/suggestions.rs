use super::*;
use crate::{
    theme::{alpha, tw, Theme},
    ui::icon,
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
}

const RAW_SEARCH: &str = "\u{0}raw-search";

impl HomeView {
    /// The open conversation is a DM between two people (a group keeps every filter).
    fn search_in_one_to_one_dm(&self) -> bool {
        self.server.is_none()
            && self.dm.as_ref().and_then(|state| self.data()?.dms.get(state.index)).is_some_and(|dm| !dm.is_group)
    }

    fn message_search_suggestions(&self, cx: &gpui::App) -> Vec<Suggestion> {
        let text = self.message_search.search_input.read(cx).text();
        let tail = text.rsplit_once(' ').map_or(text, |(_, tail)| tail);
        let filter = tail.split_once(':');
        let mut suggestions = Vec::new();
        if let Some((prefix, needle)) = filter {
            let is = |canonical: &str, key: &'static str| {
                prefix.eq_ignore_ascii_case(canonical)
                    || prefix.eq_ignore_ascii_case(crate::i18n::tr(key).trim_end_matches(':'))
            };
            let needle = needle.to_lowercase();
            if is("in", "search.prefixChannel") {
                if let Some((Some(guild), _)) = self.open_scope() {
                    let groups = self.channel_sync.list(&guild).map(Cow::Borrowed)
                        .or_else(|| self.known_channels(&guild).map(Cow::Owned));
                    if let Some(groups) = groups {
                        for row in groups.iter().flat_map(|group| &group.channels) {
                            if !row.name.to_lowercase().contains(&needle)
                                || row.effective_permissions.is_some_and(|mask| {
                                    !crate::permissions::has(mask, crate::permissions::VIEW_CHANNEL)
                                })
                            {
                                continue;
                            }
                            suggestions.push(Suggestion {
                                title: format!("#{}", row.name),
                                hint: String::new(),
                                icon: "icons/solar-hashtag-bold.svg",
                                color: tw::blue_400(),
                                value: format!("{prefix}:{}", row.id),
                                complete: true,
                            });
                            if suggestions.len() == 24 {
                                break;
                            }
                        }
                    }
                }
            } else if is("from", "search.prefixFrom") || is("mentions", "search.prefixMentions") {
                if self.open_scope().is_some_and(|(guild, _)| guild.is_some()) {
                    let (_, query) = member_filter(text).unwrap_or((prefix, ""));
                    let count = query.encode_utf16().count();
                    let result = self.message_search.member_search.as_ref().filter(|(term, _)| term == query);
                    if count < 3 || result.is_some_and(|(_, rows)| rows.is_none()) {
                        let title = if count < 3 {
                            crate::i18n::format("search.minChars", &[("count", "3")])
                        } else {
                            crate::i18n::tr("search.memberSearching").to_owned()
                        };
                        suggestions.push(Suggestion {
                            title, hint: String::new(), icon: "icons/solar-user-bold.svg",
                            color: Theme::text_muted(), value: String::new(), complete: false,
                        });
                    }
                    if let Some((_, Some(rows))) = result {
                        for user in rows.iter().take(24) {
                            suggestions.push(Suggestion {
                                title: user.display_name.clone().filter(|name| !name.is_empty()).unwrap_or_else(|| user.username.clone()),
                                hint: format!("@{}", user.username),
                                icon: "icons/solar-user-bold.svg", color: tw::green_400(),
                                value: format!("{prefix}:{}", user.user_id), complete: true,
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
                        matches_needle(name, username).then_some((Cow::Borrowed(id.as_str()), name, username))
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
                            users.push((Cow::Owned(id), name, &user.username));
                        }
                    }
                }
                users.sort_by(|a, b| a.1.cmp(b.1));
                for (id, name, username) in users.into_iter().take(24) {
                    suggestions.push(Suggestion {
                        title: name.to_owned(),
                        hint: format!("@{username}"),
                        icon: "icons/solar-user-bold.svg",
                        color: tw::green_400(),
                        value: format!("{prefix}:{id}"),
                        complete: true,
                    });
                }
            } else if is("has", "search.prefixHas") {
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
                            value: format!("{prefix}:{value}"),
                            complete: true,
                        });
                    }
                }
            } else if is("before", "search.prefixBefore") || is("after", "search.prefixAfter") {
                suggestions.push(Suggestion {
                    title: crate::i18n::tr("search.dateEnter").into(),
                    hint: crate::i18n::tr("search.dateExample").into(),
                    icon: "icons/solar-clock-circle-bold-duotone.svg",
                    color: tw::orange_400(),
                    value: format!("{prefix}:{}", chrono::Local::now().format("%Y-%m-%d")),
                    complete: true,
                });
            }
        } else {
            let needle = tail.to_lowercase();
            let one_to_one = self.search_in_one_to_one_dm();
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
                    "search.hintChannelSub", "icons/solar-hashtag-bold.svg",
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
                // two people only: who wrote it, who is mentioned and whether a bot wrote it need no filter
                if one_to_one && matches!(prefix, "from:" | "mentions:" | "bot:true") {
                    continue;
                }
                if needle.is_empty()
                    || crate::i18n::tr(title).to_lowercase().contains(&needle)
                    || prefix.contains(&needle)
                {
                    suggestions.push(Suggestion {
                        title: crate::i18n::tr(title).into(),
                        hint: crate::i18n::tr(hint).into(),
                        icon: path,
                        color,
                        value: prefix.into(),
                        complete,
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
        let start = text.rfind(' ').map_or(0, |i| i + 1);
        let tail = &text[start..];
        let replacing = tail.contains(':') || !tail.is_empty();
        let prefix = if replacing { &text[..start] } else { &text };
        input.update(cx, |input, cx| {
            input.set_text(
                &format!(
                    "{prefix}{}{}",
                    suggestion.value,
                    if suggestion.complete { " " } else { "" }
                ),
                cx,
            )
        });
        self.message_search.suggestion_index = 0;
        self.message_search.search_generation = self.message_search.search_generation.wrapping_add(1);
        self.refresh_search_members(cx);
        input.read(cx).focus(window);
        cx.notify();
    }
    pub(crate) fn search_suggestions(&self, cx: &mut Context<Self>) -> AnyElement {
        let suggestions = self.message_search_suggestions(cx);
        let mut list = div()
            .id("search-suggestions")
            .min_h_0()
            .max_h(px(440.0))
            .overflow_y_scroll()
            .flex()
            .flex_col()
            .px(px(6.0));
        let text = self.message_search.search_input.read(cx).text();
        let prefix = text.rsplit_once(' ').map_or(text, |(_, tail)| tail).split_once(':').map(|(prefix, _)| prefix);
        let header = if member_filter(text).is_some() {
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
                .px(px(8.0))
                .py(px(9.0))
                .text_size(px(10.0))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(Theme::text_muted())
                .child(crate::i18n::tr(header)),
        );
        for (index, suggestion) in suggestions.into_iter().enumerate() {
            let active = index == self.message_search.suggestion_index;
            let value = suggestion.clone();
            list = list.child(
                div()
                    .id(("search-suggestion", index))
                    .px(px(8.0))
                    .py(px(8.0))
                    .rounded(px(6.0))
                    .cursor_pointer()
                    .flex()
                    .items_center()
                    .gap(px(10.0))
                    .when(active, |d| d.bg(alpha(Theme::interactive_hover(), 0.6)))
                    .hover(|d| d.bg(Theme::interactive_hover()))
                    .child(icon(suggestion.icon, 20.0, suggestion.color))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .flex_col()
                            .gap(px(1.0))
                            .child(
                                div()
                                    .text_size(px(12.0))
                                    .line_height(px(16.0))
                                    .text_color(Theme::text_primary())
                                    .child(SharedString::from(suggestion.title)),
                            )
                            .child(
                                div()
                                    .text_size(px(10.0))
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
        if let Some(Fetch::Ready(results)) = self.message_search.search.as_ref() {
            if results.messages.is_empty() || !matches!(key, "up" | "down" | "enter") {
                return;
            }
            let active = self.message_search.active_result;
            if key == "enter" {
                let Some(message) = active.and_then(|index| results.messages.get(index)) else {
                    return;
                };
                let (channel, id) = (message.channel_id.clone(), message.id.clone());
                self.open_search_result(&channel, &id, window, cx);
            } else {
                let next = active.map_or(0, |index| {
                    if key == "up" { index.saturating_sub(1) } else { index + 1 }
                }).min(results.messages.len() - 1);
                self.message_search.active_result = Some(next);
                self.message_search.search_list.scroll_to_reveal_item(next);
                cx.notify();
            }
            cx.stop_propagation();
            return;
        }
        if self.message_search.search.is_some()
            || !matches!(key, "up" | "down" | "tab" | "enter")
            || (key == "enter" && self.message_search.suggestion_index == 0)
        {
            return;
        }
        let suggestions = self.message_search_suggestions(cx);
        if suggestions.is_empty() {
            return;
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
                    suggestions[self.message_search.suggestion_index.min(suggestions.len() - 1)].clone(),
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
    }
}
