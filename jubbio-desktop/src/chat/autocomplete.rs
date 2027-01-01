use crate::{home::{Fetch, HomeView}, i18n::tr, theme::{alpha, tw, Theme}, ui::icon};
use crate::rest::components::app::message::text_editor_utils::{
    types::MentionableUser, use_mention_autocomplete::list_mentionables,
};
use gpui::{div, point, prelude::*, px, AnyElement, Context, FontWeight, ScrollHandle, SharedString, Window};
use std::{cell::Cell, collections::HashSet, ops::Range, time::Duration};

#[derive(Default)]
pub(super) struct State {
    selected: usize,
    dismissed: Option<(String, usize)>,
    /// The list scrolls to the selected row after the keyboard moved it.
    scroll: ScrollHandle,
    scroll_to: Cell<bool>,
    member_search: Option<MemberSearch>,
}

struct MemberSearch {
    guild: String,
    query: String,
    generation: u64,
    users: Option<Vec<MentionableUser>>,
    _task: gpui::Task<()>,
}

/// One suggestion (React `MentionItem` / `EmojiResult` / `SlashCommand`): what the row shows and what is inserted.
#[derive(Default)]
struct Completion {
    /// Row label.
    text: String,
    /// Extra text the typed query is matched against.
    search: String,
    insert: String,
    command: Option<crate::rest::developer::SlashCommand>,
    group: Group,
    avatar: Option<String>,
    /// Muted text at the row's right (`@username`, "notify everyone" ...).
    detail: Option<String>,
    color: Option<u32>,
    image: Option<String>,
    icon: Option<&'static str>,
    /// Small tag next to an emoji ("GIF").
    badge: Option<&'static str>,
    /// Owning server of a custom emoji: (name, icon url).
    guild: Option<(String, Option<String>)>,
    /// A custom emoji of another server without Nexus.
    locked: bool,
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Default)]
enum Group {
    #[default]
    Users,
    Roles,
    Special,
    Channels,
    Emojis,
    Commands,
}

impl Group {
    fn label(self) -> &'static str {
        match self {
            Self::Users => tr("chat.users"),
            Self::Roles => tr("chat.roles"),
            Self::Special => tr("chat.specialMentions"),
            Self::Channels => tr("chat.channels"),
            Self::Emojis => tr("chat.emojis"),
            Self::Commands => tr("chat.commands"),
        }
    }
}

struct Suggestions {
    range: Range<usize>,
    entries: Vec<Completion>,
    empty: &'static str,
    loading_label: Option<&'static str>,
    query: String,
}

fn trigger(text: &str, caret: usize) -> Option<(Range<usize>, char, &str)> {
    let before = text.get(..caret)?;
    let start = before.char_indices().rev().find(|(_, c)| c.is_whitespace()).map_or(0, |(at, c)| at + c.len_utf8());
    let word = before.get(start..)?;
    let kind = word.chars().next()?;
    let query = word.get(1..)?;
    if !matches!(kind, '@' | '#' | ':' | '/')
        || kind == ':' && (query.chars().nth(1).is_none() || query.contains(':'))
        || kind == '/' && start != 0 {
        return None;
    }
    let end = text.get(caret..)?.char_indices().find(|(_, c)| c.is_whitespace()).map_or(text.len(), |(at, _)| caret + at);
    Some((start..end, kind, query))
}

fn mention_match_rank(name: &str, username: &str, query: &str) -> u8 {
    let name = name.to_lowercase();
    let username = username.to_lowercase();
    if name == query || username == query {
        0
    } else if name.starts_with(query) || username.starts_with(query) {
        1
    } else {
        2
    }
}

fn order_completions(entries: &mut Vec<Completion>, kind: char, query: &str, group_dm: bool) {
    if kind == '#' {
        // Match useChannelMentionAutocomplete: shortcuts first, then channels in server order.
        entries.truncate(15);
        return;
    }
    entries.sort_by_cached_key(|entry| {
        let rank = if kind == '@' && entry.group == Group::Users && !query.is_empty() {
            mention_match_rank(&entry.text, &entry.search, query)
        } else {
            0
        };
        (entry.group, rank, entry.text.to_lowercase())
    });
    // A group has a local roster. Keep every participant and the trailing @here choice reachable.
    if kind != '@' || !group_dm {
        entries.truncate(12);
    }
}

/// React's channel type icons in the mention list.
fn channel_icon(channel_type: &str) -> &'static str {
    match channel_type {
        "stage" | "announcement" => crate::server::channel_type_icon(channel_type),
        "voice" => "icons/solar-volume-loud-bold-duotone.svg",
        "forum" => "icons/solar-chat-round-bold-duotone.svg",
        "url" => crate::url_channel::ICON,
        "rules" => "icons/solar-shield-bold-duotone.svg",
        _ => "icons/lucide-hash.svg",
    }
}

#[cfg(test)]
mod tests {
    use super::{mention_match_rank, order_completions, trigger, Completion, Group};

    #[test]
    fn channel_mentions_keep_shortcuts_and_server_order_within_the_web_limit() {
        let mut entries: Vec<_> = ["Sunucu rehberi", "Kanal seçimi", "Katılım soruları"]
            .into_iter()
            .map(String::from)
            .chain((1..=16).rev().map(|n| format!("kanal-{n}")))
            .map(|text| Completion { text, group: Group::Channels, ..Default::default() })
            .collect();

        order_completions(&mut entries, '#', "", false);

        let labels: Vec<_> = entries.iter().map(|entry| entry.text.as_str()).collect();
        assert_eq!(labels.len(), 15);
        assert_eq!(&labels[..4], &["Sunucu rehberi", "Kanal seçimi", "Katılım soruları", "kanal-16"]);
        assert_eq!(labels[14], "kanal-5");
    }

