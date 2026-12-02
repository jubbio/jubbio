//! Shared DM/guild search, using the same filters and pagination as SearchPanel.tsx.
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
    pub search_pinned: bool,
    pub search_bot: bool,
    pub search_has: Option<SearchParamsHas>,
    pub scope: Option<(Option<String>, String)>,
    pub loading_more: bool,
    pub suggestion_index: usize,
    pub active_result: Option<usize>,
    member_search: Option<(String, Option<Vec<crate::rest::guilds::GuildMemberListItem>>)>,
    member_search_task: Option<gpui::Task<()>>,
    raw_search: bool,
}

pub(crate) struct SearchResults {
    pub total_count: i64,
    pub messages: Vec<SearchMessage>,
    pub next_offset: Option<usize>,
}

impl SearchResults {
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

        // Deduplicate IDs without retaining or cloning the page's surrounding message context.
        let new_rows: Vec<_> = {
            let mut seen: HashSet<_> = self.messages.iter().map(|message| message.id.as_str()).collect();
            page.messages.iter().map(|row| seen.insert(row.message.id.as_str())).collect()
        };
        self.messages.extend(
            page.messages.into_iter().zip(new_rows)
                .filter_map(|(row, new)| new.then_some(row.message)),
        );
    }
}

impl SearchState {
    pub fn new(cx: &mut Context<HomeView>) -> Self {
        let input = cx.new(|cx| TextInput::new(crate::i18n::tr("search.placeholder"), false, cx));
        cx.subscribe(&input, |this, _, _: &Submit, cx| this.run_search(cx))
            .detach();
        cx.subscribe(&input, |this, _, _: &Cancel, cx| this.close_search(cx))
            .detach();
        cx.subscribe(&input, |this, _, _: &Edited, cx| {
            this.message_search.search = None;
            this.message_search.search_list.reset(0);
            this.message_search.loading_more = false;
            this.message_search.search_generation = this.message_search.search_generation.wrapping_add(1);
            this.message_search.suggestion_index = 0;
            this.message_search.active_result = None;
            this.message_search.raw_search = false;
            this.refresh_search_members(cx);
            cx.notify();
        })
        .detach();
        Self {
            search_open: false,
            search_input: input,
            search: None,
            search_list: ListState::new(0, ListAlignment::Top, px(200.0)),
            search_generation: 0,
            search_pinned: false,
            search_bot: false,
            search_has: None,
            scope: None,
            loading_more: false,
            suggestion_index: 0,
            active_result: None,
            member_search: None,
            member_search_task: None,
            raw_search: false,
        }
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
        cx.notify();
    }

    pub(crate) fn open_search_result(&mut self, channel: &str, message: &str, window: &mut Window, cx: &mut Context<Self>) {
        let Some((guild, _)) = self.message_search.scope.clone() else { return };
        self.close_search(cx);
        window.focus(&self.focus_handle);
        self.open_message_destination(guild, channel.to_owned(), Some(message.to_owned()), cx);
    }
    pub(crate) fn run_search(&mut self, cx: &mut Context<Self>) {
        self.execute_message_search(false, cx);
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
        let mut params = if self.message_search.raw_search {
            SearchParams { content: Some(text.clone()), ..Default::default() }
        } else {
            parse_query(&text)
        };
        let state = &mut self.message_search;
        if more && state.loading_more {
            return;
        }
        if state.search_pinned {
            params.pinned = Some(true);
        }
        if state.search_bot {
            params.from_bot = Some(true);
        }
        if state.search_has.is_some() {
            params.has = state.search_has.clone();
        }
        if text.is_empty() && params.pinned.is_none() && params.from_bot.is_none() && params.has.is_none() {
            state.search = None;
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
        state.loading_more = more;
        if !more {
            state.search = Some(Fetch::Loading);
            state.active_result = None;
            state.search_list.reset(0);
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
                state.loading_more = false;
                match result {
                    Ok(response) if more => {
                        if let Some(Fetch::Ready(previous)) = &mut state.search {
                            let old_count = previous.messages.len();
                            previous.append(response);
                            let added = previous.messages.len() - old_count;
                            if added > 0 {
                                state.search_list.splice(old_count..old_count, added);
                            }
                        }
                    }
                    Ok(response) => {
                        let response = SearchResults::from_page(response);
                        state.search_list.reset(response.messages.len());
                        state.search = Some(Fetch::Ready(response));
                    }
                    Err(error) if !more => {
                        let message = if error.message.trim().is_empty() {
                            crate::i18n::tr("search.error").to_owned()
                        } else {
                            error.message
                        };
                        state.search = Some(Fetch::Failed(message));
                    }
                    Err(_) => {}
                }
                cx.notify();
            },
            cx,
        );
        cx.notify();
    }
    pub(crate) fn toggle_search_pinned(&mut self, cx: &mut Context<Self>) {
        self.message_search.search_pinned = !self.message_search.search_pinned;
        self.run_search(cx);
    }
    pub(crate) fn toggle_search_bot(&mut self, cx: &mut Context<Self>) {
        self.message_search.search_bot = !self.message_search.search_bot;
        self.run_search(cx);
    }
    pub(crate) fn set_search_has(&mut self, kind: SearchParamsHas, cx: &mut Context<Self>) {
        self.message_search.search_has = if self.message_search.search_has.as_ref() == Some(&kind) {
            None
        } else {
            Some(kind)
        };
        self.run_search(cx);
    }
}

fn member_filter(text: &str) -> Option<(&str, &str)> {
    let token = text.rsplit_once(' ').map_or(text, |(_, tail)| tail);
    let (prefix, value) = token.split_once(':')?;
    let matches = [("from", "search.prefixFrom"), ("mentions", "search.prefixMentions")].into_iter()
        .any(|(plain, key)| prefix.eq_ignore_ascii_case(plain)
            || prefix.eq_ignore_ascii_case(crate::i18n::tr(key).trim_end_matches(':')));
    matches.then_some((prefix, value.trim()))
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
            results.messages.iter().map(|message| message.id.as_str()).collect::<Vec<_>>(),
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
