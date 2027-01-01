//! Shared DM/guild search, using the same filters and pagination as SearchPanel.tsx.
mod panel;
mod suggestions;
#[cfg(test)]
mod ui_tests;
use crate::{
    home::{Fetch, HomeView},
    input::{Cancel, Edited, Submit, TextInput},
    rest::search::*,
};
use gpui::{prelude::*, px, Context, Entity, ListAlignment, ListState, Window};
use std::collections::HashSet;

pub(crate) struct SearchState {
    pub search_open: bool,
    pub search_input: Entity<TextInput>,
    pub search: Option<Fetch<SearchResults>>,
    pub search_list: ListState,
    pub search_generation: u64,
    pub scope: Option<(Option<String>, String)>,
    pub loading: bool,
    pub loading_more: bool,
    error: Option<String>,
    filters_open: bool,
    submitted: bool,
    calendar_month: Option<(i32, u32)>,
    query_task: Option<gpui::Task<()>>,
    pub suggestion_index: usize,
    pub active_result: Option<usize>,
    selected_filters: Vec<suggestions::SelectedSearchFilter>,
    member_search: Option<(String, Option<Vec<crate::rest::guilds::GuildMemberListItem>>)>,
    member_search_task: Option<gpui::Task<()>>,
    raw_search: bool,
}

pub(crate) struct SearchResults {
    pub total_count: i64,
    pub messages: Vec<SearchResultItem>,
    pub next_offset: Option<usize>,
}

impl SearchResults {
    pub(crate) fn list_count(&self) -> usize {
        self.messages.len() + usize::from(self.next_offset.is_some())
    }

    pub fn from_page(page: SearchResponse) -> Self {
        let mut results = Self {
            total_count: 0,
            messages: Vec::new(),
            next_offset: Some(0),
        };
        results.append(page);
        results
    }

    fn append(&mut self, page: SearchResponse) {
        let received = page.messages.len();
        let offset = self.next_offset.unwrap_or_default() + received;
        self.total_count = page.total_count;
        self.next_offset = (received > 0 && offset < usize::try_from(page.total_count).unwrap_or_default())
            .then_some(offset);

        let mut seen: HashSet<_> = self.messages.iter().map(|row| row.message.id.clone()).collect();
        self.messages.extend(page.messages.into_iter().filter(|row| seen.insert(row.message.id.clone())));
    }
}

impl SearchState {
    pub fn new(cx: &mut Context<HomeView>) -> Self {
        let input = cx.new(|cx| TextInput::new(crate::i18n::tr("search.placeholder"), false, cx)
            .with_text_size(14.0).with_placeholder_alpha(0.55));
        cx.subscribe(&input, |this, _, _: &Submit, cx| this.run_search(cx))
            .detach();
        cx.subscribe(&input, |this, _, _: &Cancel, cx| this.close_search(cx))
            .detach();
        cx.subscribe(&input, |this, _, _: &Edited, cx| {
            this.message_search.loading = false;
            this.message_search.loading_more = false;
            this.message_search.error = None;
            this.message_search.search_generation = this.message_search.search_generation.wrapping_add(1);
            this.message_search.suggestion_index = 0;
            this.message_search.active_result = None;
            this.message_search.raw_search = false;
            this.message_search.filters_open = false;
            this.message_search.submitted = false;
            this.refresh_search_members(cx);
            this.schedule_message_search(cx);
            cx.notify();
        })
        .detach();
        Self {
            search_open: false,
            search_input: input,
            search: None,
            search_list: ListState::new(0, ListAlignment::Top, px(200.0)),
            search_generation: 0,
            scope: None,
            loading: false,
            loading_more: false,
            error: None,
            filters_open: false,
            submitted: false,
            calendar_month: None,
            query_task: None,
            suggestion_index: 0,
            active_result: None,
            selected_filters: Vec::new(),
            member_search: None,
            member_search_task: None,
            raw_search: false,
        }
    }

    pub(crate) fn has_selected_filters(&self) -> bool {
        !self.selected_filters.is_empty()
    }