    #[test]
    fn completion_keeps_text_after_the_active_token() {
        let text = "selam @çağrı bugün";
        let caret = "selam @ça".len();
        let (range, kind, query) = trigger(text, caret).unwrap();
        assert_eq!(&text[range], "@çağrı");
        assert_eq!((kind, query), ('@', "ça"));
    }

    #[test]
    fn emoji_completion_requires_two_characters_after_the_colon() {
        assert!(trigger(":", 1).is_none());
        assert!(trigger(":D", 2).is_none());
        assert!(trigger(":ç", ":ç".len()).is_none());
        assert_eq!(trigger(":sm", 3), Some((0..3, ':', "sm")));
    }

    #[test]
    fn commands_start_at_the_beginning_and_completed_shortcodes_stay_closed() {
        assert_eq!(trigger("/ping", 5), Some((0..5, '/', "ping")));
        assert!(trigger("a /ping", 7).is_none());
        assert!(trigger(":smile:", 7).is_none());
    }

    #[test]
    fn user_mention_prefixes_rank_above_substring_matches() {
        assert_eq!(mention_match_rank("Yu Narukami", "narukami", "yu"), 1);
        assert_eq!(mention_match_rank("Narukami", "yu", "yu"), 0);
        assert_eq!(mention_match_rank("ValentinoLovers", "ryuyilmaz5144", "yu"), 2);
    }

    #[gpui::test]
    fn role_completion_shows_the_guild_role_name_and_preserves_the_wire_token(cx: &mut gpui::TestAppContext) {
        use crate::home::HomeView;
        use serde_json::json;

        cx.update(|cx| {
            jubbio_ui::init(cx);
            crate::input::bind_keys(cx);
        });
        let (view, cx) = cx.add_window_view(|_, cx| {
            let mut view = HomeView::create(cx, false);
            view.bench_start("chat-history".into(), cx);
            view.bench = None;
            view
        });
        cx.update(|window, cx| view.update(cx, |view, cx| {
            let guild = view.open_scope().unwrap().0.unwrap();
            view.guild_rows.insert(guild.clone(), json!({
                "guild_roles": [
                    {"id": "548015323215831040", "name": "Geliştirici Ekibi", "mentionable": true},
                    {"id": 42, "name": "Moderatör"}
                ],
                "roles": ["548015323215831040"]
            }));
            view.composer.update(cx, |input, cx| input.set_text("@geli", cx));
            view.choose_composer_completion(0, window, cx);
            let text = view.composer.read(cx).text();
            assert_eq!(text, "<@&548015323215831040> ");
            assert_eq!(view.composer_mention_labels(text)["<@&548015323215831040>"], "@Geliştirici Ekibi");

            view.stores.guild_roles.entry(guild).or_default().insert("77".into(), json!({"name": "Destek"}));
            let labels = view.composer_mention_labels("<@&42> <@&77> <@&404>");
            assert_eq!(labels["<@&42>"], "@Moderatör");
            assert_eq!(labels["<@&77>"], "@Destek");
            assert!(!labels.contains_key("<@&404>"));
        }));
    }

    #[gpui::test]
    fn clicking_an_author_keeps_their_name_even_without_a_cached_member(cx: &mut gpui::TestAppContext) {
        use crate::home::HomeView;

        cx.update(|cx| {
            jubbio_ui::init(cx);
            crate::input::bind_keys(cx);
        });
        let (view, cx) = cx.add_window_view(|_, cx| {
            let mut view = HomeView::create(cx, false);
            view.bench_start("chat-history".into(), cx);
            view.bench = None;
            view
        });
        cx.update(|window, cx| view.update(cx, |view, cx| {
            assert!(view.mention_user_name(35174, false).is_none());
            view.insert_composer_mention(35174, "senpai", window, cx);
            let text = view.composer.read(cx).text();
            assert_eq!(text, "<@35174> ");
            assert_eq!(view.composer_mention_labels(text).get("<@35174>").map(String::as_str), Some("@senpai"));
        }));
    }
}

impl HomeView {
    pub(crate) fn reset_composer_autocomplete(&mut self) {
        self.message_ui.autocomplete = State::default();
    }

    fn active_composer_completion<'a>(&'a self, cx: &'a Context<Self>) -> Option<(Range<usize>, char, &'a str)> {
        let input = self.composer.read(cx);
        let text = input.text();
        let caret = input.cursor_offset();
        if self.message_ui.autocomplete.dismissed.as_ref().is_some_and(|(old, at)| old == text && *at == caret) {
            return None;
        }
        trigger(text, caret)
    }

    fn refresh_composer_member_search(&mut self, cx: &mut Context<Self>) {
        let Some((_, '@', query)) = self.active_composer_completion(cx).filter(|(_, _, query)| !query.is_empty()) else {
            self.message_ui.autocomplete.member_search = None;
            return;
        };
        let Some((Some(guild), _)) = self.open_scope() else {
            self.message_ui.autocomplete.member_search = None;
            return;
        };
        let generation = self.realtime.generation;
        if self.message_ui.autocomplete.member_search.as_ref().is_some_and(|search| {
            search.guild == guild && search.query == query && search.generation == generation
        }) {
            return;
        }
        let Some(session) = self.data().map(|data| data.session.clone()) else { return };
        let query = query.to_owned();
        let request_guild = guild.clone();
        let request_query = query.clone();
        let pane = self.open_scope().map(|(_, channel)| channel);
        let task = cx.spawn(async move |this, cx| {
            cx.background_executor().timer(Duration::from_millis(180)).await;
            let users = cx.background_spawn(async move {
                crate::app_api::AppApi::for_session(session, 0)
                    .and_then(|api| list_mentionables(&api, &request_guild, &request_query))
                    .map(|response| response.users)
                    .unwrap_or_default()
            }).await;
            let _ = this.update(cx, |this, cx| this.in_pane(pane.as_deref(), |this| {
                if this.realtime.generation != generation { return; }
                let state = &mut this.message_ui.autocomplete;
                if let Some(search) = state.member_search.as_mut() {
                    search.users = Some(users);
                    state.selected = 0;
                    cx.notify();
                }
            }));
        });
        let state = &mut self.message_ui.autocomplete;
        state.selected = 0;
        state.member_search = Some(MemberSearch { guild, query, generation, users: None, _task: task });
    }

    fn composer_suggestions(&self, cx: &Context<Self>) -> Option<Suggestions> {
        let (range, kind, raw_query) = self.active_composer_completion(cx)?;
        let (guild, channel) = self.open_scope()?;
        let group = self.dm.as_ref().and_then(|dm| dm.group_members.as_ref())
            .filter(|group| guild.is_none() && group.channel == channel);
        let query = raw_query.to_lowercase();
        if kind == '/' {
            let (loading, commands) = self.composer_commands(&query)?;
            let entries = commands.into_iter().map(|command| {
                Completion {
                    text: command.name.clone(),
                    command: Some(command),
                    group: Group::Commands,
                    ..Default::default()
                }
            }).collect();
            return Some(Suggestions {
                range, entries, loading_label: loading.then(|| tr("chat.loadingCommands")), query,
                empty: tr("chat.noCommandsFound"),
            });
        }
        let user = |id: i64, name: &str, username: &str, avatar: Option<String>| Completion {
            text: name.to_owned(),
            search: username.to_owned(),
            insert: format!("<@{id}>"),
            group: Group::Users,
            avatar,
            detail: (!username.is_empty()).then(|| format!("@{username}")),
            ..Default::default()
        };
        let member_search = self.message_ui.autocomplete.member_search.as_ref().filter(|search| {
            kind == '@' && guild.as_ref() == Some(&search.guild) && search.query == raw_query
                && search.generation == self.realtime.generation
        });
        let mut entries: Vec<Completion> = member_search
            .and_then(|search| search.users.as_ref())
            .into_iter().flatten()
            .filter_map(|member| {
                let username = member.username.as_deref().unwrap_or_default();
                let name = member.display_name.as_deref().filter(|name| !name.is_empty()).unwrap_or(username);
                let cached = self.mention_user_name(member.id,false).filter(|s|s!=username&&!s.trim().is_empty());
                let name = cached.as_deref().unwrap_or(name);
                (member.id > 0 && !name.is_empty()).then(|| user(member.id, name, username, member.avatar_url.clone()))
            })
            .collect();
        let mut seen: HashSet<_> = entries.iter().map(|entry| entry.insert.clone()).collect();
        let local_query = (kind == '@' && group.is_some()).then(|| super::conversation_tools::group_search_key(&query));
        let mut add = |entry: Completion| {
            let found = if let Some(local) = local_query.as_ref() {
                if entry.group == Group::Special {
                    entry.search.starts_with(&query)
                } else {
                    super::conversation_tools::group_search_key(&entry.text).contains(local)
                        || super::conversation_tools::group_search_key(&entry.search).contains(local)
                }
            } else {
                entry.text.to_lowercase().contains(&query) || entry.search.to_lowercase().contains(&query)
            };
            // Locked emojis have no insert text, so de-duplication must not merge them.
            if !entry.text.is_empty() && found
                && (entry.insert.is_empty() || seen.insert(entry.insert.clone()))
            {
                entries.push(entry);
            }
        };
        let empty = match kind {
            '@' => {
                if let Some(group) = group {
                    let me = self.data()?.me.id;
                    for member in &group.users {
                        if member.user_id <= 0 || member.user_id == me { continue; }
                        let name = if member.display_name.trim().is_empty() { &member.username } else { &member.display_name };
                        add(user(member.user_id, name, &member.username, member.avatar_url.clone()));
                    }
                    add(Completion { text: "@here".into(), search: "here".into(), insert: "@here".into(), group: Group::Special,
                        detail: Some(tr("groupAccess.mention").to_owned()), ..Default::default() });
                } else if let Some(Fetch::Ready(members)) = self.server.as_ref().map(|state| &state.members) {
                    for line in members {
                        if let crate::server::Line::Member(member) = line {
                            if member.user_id > 0 {
                                add(user(member.user_id, &member.name, &member.username, member.avatar.clone()));
                            }
                        }
                    }
                } else if let Some(dm) = self.dm.as_ref().and_then(|state| self.data()?.dms.get(state.index)) {
                    for member in dm.participant.iter().chain(dm.participants.iter()) {
                        let name = if member.display_name.is_empty() { &member.username } else { &member.display_name };
                        add(user(member.user_id, name, &member.username, member.avatar_url.clone()));
                    }
                }
                if let Some(guild) = guild.as_deref() {
                    let global = self.message_channel_permission(524288);
                    {
                        for (id, role) in self.guild_role_rows(guild) {
                            let default = id == guild || role["position"].as_i64() == Some(0);
                            if global || !default && role["mentionable"] == true {
                                if let Some(name) = role["name"].as_str() {
                                    add(Completion {
                                        text: format!("@{name}"),
                                        search: name.to_owned(),
                                        insert: format!("<@&{id}>"),
                                        group: Group::Roles,
                                        color: role["color"].as_u64().filter(|color| *color != 0).map(|color| color as u32),
                                        detail: default.then(|| tr("chat.notifyAll").to_owned()),
                                        ..Default::default()
                                    });
                                }
                            }
                        }
                    }
                    if global {
                        add(Completion { text: "@here".into(), search: "here".into(), insert: "@here".into(), group: Group::Special,
                            detail: Some(tr("chat.notifyChannel").to_owned()), ..Default::default() });
                    }
                }
                tr("common.noResults")
            }
            '#' => {
                let guild = guild.as_deref()?;
                for (id,key) in self.special_destinations(guild) {
                    add(Completion {
                        text: tr(key).to_owned(), search: id.to_owned(), insert: format!("<#{id}>"),
                        group: Group::Channels, icon: Some("icons/solar-book-bookmark-bold-duotone.svg"),
                        ..Default::default()
                    });
                }
                for channel in self.known_channels(guild).into_iter().flatten().flat_map(|group| group.channels) {
                    if super::message_tools::channel_mentionable(&channel.channel_type)
                        && super::message_policy::channel_has_permission(channel.effective_permissions, super::message_policy::VIEW_CHANNEL)
                    {
                        add(Completion {
                            text: channel.name.clone(),
                            search: if channel.channel_type=="rules" { format!("rules {}", tr("messageTools.rules")) } else {channel.name.clone()},
                            insert: format!("<#{}>", channel.id),
                            group: Group::Channels,
                            icon: Some(channel_icon(&channel.channel_type)),
                            ..Default::default()
                        });
                    }
                }
                tr("chat.forwardNoChannels")
            }
            ':' => {
                let nexus = self.has_nexus();
                let external = guild.is_none() || self.message_channel_permission(crate::permissions::USE_EXTERNAL_EMOJIS);
                let guilds = self.data().map(|data| data.guilds.clone()).unwrap_or_default();
                for (owner, emojis) in &self.stores.guild_emojis {
                    if !external && guild.as_ref() != Some(owner) {continue;}
                    let locked = !nexus && guild.as_ref() != Some(owner);
                    let owner_guild = guilds.iter().find(|row| &row.id == owner).map(|row| (row.name.clone(), row.avatar_url.clone()));
                    for (id, emoji) in emojis {
                        if emoji["available"] == false { continue; }
                        let Some(name) = emoji["name"].as_str() else { continue };
                        let animated = emoji["animated"] == true;
                        let marker = if animated { "a" } else { "" };
                        add(Completion {
                            text: format!(":{name}:"),
                            search: name.to_owned(),
                            insert: if locked { String::new() } else { format!("<{marker}:{name}:{id}>") },
                            group: Group::Emojis,
                            image: emoji["image_url"].as_str().filter(|url| !url.is_empty()).map(str::to_owned),
                            badge: (animated && !locked).then_some("GIF"),
                            guild: owner_guild.clone(),
                            locked,
                            ..Default::default()
                        });
                    }
                }
                for (name, native) in super::emoji::complete_names(&query) {
                    add(Completion {
                        text: format!(":{name}:"),
                        search: name.to_owned(),
                        insert: native.to_owned(),
                        group: Group::Emojis,
                        image: Some(super::emoji::twemoji_url(native)),
                        ..Default::default()
                    });
                }
                tr("chat.emojiNotFound")
            }
            _ => return None,
        };
        order_completions(&mut entries, kind, &query, group.is_some());
        let loading_label = member_search.is_some_and(|search| search.users.is_none()).then(|| tr("chat.loadingSuggestions"));
        Some(Suggestions { range, entries, empty, loading_label, query })
    }

    fn choose_composer_completion(&mut self, index: usize, window: &mut Window, cx: &mut Context<Self>) {
        let Some(suggestions) = self.composer_suggestions(cx) else { return };
        let Some(choice) = suggestions.entries.get(index) else { return };
        if let Some(command) = &choice.command {
            self.choose_composer_command(command.clone(), window, cx);
            return;
        }
        if choice.locked {
            // React: a locked emoji opens the Nexus modal instead of inserting.
            self.open_nexus(cx);
            return;
        }
        let insert = format!("{} ", choice.insert);
        if choice.group == Group::Users {
            self.remember_composer_mention_name(&choice.insert, &choice.text);
        }
        if choice.insert == "@here" { self.message_ui.composer_mention_here = true; }
        self.composer.update(cx, |input, cx| input.replace_completion(suggestions.range, &insert, cx));
        self.composer.read(cx).focus(window);
        self.reset_composer_autocomplete();
        cx.notify();
    }

    /// READY can carry both `guild_roles` definitions and the current member's role IDs in `roles`.
    fn guild_role_definitions(&self, guild: &str) -> Option<&[serde_json::Value]> {
        let row = self.guild_rows.get(guild)?;
        row["guild_roles"].as_array().or_else(|| row["roles"].as_array()).map(Vec::as_slice)
    }

    pub(crate) fn guild_role_rows(&self, guild: &str) -> Vec<(String, serde_json::Value)> {
        if let Some(rows) = self.guild_role_definitions(guild) {
            return rows.iter().filter_map(|role| Some((crate::wire::id(&role["id"])?, role.clone()))).collect();
        }
        self.stores.guild_roles.get(guild).into_iter().flatten().map(|(id, role)| (id.clone(), role.clone())).collect()
    }

    /// Resolve against the same roles as autocomplete without cloning the whole list on each render.
    pub(super) fn composer_role_name(&self, guild: &str, id: &str) -> Option<&str> {
        self.guild_role_definitions(guild).unwrap_or_default().iter()
            .find(|role| match role["id"].as_str() {
                Some(role_id) => role_id == id,
                None => crate::wire::id(&role["id"]).as_deref() == Some(id),
            })
            .and_then(|role| role["name"].as_str())
            .or_else(|| self.stores.guild_roles.get(guild)?.get(id)?["name"].as_str())
    }

    /// React `insertMention` (the message author name was clicked): `<@id> ` at the caret, composer focused.
    pub(super) fn insert_composer_mention(&mut self, user_id: i64, name: &str, window: &mut Window, cx: &mut Context<Self>) {
        if self.composer_is_restricted() || self.message_ui.read_only || self.open_scope().is_none() { return; }
        let token = format!("<@{user_id}>");
        self.remember_composer_mention_name(&token, name);
        self.composer.update(cx, |input, cx| input.insert_text(&format!("{token} "), cx));
        self.composer.read(cx).focus(window);
        cx.notify();
    }

    fn remember_composer_mention_name(&mut self, token: &str, name: &str) {
        if name.is_empty() { return; }
        if let Some((guild, channel)) = self.open_scope() {
            self.message_ui.composer_mention_names.entry(guild.unwrap_or(channel)).or_default()
                .insert(token.to_owned(), name.to_owned());
        }
    }

    /// Up / Down / Enter / Tab / Escape while the suggestion list is open. Called from the window's keystroke
    /// interceptor: key bindings run before key listeners, so only an interceptor sees Enter before the
    /// input's own Enter action sends the message. Returns whether the key was used.
    pub(crate) fn composer_autocomplete_key(&mut self, keystroke: &gpui::Keystroke, window: &mut Window, cx: &mut Context<Self>) -> bool {
        if self.command_suggestion_key(keystroke, window, cx) { return true; }
        if !matches!(keystroke.key.as_str(), "up" | "down" | "enter" | "tab" | "escape")
            || !gpui::Focusable::focus_handle(self.composer.read(cx), cx).is_focused(window)
        {
            return false;
        }
        let Some(suggestions) = self.composer_suggestions(cx) else { return self.edit_last_authored(keystroke,window,cx) };
        let count = suggestions.entries.len();
        let state = &mut self.message_ui.autocomplete;
        match keystroke.key.as_str() {
            "up" if count > 0 => { state.selected = (state.selected + count - 1) % count; state.scroll_to.set(true); }
            "down" if count > 0 => { state.selected = (state.selected + 1) % count; state.scroll_to.set(true); }
            "enter" | "tab" if count > 0 && !keystroke.modifiers.shift => {
                let selected = state.selected.min(count - 1);
                self.choose_composer_completion(selected, window, cx);
            }
            "escape" => {
                let input = self.composer.read(cx);
                state.dismissed = Some((input.text().to_owned(), input.cursor_offset()));
            }
            _ => return false,
        }
        cx.notify();
        true
    }

    pub(super) fn composer_autocomplete_layer(&mut self, cx: &mut Context<Self>) -> Option<AnyElement> {
        self.refresh_composer_member_search(cx);
        let suggestions = self.composer_suggestions(cx)?;
        let state = &self.message_ui.autocomplete;
        let selected = state.selected.min(suggestions.entries.len().saturating_sub(1));
        let query = suggestions.query.clone();
        let mut images = crate::media::Images;
        let mut rows: Vec<AnyElement> = Vec::new();
        let mut selected_child = 0usize;

        let section = |label: &str, query: &str, first: bool| {
            div().px(px(12.0)).py(px(6.0)).when(!first, |row| row.mt(px(2.0))).flex().items_center().gap(px(6.0))
                .text_size(px(12.0)).line_height(px(16.0)).text_color(Theme::text_muted())
                .child(SharedString::from(label.to_owned()))
                .when(!query.is_empty(), |row| row.child("·").child(SharedString::from(format!("\"{query}\""))))
                .into_any_element()
        };

        if suggestions.entries.is_empty() {
            let body = if let Some(label) = suggestions.loading_label {
                div().flex().flex_col().items_center().gap(px(8.0)).px(px(16.0)).py(px(20.0))
                    .text_size(px(14.0)).text_color(Theme::text_muted())
                    .child(crate::ui::spinner("composer-completion-spinner", 16.0, Theme::text_muted()))
                    .child(label)
            } else {
                div().flex().flex_col().items_center().justify_center().gap(px(8.0)).py(px(24.0))
                    .text_size(px(14.0)).text_color(Theme::text_muted())
                    .child(icon("icons/solar-ghost-bold-duotone.svg", 40.0, alpha(Theme::text_muted(), 0.4)))
                    .child(suggestions.empty)
            };
            rows.push(body.into_any_element());
        } else {
            let mut group = None;
            let mut previous_bot = None;
            // Keep the header and rows as direct scroll children so scroll_to_item
            // can reveal a single command even when its bot fills several screens.
            let bot_surface = alpha(Theme::surface_overlay(), 0.65);
            // Resolve the tint once so the stem and rounded elbow cannot add opacity at the fork.
            let branch = Theme::surface_raised().blend(bot_surface).blend(alpha(Theme::text_tertiary(), 0.45));
            for (index, entry) in suggestions.entries.iter().enumerate() {
                if let Some(command) = &entry.command {
                    let bot = command.application_id.as_str();
                    if bot != super::slash::BUILTIN && previous_bot != Some(bot) {
                        previous_bot = Some(bot);
                        let label = command.bot_name.as_deref().map(str::trim).filter(|name| !name.is_empty())
                            .map(str::to_owned).unwrap_or_else(|| format!("Bot {bot}"));
                        let avatar = command.bot_avatar_url.as_deref().map(str::trim).filter(|url| !url.is_empty())
                            .and_then(|url| images.get(url, 18, cx));
                        rows.push(div().debug_selector(|| format!("composer-bot-{bot}"))
                            .when(index > 0, |header| header.mt(px(6.0)))
                            .relative().flex_none().rounded_t(px(8.0)).bg(bot_surface)
                            .flex().items_center().gap(px(6.0)).h(px(28.0)).px(px(10.0))
                            .child(div().absolute().left(px(19.0)).bottom_0().w(px(1.0)).h(px(4.0)).bg(branch))
                            .when(avatar.is_none(), |header| header.child(
                                div().flex_none().size(px(18.0)).rounded_full().bg(Theme::interactive_active())
                                    .flex().items_center().justify_center().text_size(px(11.0))
                                    .text_color(Theme::text_secondary()).child(label.chars().next().unwrap_or('/').to_string())))
                            .when_some(avatar, |header, image| header.child(
                                crate::media::picture(image, format!("composer-bot-avatar-{bot}"))
                                    .size(px(18.0)).flex_none().object_fit(gpui::ObjectFit::Cover).rounded_full()))
                            .child(div().min_w_0().truncate().text_size(px(12.0)).line_height(px(16.0))
                                .font(crate::theme::inter(FontWeight::SEMIBOLD)).text_color(Theme::text_secondary())
                                .child(SharedString::from(label)))
                            .into_any_element());
                    }
                } else if group != Some(entry.group) {
                    group = Some(entry.group);
                    rows.push(section(entry.group.label(), &query, rows.is_empty()));
                }
                let is_selected = index == selected;
                if is_selected { selected_child = rows.len(); }
                let ink = if is_selected && !entry.locked { Theme::accent_primary_text() } else { Theme::text_secondary() };
                let detail_ink = if is_selected { alpha(Theme::accent_primary_text(), 0.6) } else { Theme::text_muted() };
                let row = div().id(("composer-completion", index)).w_full().cursor_pointer()
                    .flex().items_center().justify_between().gap(px(10.0))
                    .on_mouse_down(gpui::MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .on_click(cx.listener(move |this, _, window, cx| this.choose_composer_completion(index, window, cx)));
                if let Some(command) = &entry.command {
                    let parameters = command.options.as_ref().map_or(0, Vec::len);
                    let picture = command.icon_url.as_deref().map(str::trim).filter(|url| !url.is_empty())
                        .and_then(|url| images.get_fit(url, 18, cx));
                    let has_description = !command.description.trim().is_empty();
                    let name = div().flex().items_center().gap(px(6.0)).flex_none().min_w_0()
                        .max_w(gpui::relative(if has_description { 0.65 } else { 1.0 }))
                        .when_some(picture, |line, picture| line.child(
                            crate::media::picture(picture, format!("completion-command-{index}"))
                                .flex_none().size(px(18.0)).rounded(px(5.0)).object_fit(gpui::ObjectFit::Contain)))
                        .child(div().debug_selector(|| format!("composer-command-name-{index}"))
                            .min_w_0().truncate().text_size(px(13.0)).line_height(px(16.0))
                            .font(crate::theme::inter(FontWeight::SEMIBOLD))
                            .text_color(if is_selected { Theme::text_primary() } else { Theme::text_secondary() })
                            .child(SharedString::from(format!("/{}", command.name))))
                        .when(parameters > 0, |line| line.child(
                            div().flex_none().px(px(4.0)).py(px(1.0)).rounded(px(4.0)).bg(alpha(Theme::surface_inset(), 0.5))
                                .text_size(px(10.0)).line_height(px(12.0)).text_color(Theme::text_tertiary())
                                .child(SharedString::from(format!("{parameters} {}", tr("chat.parameters"))))));
                    let row = row.debug_selector(|| format!("composer-command-{index}"))
                        .h(px(28.0)).rounded(px(6.0)).pl(px(32.0)).pr(px(8.0)).gap(px(8.0))
                        .when(is_selected, |row| row.bg(Theme::interactive_active()))
                        .when(!is_selected, |row| row.hover(|style| style.bg(alpha(Theme::interactive_active(), 0.5))))
                        .child(name)
                        .when(has_description, |row| row.child(
                            div().debug_selector(|| format!("composer-command-description-{index}"))
                                .flex_1().min_w_0().truncate().text_right().text_size(px(11.0)).line_height(px(16.0))
                                .text_color(if is_selected { Theme::text_secondary() } else { Theme::text_tertiary() })
                                .child(SharedString::from(command.description.clone()))));
                    if command.application_id == super::slash::BUILTIN {
                        rows.push(row.flex_none().px(px(12.0)).into_any_element());
                        continue;
                    }
                    let last = suggestions.entries.get(index + 1).and_then(|next| next.command.as_ref())
                        .is_none_or(|next| next.application_id != command.application_id);
                    // The avatar centre is 19px from the group edge, including 4px of row inset.
                    let row = row.relative()
                        .when(!last, |r| r.child(div().absolute().left(px(15.0)).top(px(7.0))
                            .bottom_0().w(px(1.0)).bg(branch)))
                        .child(div().debug_selector(|| format!("command-branch-{index}"))
                            .absolute().left(px(15.0)).top_0().w(px(12.0)).h(px(15.0))
                            .rounded_bl(px(8.0)).border_l_1().border_b_1().border_color(branch));
                    rows.push(div().flex_none().px(px(4.0)).bg(bot_surface)
                        .when(last, |group| group.pb(px(4.0)).rounded_b(px(8.0)))
                        .child(row).into_any_element());
                    continue;
                }
                let row = {
                    let left: AnyElement = match entry.group {
                        Group::Users => {
                            let face = match entry.avatar.as_deref().and_then(|url| images.get(url, 24, cx)) {
                                Some(picture) => crate::media::picture(picture, format!("completion-avatar-{index}"))
                                    .size(px(24.0)).flex_none().object_fit(gpui::ObjectFit::Cover).rounded_full().into_any_element(),
                                None => div().size(px(24.0)).flex_none().rounded_full().bg(Theme::surface_inset())
                                    .flex().items_center().justify_center().text_size(px(10.0))
                                    .font(crate::theme::inter(FontWeight::MEDIUM)).text_color(Theme::text_primary())
                                    .child(SharedString::from(entry.search.chars().next().map(|c| c.to_uppercase().to_string()).unwrap_or_default()))
                                    .into_any_element(),
                            };
                            div().flex().items_center().gap(px(10.0)).min_w_0().child(face)
                                .child(div().truncate().text_size(px(14.0)).text_color(ink).child(SharedString::from(entry.text.clone())))
                                .into_any_element()
                        }
                        Group::Roles | Group::Special => {
                            let color = entry.color.map(|c| gpui::rgb(c));
                            div().flex().items_center().gap(px(10.0)).min_w_0()
                                .child(div().size(px(12.0)).flex_none().rounded_full().bg(color.unwrap_or_else(Theme::surface_inset)))
                                .child(div().truncate().text_size(px(14.0)).text_color(color.unwrap_or(ink))
                                    .child(SharedString::from(entry.text.clone())))
                                .into_any_element()
                        }
                        Group::Channels => div().flex().items_center().gap(px(10.0)).min_w_0()
                            .child(icon(entry.icon.unwrap_or("icons/lucide-hash.svg"), 16.0,
                                if is_selected { Theme::accent_primary_text() } else { Theme::text_muted() }))
                            .child(div().truncate().text_size(px(14.0)).text_color(ink).child(SharedString::from(entry.text.clone())))
                            .into_any_element(),
                        _ => {
                            let picture = entry.image.as_deref().and_then(|url| images.get(url, 20, cx));
                            let face = match picture {
                                Some(picture) => crate::media::picture(picture, format!("completion-emoji-{index}"))
                                    .size(px(20.0)).flex_none().object_fit(gpui::ObjectFit::Contain)
                                    .when(entry.locked, |image| image.opacity(0.4)).into_any_element(),
                                None => div().size(px(20.0)).flex_none().into_any_element(),
                            };
                            div().flex().items_center().gap(px(10.0)).min_w_0().child(face)
                                .child(div().flex_1().truncate().text_size(px(14.0)).font_family("Consolas")
                                    .text_color(ink).when(entry.locked, |text| text.opacity(0.5))
                                    .child(SharedString::from(entry.text.clone())))
                                .into_any_element()
                        }
                    };
                    let mut right = div().flex().items_center().gap(px(8.0)).flex_none();
                    if let Some((name, avatar)) = &entry.guild {
                        let badge = match avatar.as_deref().and_then(|url| images.get(url, 14, cx)) {
                            Some(picture) => crate::media::picture(picture, format!("completion-guild-{index}"))
                                .size(px(14.0)).object_fit(gpui::ObjectFit::Cover).rounded_full().into_any_element(),
                            None => div().size(px(14.0)).rounded_full().bg(Theme::surface_inset()).flex().items_center().justify_center()
                                .text_size(px(8.0)).text_color(Theme::text_tertiary())
                                .child(SharedString::from(name.chars().next().map(|c| c.to_uppercase().to_string()).unwrap_or_default()))
                                .into_any_element(),
                        };
                        right = right.child(div().flex().items_center().gap(px(4.0)).text_size(px(12.0)).text_color(Theme::text_muted())
                            .child(badge).child(SharedString::from(name.clone())));
                    }
                    if let Some(tag) = entry.badge {
                        right = right.child(div().px(px(4.0)).py(px(2.0)).rounded(px(4.0)).bg(alpha(Theme::surface_inset(), 0.5))
                            .text_size(px(10.0)).line_height(px(12.0)).text_color(Theme::text_tertiary()).child(tag));
                    }
                    if entry.locked {
                        right = right.child(div().flex().items_center().gap(px(4.0)).px(px(6.0)).py(px(2.0)).rounded_full()
                            .bg(Theme::accent_subtle()).border_1().border_color(Theme::accent_border())
                            .text_size(px(10.0)).line_height(px(10.0)).font(crate::theme::inter(FontWeight::SEMIBOLD))
                            .text_color(Theme::accent_primary_text())
                            .child(icon("icons/solar-lock-bold-duotone.svg", 10.0, Theme::accent_primary_text())).child("Nexus"));
                    }
                    if let Some(detail) = &entry.detail {
                        right = right.child(div().text_size(px(12.0)).text_color(detail_ink).child(SharedString::from(detail.clone())));
                    }
                    if is_selected && matches!(entry.group, Group::Channels) {
                        right = right.child(icon("icons/lucide-check.svg", 16.0, Theme::accent_primary_text()));
                    }
                    row.rounded(px(8.0)).px(px(12.0)).py(px(6.0))
                        .when(is_selected, |row| row.bg(Theme::accent_subtle()))
                        .when(!is_selected, |row| row.hover(|style| style.bg(Theme::interactive_muted())))
                        .child(left).child(right)
                };
                rows.push(row.into_any_element());
            }
        }

        if state.scroll_to.replace(false) {
            state.scroll.scroll_to_item(selected_child);
        }
        Some(
            div().overflow_hidden().rounded(px(8.0)).border_1().border_color(Theme::border_default())
                .bg(Theme::surface_raised())
                .shadow(vec![gpui::BoxShadow {
                    color: alpha(tw::black(), 0.5).into(),
                    offset: point(px(0.0), px(8.0)),
                    blur_radius: px(32.0),
                    spread_radius: px(-4.0),
                }])
                .child(
                    div().id("composer-autocomplete").max_h(px(320.0)).overflow_y_scroll().track_scroll(&state.scroll)
                        .px(px(4.0)).py(px(4.0)).flex().flex_col().children(rows),
                )
                .into_any_element(),
        )
    }
}