    fn query_params(&self, text: &str) -> SearchParams {
        let mut params = if self.raw_search {
            SearchParams { content: (!text.is_empty()).then(|| text.to_owned()), ..Default::default() }
        } else {
            parse_query(text)
        };
        let selected = self.selected_filters.iter()
            .map(|filter| filter.value.as_str()).collect::<Vec<_>>().join(" ");
        let selected = parse_query(&selected);
        params.author_id = selected.author_id.or(params.author_id);
        params.mentions = selected.mentions.or(params.mentions);
        params.channel_id = selected.channel_id.or(params.channel_id);
        params.before = selected.before.or(params.before);
        params.after = selected.after.or(params.after);
        params.pinned = selected.pinned.or(params.pinned);
        params.from_bot = selected.from_bot.or(params.from_bot);
        params.has = selected.has.or(params.has);
        params
    }
}

/// Prefixes accept both the canonical and the translated labels used by React.
pub(super) fn parse_query(text: &str) -> SearchParams {
    let mut params = SearchParams::default();
    let mut content = Vec::new();
    // Preserve whitespace inside quoted filter values, without interpreting arbitrary escapes.
    let mut words = Vec::new();
    let mut word = String::new();
    let mut quote = false;
    for ch in text.chars() {
        if ch == '"' {
            quote = !quote;
        } else if ch.is_whitespace() && !quote {
            if !word.is_empty() {
                words.push(std::mem::take(&mut word));
            }
        } else {
            word.push(ch);
        }
    }
    if !word.is_empty() {
        words.push(word);
    }
    for word in words {
        let Some((key, value)) = word.split_once(':').filter(|(_, v)| !v.is_empty()) else {
            content.push(word);
            continue;
        };
        let key = key.to_lowercase();
        let is = |canonical: &str, locale: &'static str| {
            key == canonical || key == crate::i18n::tr(locale).trim_end_matches(':').to_lowercase()
        };
        if is("from", "search.prefixFrom") {
            params.author_id = Some(value.trim_start_matches('@').to_owned());
        } else if is("mentions", "search.prefixMentions") {
            params.mentions = Some(value.trim_start_matches('@').to_owned());
        } else if is("in", "search.prefixChannel") {
            params.channel_id = Some(value.trim_start_matches('#').to_owned());
        } else if is("before", "search.prefixBefore") {
            params.before = Some(value.to_owned());
        } else if is("after", "search.prefixAfter") {
            params.after = Some(value.to_owned());
        } else if is("pinned", "search.prefixPinned") {
            params.pinned = Some(value != "false");
        } else if is("bot", "search.prefixBot") {
            params.from_bot = Some(value != "false");
        } else if is("has", "search.prefixHas") {
            params.has = match value {
                "file" => Some(SearchParamsHas::File),
                "image" => Some(SearchParamsHas::Image),
                "video" => Some(SearchParamsHas::Video),
                "link" => Some(SearchParamsHas::Link),
                "embed" => Some(SearchParamsHas::Embed),
                _ => None,
            };
        } else {
            content.push(word);
        }
    }
    if !content.is_empty() {
        params.content = Some(content.join(" "));
    }
    params
}
impl HomeView {
    pub(crate) fn search_visible(&self) -> bool {
        self.message_search.search_open
            && self
                .open_scope()
                .zip(self.message_search.scope.as_ref())
                .is_some_and(|(open, scope)| {
                    if open.0.is_some() {
                        open.0 == scope.0
                    } else {
                        open == *scope
                    }
                })
    }
    pub(crate) fn toggle_search(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let scope = self.open_scope();
        if !same_search_scope(self.message_search.scope.as_ref(), scope.as_ref()) {
            self.message_search = SearchState::new(cx);
            self.message_search.scope = scope;
        }
        self.message_search.search_open = !self.message_search.search_open;
        if self.message_search.search_open {
            self.message_search.search_input.read(cx).focus(window);
        }
        cx.notify();
    }
    pub(crate) fn close_search(&mut self, cx: &mut Context<Self>) {
        self.message_search.search_open = false;
        self.message_search.active_result = None;
        self.message_search.query_task = None;
        cx.notify();
    }

    pub(crate) fn open_search_result(&mut self, channel: &str, message: &str, window: &mut Window, cx: &mut Context<Self>) {
        let Some((guild, _)) = self.message_search.scope.clone() else { return };
        let Some(Fetch::Ready(results)) = &self.message_search.search else { return };
        if !results.messages.iter().any(|hit| hit.message.channel_id == channel
            && hit.message.id == message && self.search_row_allowed(&hit.message)) {
            return;
        }
        self.close_search(cx);
        window.focus(&self.focus_handle);
        self.open_message_destination(guild, channel.to_owned(), Some(message.to_owned()), cx);
    }
    pub(crate) fn run_search(&mut self, cx: &mut Context<Self>) {
        self.message_search.query_task = None;
        self.message_search.filters_open = false;
        self.message_search.submitted = true;
        self.execute_message_search(false, cx);
    }