impl HomeView {
    /// What each `<@id>` / `<@&id>` / `<#id>` token in the composer text is shown as (React's mention nodes carry the
    /// label). Only the tokens present are looked up; an unknown id stays raw.
    pub(super) fn composer_mention_labels(&self, text: &str) -> std::collections::HashMap<String, String> {
        self.composer_mentions(text).text
    }

    pub(super) fn composer_mentions(&self, text: &str) -> crate::input::MentionLabels {
        let mut labels = crate::input::MentionLabels::default();
        if self.is_inline_command(text) {
            labels.text.insert(text.to_owned(), text.to_owned());
            return labels;
        }
        if !text.contains("<@") && !text.contains("<#") { return labels; }
        let scope = self.open_scope();
        let guild = scope.as_ref().and_then(|(guild, _)| guild.as_deref());
        let names = scope.as_ref().and_then(|(guild, channel)| {
            self.message_ui.composer_mention_names.get(guild.as_ref().unwrap_or(channel))
        });
        for (at, _) in text.match_indices('<') {
            let rest = &text[at..];
            let (kind, skip) = if rest.starts_with("<@&") { ('&', 3) } else if rest.starts_with("<@") { ('@', 2) } else if rest.starts_with("<#") { ('#', 2) } else { continue };
            if kind=='#' {
                if let Some((id,_))=rest[skip..].split_once('>') {
                    if let Some((_,key))=self.guild_destination(id){
                        labels.text.insert(format!("<#{id}>"),format!("#{}",tr(key)));
                        continue;
                    }
                }
            }
            let digits = rest[skip..].bytes().take_while(u8::is_ascii_digit).count();
            if digits == 0 || rest.as_bytes().get(skip + digits) != Some(&b'>') { continue; }
            let token = &rest[..skip + digits + 1];
            let id = &rest[skip..skip + digits];
            let label = match kind {
                '@' => names.and_then(|names| names.get(token)).cloned()
                    .or_else(|| id.parse::<i64>().ok().and_then(|id| self.mention_user_name(id, false)))
                    .map(|name| format!("@{name}")),
                '&' => guild
                    .and_then(|guild| self.composer_role_name(guild, id))
                    .map(|name| format!("@{name}")),
                _ => guild
                    .and_then(|guild| self.known_channels(guild))
                    .and_then(|groups| groups.into_iter().flat_map(|group| group.channels).find(|channel| channel.id == id))
                    .map(|channel| {
                        if let Some(icon) = super::message_policy::channel_mention_icon(&channel.channel_type) {
                            labels.icons.insert(token.to_owned(), icon);
                        }
                        format!("#{}", channel.name)
                    }),
            };
            if let Some(label) = label { labels.text.insert(token.to_owned(), label); }
        }
        labels
    }

    pub(super) fn mention_user_name(&self, id: i64, prefer_username: bool) -> Option<String> {
        let named = |display: &str, username: &str| {
            if display.is_empty() || (prefer_username && !username.is_empty()) {
                username.to_owned()
            } else {
                display.to_owned()
            }
        };
        if let Some(Fetch::Ready(members)) = self.server.as_ref().map(|state| &state.members) {
            for line in members {
                if let crate::server::Line::Member(member) = line {
                    if member.user_id == id { return Some(named(&member.name, &member.username)); }
                }
            }
        }
        let data = self.data()?;
        if let Some(dm) = self.dm.as_ref().and_then(|state| data.dms.get(state.index)) {
            for member in dm.participant.iter().chain(dm.participants.iter()) {
                if member.user_id == id { return Some(named(&member.display_name, &member.username)); }
            }
        }
        if data.me.id == id {
            return Some(named(data.me.display_name.as_deref().unwrap_or(""), &data.me.username));
        }
        data.friends.iter().find(|friend| friend.friend_id == id).map(|friend| named(&friend.friend_metadata.display_name, &friend.friend_metadata.username))
    }
}