    fn schedule_message_search(&mut self, cx: &mut Context<Self>) {
        self.message_search.query_task = None;
        let input = self.message_search.search_input.read(cx).text().trim();
        if filter_prefix(input).is_some() || partial_filter_prefix(input) {
            return;
        }
        if input.is_empty() && !self.message_search.has_selected_filters() {
            self.run_search(cx);
            return;
        }
        self.message_search.query_task = Some(cx.spawn(async |this, cx| {
            cx.background_executor().timer(std::time::Duration::from_millis(400)).await;
            let _ = this.update(cx, |view, cx| {
                if view.search_visible() {
                    view.run_search(cx);
                }
            });
        }));
    }
    pub(crate) fn search_more(&mut self, cx: &mut Context<Self>) {
        self.execute_message_search(true, cx);
    }
    fn refresh_search_members(&mut self, cx: &mut Context<Self>) {
        self.message_search.member_search = None;
        self.message_search.member_search_task = None;
        let Some((Some(guild), _)) = self.open_scope() else { return };
        let text = self.message_search.search_input.read(cx).text();
        let Some((_, needle)) = member_filter(text) else { return };
        if needle.encode_utf16().count() < 3 { return; }
        let needle = needle.to_owned();
        self.message_search.member_search = Some((needle.clone(), None));
        let generation = self.realtime.generation;
        let request = self.message_search.search_generation;
        self.message_search.member_search_task = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(std::time::Duration::from_millis(300)).await;
            let _ = this.update(cx, |this, cx| {
                if this.realtime.generation != generation || this.message_search.search_generation != request
                    || this.open_scope().and_then(|(scope, _)| scope).as_ref() != Some(&guild) { return; }
                let query = needle.clone();
                this.run_in_background(
                    move |api| crate::rest::guilds::search_guild_members(&api, &guild, &query, None),
                    move |this, response, cx| {
                        if this.realtime.generation == generation && this.message_search.search_generation == request {
                            this.message_search.member_search = Some((needle, Some(response.unwrap_or_default())));
                            cx.notify();
                        }
                    }, cx,
                );
            });
        }));
    }
    fn execute_message_search(&mut self, more: bool, cx: &mut Context<Self>) {
        let Some(scope) = self.open_scope() else { return };
        let text = self.message_search.search_input.read(cx).text().trim().to_owned();
        let mut params = self.message_search.query_params(&text);
        let state = &mut self.message_search;
        if more && (state.loading || state.query_task.is_some()) {
            return;
        }
        if text.is_empty() && !state.has_selected_filters() {
            state.search = None;
            state.error = None;
            state.loading = false;
            state.loading_more = false;
            state.active_result = None;
            state.search_list.reset(0);
            state.search_generation = state.search_generation.wrapping_add(1);
            cx.notify();
            return;
        }
        let offset = if more {
            if let Some(Fetch::Ready(response)) = &state.search {
                let Some(offset) = response.next_offset else { return };
                offset
            } else {
                return;
            }
        } else {
            0
        };
        params.offset = Some(offset as i64);
        params.limit = Some(25);
        state.error = None;
        state.loading = true;
        state.loading_more = more;
        if !more {
            state.active_result = None;
            if !matches!(state.search, Some(Fetch::Ready(_))) {
                state.search = Some(Fetch::Loading);
            }
        }
        state.search_generation = state.search_generation.wrapping_add(1);
        state.scope = Some(scope.clone());
        let request = state.search_generation;
        let account = self.realtime.generation;
        let origin = scope.clone();
        self.run_in_background(
            move |api| {
                if let Some(guild) = &scope.0 {
                    search_guild_messages(&api, guild, &params)
                } else {
                    let dm = SearchDMMessagesParams {
                        content: params.content,
                        author_id: params.author_id,
                        mentions: params.mentions,
                        has: params.has,
                        pinned: params.pinned,
                        from_bot: params.from_bot,
                        before: params.before,
                        after: params.after,
                        limit: params.limit,
                        offset: params.offset,
                    };
                    search_dm_messages(&api, &scope.1, &dm)
                }
            },
            move |this, result, cx| {
                if this.realtime.generation != account
                    || !same_search_scope(this.open_scope().as_ref(), Some(&origin))
                    || this.message_search.search_generation != request
                {
                    return;
                }
                let state = &mut this.message_search;
                state.loading = false;
                state.loading_more = false;
                match result {
                    Ok(response) if more => {
                        if let Some(Fetch::Ready(previous)) = &mut state.search {
                            let old_count = previous.messages.len();
                            let old_list_count = previous.list_count();
                            previous.append(response);
                            state.search_list.splice(old_count..old_list_count, previous.list_count() - old_count);
                        }
                    }
                    Ok(response) => {
                        let response = SearchResults::from_page(response);
                        state.search_list.reset(response.list_count());
                        state.search = Some(Fetch::Ready(response));
                    }
                    Err(error) => {
                        let message = if error.message.trim().is_empty() {
                            crate::i18n::tr("search.error").to_owned()
                        } else {
                            error.message
                        };
                        if matches!(state.search, Some(Fetch::Ready(_))) {
                            state.error = Some(message);
                        } else {
                            state.search = Some(Fetch::Failed(message));
                        }
                    }
                }
                cx.notify();
            },
            cx,
        );
        cx.notify();
    }
}

const FILTER_PREFIXES: [(&str, &str); 8] = [
        ("from", "search.prefixFrom"), ("mentions", "search.prefixMentions"),
        ("in", "search.prefixChannel"), ("has", "search.prefixHas"),
        ("before", "search.prefixBefore"), ("after", "search.prefixAfter"),
        ("pinned", "search.prefixPinned"), ("bot", "search.prefixBot"),
];

fn active_filter(text: &str) -> Option<(&'static str, usize, &str)> {
    text.match_indices(':').rev().find_map(|(colon, _)| {
        let start = text[..colon].rfind(char::is_whitespace).map_or(0, |space| {
            space + text[space..].chars().next().map_or(0, char::len_utf8)
        });
        let prefix = text[start..colon].to_lowercase();
        FILTER_PREFIXES.iter().find_map(|&(key, label)| {
            (prefix == key || prefix == crate::i18n::tr(label).trim_end_matches(':').to_lowercase())
                .then(|| (key, start, text[colon + 1..].trim()))
        })
    })
}

fn filter_prefix(text: &str) -> Option<&'static str> {
    active_filter(text).map(|(key, _, _)| key)
}

fn partial_filter_prefix(text: &str) -> bool {
    let text = text.trim().to_lowercase();
    !text.is_empty() && FILTER_PREFIXES.iter().any(|&(key, label)| {
        key.starts_with(&text) || crate::i18n::tr(label).to_lowercase().starts_with(&text)
    })
}

fn member_filter(text: &str) -> Option<(&str, &str)> {
    active_filter(text).and_then(|(kind, _, query)| matches!(kind, "from" | "mentions").then_some((kind, query)))
}

fn same_search_scope(left: Option<&(Option<String>, String)>, right: Option<&(Option<String>, String)>) -> bool {
    match (left, right) {
        (Some((Some(left), _)), Some((Some(right), _))) => left == right,
        _ => left == right,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn response(ids: &[&str], total_count: i64) -> SearchResponse {
        SearchResponse {
            total_count,
            messages: ids
                .iter()
                .map(|&id| SearchResultItem {
                    message: SearchMessage { id: id.into(), ..Default::default() },
                    ..Default::default()
                })
                .collect(),
        }
    }

    #[test]
    fn search_page_keeps_order_and_does_not_move_the_scroll_anchor() {
        let mut results = SearchResults::from_page(response(&["1", "2", "3"], 8));
        let list = ListState::new(results.messages.len(), ListAlignment::Top, px(200.0));
        list.scroll_to(gpui::ListOffset { item_ix: 1, offset_in_item: px(10.0) });
        let old_count = results.messages.len();
        results.append(response(&["3", "4", "4", "5"], 8));
        list.splice(old_count..old_count, results.messages.len() - old_count);
        assert_eq!(
            results.messages.iter().map(|row| row.message.id.as_str()).collect::<Vec<_>>(),
            ["1", "2", "3", "4", "5"]
        );
        assert_eq!(results.total_count, 8);
        assert_eq!(results.next_offset, Some(7));
        assert_eq!(list.item_count(), 5);
        assert_eq!(list.logical_scroll_top().item_ix, 1);
        assert_eq!(list.logical_scroll_top().offset_in_item, px(10.0));

        results.append(response(&[], 8));
        assert_eq!(results.next_offset, None);
    }
}
