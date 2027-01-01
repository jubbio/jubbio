use crate::{
    home::HomeView,
    i18n::{tr},
    input::{Edited, Submit, TextInput},
    rest::{
        components::app::message::text_editor_utils::use_slash_command_autocomplete::{list_commands, UseSlashCommandAutocompleteProps},
        developer::{SlashCommand, SlashCommandOption}},
    theme::{alpha, tw, Theme}};
use gpui::{div, prelude::*, px, AnyElement, Context, Entity, Focusable, FontWeight, SharedString, Window};
use serde_json::{json, Value};
use std::{collections::{HashMap, HashSet}, time::{Duration, Instant}};

type Scope = (String, String);
mod availability;
mod builtin;
pub(super) const BUILTIN: &str = "jubbio:builtin";

#[derive(Default)]
pub(super) struct State {
    deleted_apps: HashSet<String>,
    commands: HashMap<String, (Instant, Vec<SlashCommand>)>,
    fetching: HashMap<String, u64>,
    next_request: u64,
    draft: Option<Draft>,
    early_choices: HashMap<String, Vec<Choice>>,
    builtin_request: Option<u64>,
}

/// The command being filled in by a composer that is on screen but not in use.
#[derive(Default)]
pub(super) struct ParkedDraft(Option<Draft>);

impl State {
    pub(super) fn swap_draft(&mut self, parked: &mut ParkedDraft) {
        std::mem::swap(&mut self.draft, &mut parked.0);
    }

    fn begin_fetch(&mut self, guild: &str) -> Option<u64> {
        if self.commands.get(guild).is_some_and(|(at, _)| at.elapsed() < Duration::from_secs(60))
            || self.fetching.contains_key(guild) { return None; }
        self.next_request = self.next_request.wrapping_add(1);
        self.fetching.insert(guild.to_owned(), self.next_request);
        Some(self.next_request)
    }

    fn finish_fetch(&mut self, guild: String, request: u64, commands: Option<Vec<SlashCommand>>) {
        // An older HTTP response must not undo a newer gateway invalidation.
        if self.fetching.get(&guild) != Some(&request) { return; }
        self.fetching.remove(&guild);
        if let Some(mut commands) = commands {
            commands.retain(|command| !self.deleted_apps.contains(&command.application_id)
                && (!guild.starts_with("dm:") || command.dm_permission));
            self.commands.insert(guild, (Instant::now(), command_leaves(commands)));
        }
    }

    fn invalidate(&mut self, guild: Option<&str>) {
        if let Some(guild) = guild {
            self.commands.remove(guild);
            self.fetching.remove(guild);
        } else {
            self.commands.clear();
            self.fetching.clear();
        }
    }
}

struct Draft {
    scope: Scope,
    command: SlashCommand,
    options: Vec<Entity<TextInput>>,
    member: Option<Choice>,
    busy: bool,
    request: u64,
    autocomplete: Option<Autocomplete>,
    debounce: Option<gpui::Task<()>>,
}

impl Draft {
    fn matches_text(&self, text: &str) -> bool {
        text.strip_prefix('/') == Some(self.command.name.as_str())
    }

    fn option_text<'a>(&'a self, name: &str, typed: &'a str) -> &'a str {
        if name == "user" {
            self.member.as_ref().and_then(|choice| choice.value.as_str()).unwrap_or(typed)
        } else { typed }
    }
}

struct Autocomplete {
    index: usize,
    request: u64,
    interaction: Option<String>,
    choices: Option<Vec<Choice>>,
    selected: usize,
    scroll: gpui::ScrollHandle,
}

#[derive(Clone, serde::Deserialize)]
struct Choice {
    name: String,
    value: Value,
    // Local profile data only. Bots supply plain name/value pairs.
    #[serde(skip)]
    member: Option<MemberProfile>,
}

#[derive(Clone)]
struct MemberProfile {
    username: String,
    avatar: Option<String>,
}

impl MemberProfile {
    fn avatar(&self, size: u32, cx: &mut Context<HomeView>) -> AnyElement {
        let frame = div().flex_none().size(px(size as f32)).rounded_full().overflow_hidden();
        let image = self.avatar.as_deref().filter(|url| !url.trim().is_empty())
            .and_then(|url| crate::media::Images.get(url, size, cx));
        if let Some(image) = image {
            frame.child(crate::media::picture(image, format!("slash-avatar-{}-{size}", self.username))
                .size_full().object_fit(gpui::ObjectFit::Cover).rounded_full()).into_any_element()
        } else {
            frame.flex().items_center().justify_center().bg(Theme::surface_inset())
                .text_size(px(size as f32 * 0.48)).line_height(px(size as f32))
                .child(self.username.chars().take(1).collect::<String>().to_uppercase()).into_any_element()
        }
    }
}

fn command_leaves(mut commands: Vec<SlashCommand>) -> Vec<SlashCommand> {
    // Keep keyboard and mouse indices in the same bot order, including subcommands.
    commands.sort_by(|a, b| a.application_id.cmp(&b.application_id));
    let mut leaves = Vec::new();
    for command in commands {
        if command.application_id == BUILTIN { continue; }
        let children: Vec<_> = command.options.iter().flatten().filter(|o| matches!(o.r#type, 1 | 2)).map(|o| {
            SlashCommand {
                name: format!("{} {}", command.name, o.name),
                description: o.description.clone(), options: o.options.clone(), ..command.clone()
            }
        }).collect();
        if children.is_empty() { leaves.push(command); } else { leaves.extend(command_leaves(children)); }
    }
    leaves
}

// A mention points at the top-level id. Only expose options belonging to its registered path.
fn referenced_command(commands: &[SlashCommand], id: &str, path: &str) -> Option<SlashCommand> {
    let mut names = path.split(' ');
    let root = names.next()?;
    let mut command = commands.iter().find(|c| c.application_id != BUILTIN && c.id == id && c.name == root)?.clone();
    for name in names {
        let child = command.options.as_ref()?.iter().find(|o| matches!(o.r#type, 1 | 2) && o.name == name)?;
        command.options = child.options.clone();
    }
    if command.options.iter().flatten().any(|o| matches!(o.r#type, 1 | 2)) { return None; }
    command.name = path.to_owned();
    Some(command)
}

fn command_body(scope: &Scope, command: &SlashCommand, mut options: Vec<Value>) -> Value {
    let mut path = command.name.split(' ');
    let root = path.next().unwrap_or_default();
    for (i, name) in path.rev().enumerate() {
        options = vec![json!({"name":name, "type": i+1, "options":options})];
    }
    json!({"application_id":command.application_id, "name":root, "guild_id":scope.0,
           "channel_id":scope.1, "options":options})
}

fn value_text(value: &Value) -> String {
    value.as_str().map(str::to_owned).unwrap_or_else(|| value.to_string())
}

fn option_value(option: &SlashCommandOption, value: &str) -> Option<Value> {
    let value = value.trim();
    if value.is_empty() { return None; }
    if let Some(choices) = option.choices.as_ref().filter(|choices| !choices.is_empty()) {
        return choices.iter().filter_map(|choice| serde_json::to_value(&choice.value).ok())
            .find(|choice| value_text(choice) == value);
    }
    match option.r#type {
        4 => value.parse::<i64>().ok().map(|number| json!(number)),
        5 => value.parse::<bool>().ok().map(|boolean| json!(boolean)),
        10 => value.parse::<f64>().ok().filter(|number| number.is_finite()).map(|number| json!(number)),
        _ => Some(json!(value)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn guild_command_changes_ignore_old_results_and_restore_reconnected_bots() {
        let mut state = State::default();
        let bot = || serde_json::from_value(json!({"name":"play","application_id":"11"})).unwrap();
        let old = state.begin_fetch("1").unwrap();
        state.invalidate(Some("2"));
        assert!(state.begin_fetch("1").is_none());
        state.invalidate(Some("1"));
        let offline = state.begin_fetch("1").unwrap();
        state.finish_fetch("1".into(), old, Some(vec![bot()]));
        assert!(!state.commands.contains_key("1"));
        state.finish_fetch("1".into(), offline, Some(vec![]));
        assert!(state.commands["1"].1.is_empty());
        assert!(state.begin_fetch("1").is_none());
        state.invalidate(Some("1"));
        let online = state.begin_fetch("1").unwrap();
        state.finish_fetch("1".into(), online, Some(vec![bot()]));
        assert_eq!(state.commands["1"].1[0].name, "play");
        state.invalidate(None);
        assert!(state.commands.is_empty());
    }

    #[test]
    fn slash_mention_checks_identity_and_sends_structured_options_without_message_content() {
        let commands = vec![serde_json::from_value(json!({"id":"911", "name":"music", "application_id":"700",
            "options":[{"name":"queue", "type":2, "options":[{"name":"add", "type":1,
            "options":[{"type":3,"name":"query"}]}]}]})).unwrap()];
        assert!(referenced_command(&commands, "912", "music queue add").is_none());
        assert!(referenced_command(&commands, "911", "music queue other").is_none());
        let command = referenced_command(&commands, "911", "music queue add").unwrap();
        let body = command_body(&("1".into(),"2".into()), &command, vec![json!({"name":"query","value":"private","type":3})]);
        assert_eq!(body["name"], "music");
        assert_eq!(body["options"][0]["options"][0]["options"][0]["value"], "private");
        assert!(body.get("content").is_none());
    }

    #[test]
    fn slash_values_use_the_command_parameter_type() {
        let mut option = SlashCommandOption { r#type: 4, ..Default::default() };
        assert_eq!(option_value(&option, "42"), Some(json!(42)));
        assert_eq!(option_value(&option, "1.5"), None);
        option.r#type = 5;
        assert_eq!(option_value(&option, "false"), Some(json!(false)));
        option.r#type = 10;
        assert_eq!(option_value(&option, "1.5"), Some(json!(1.5)));
        assert_eq!(option_value(&option, "NaN"), None);
    }

    #[gpui::test]
    fn guild_commands_changed_updates_the_open_picker_without_typing(cx: &mut gpui::TestAppContext) {
        cx.update(|cx| {
            jubbio_ui::init(cx);
            crate::input::bind_keys(cx);
        });
        let (view, cx) = cx.add_window_view(|_, cx| {
            let mut home = HomeView::create(cx, false);
            home.bench_start("chat-search".into(), cx);
            home.bench = None;
            home
        });
        cx.simulate_resize(gpui::size(px(1250.0), px(800.0)));
        let play = || serde_json::from_value(json!({"name":"play","application_id":"101","bot_name":"Music"})).unwrap();
        cx.update(|window, cx| {
            view.update(cx, |home, cx| {
                let guild = home.command_scope().unwrap().0;
                home.message_ui.slash.commands.insert(guild, (Instant::now(), vec![play()]));
                home.composer.read(cx).focus(window);
            });
            window.draw(cx).clear();
        });
        cx.simulate_keystrokes("/ p l");
        assert!(cx.debug_bounds("composer-bot-101").is_some());
        for online in [false, true] {
            cx.update(|window, cx| {
                view.update(cx, |home, cx| {
                    let guild = home.command_scope().unwrap().0;
                    home.apply(vec![crate::gateway::GatewayEvent::Dispatch {
                        event_type: "GUILD_COMMANDS_CHANGED".into(), data: json!({"guild_id":guild}),
                    }], cx);
                    // Complete the requested list with fixture data while still in this update.
                    let state = &mut home.message_ui.slash;
                    let request = state.fetching[&guild];
                    state.finish_fetch(guild, request, Some(if online { vec![play()] } else { vec![] }));
                    assert_eq!(home.composer.read(cx).text(), "/pl");
                });
                window.draw(cx).clear();
            });
            assert_eq!(cx.debug_bounds("composer-bot-101").is_some(), online);
        }
        cx.update(|window, cx| {
            view.update(cx, |home, cx| {
                let guild = home.command_scope().unwrap().0;
                let other = serde_json::from_value(json!({"name":"playlist","application_id":"202","bot_name":"Radio"})).unwrap();
                let state = &mut home.message_ui.slash;
                state.commands.get_mut(&guild).unwrap().1.push(other);
                state.commands.insert("other".into(), (Instant::now(), vec![play()]));
                home.apply(vec![crate::gateway::parse_event("GUILD_COMMANDS_CHANGED", json!({
                    "guild_id":guild, "removed_application_id":"101"
                }))], cx);
                let state = &home.message_ui.slash;
                assert_eq!(state.commands["other"].1.len(), 1);
                assert!(!state.deleted_apps.contains("101"));
                assert_eq!(home.composer.read(cx).text(), "/pl");
            });
            window.draw(cx).clear();
        });
        assert!(cx.debug_bounds("composer-bot-101").is_none());
        assert!(cx.debug_bounds("composer-bot-202").is_some());
        cx.update(|window, cx| {
            view.update(cx, |home, cx| {
                let guild = home.command_scope().unwrap().0;
                home.apply(vec![crate::gateway::parse_event("GUILD_COMMANDS_CHANGED", json!({"guild_id":guild}))], cx);
                let state = &mut home.message_ui.slash;
                let request = state.fetching[&guild];
                state.finish_fetch(guild, request, Some(vec![play()]));
            });
            window.draw(cx).clear();
        });
        assert!(cx.debug_bounds("composer-bot-101").is_some());
        cx.update(|window, cx| {
            view.update(cx, |home, cx| {
                let guild = home.command_scope().unwrap().0;
                home.apply(vec![crate::gateway::parse_event("member_left", json!({
                    "guild_id":guild, "user_id":"111", "application_id":"101", "left_by":"application_deleted"
                }))], cx);
                assert!(home.stores.profiles.deleted_bots.contains(&111));
                assert_eq!(home.composer.read(cx).text(), "/pl");
            });
            window.draw(cx).clear();
        });
        assert!(cx.debug_bounds("composer-bot-101").is_none());
    }

    #[gpui::test]
    fn grouped_slash_commands_keep_selection_and_reopen_after_deletion(cx: &mut gpui::TestAppContext) {
        cx.update(|cx| {
            jubbio_ui::init(cx);
            crate::input::bind_keys(cx);
        });
        let (view, cx) = cx.add_window_view(|_, cx| {
            let mut home = HomeView::create(cx, false);
            home.bench_start("chat-search".into(), cx);
            home.bench = None;
            home
        });
        cx.simulate_resize(gpui::size(px(1250.0), px(800.0)));
        cx.update(|window, cx| {
            view.update(cx, |home, cx| {
                let guild = home.command_scope().unwrap().0;
                let mut commands: Vec<SlashCommand> = serde_json::from_value(json!([
                    {"name":"help","description":"Music help","application_id":"202","bot_name":"Music"},
                    {"name":"help","description":"Radio help","application_id":"101","bot_name":"Radio"}
                ])).unwrap();
                for i in 0..10 {
                    commands.push(SlashCommand { name: format!("radio-{i}"), ..commands[1].clone() });
                }
                home.message_ui.slash.commands.insert(guild, (Instant::now(), command_leaves(commands)));
                home.composer.read(cx).focus(window);
            });
            window.draw(cx).clear();
        });
        cx.simulate_keystrokes("/ h e");
        let first = cx.debug_bounds("composer-command-0").unwrap();
        let row = cx.debug_bounds("composer-command-1").unwrap();
        assert!(cx.debug_bounds("composer-bot-101").unwrap().top() < first.top());
        let second_header = cx.debug_bounds("composer-bot-202").unwrap();
        assert!(first.bottom() <= second_header.top() && second_header.bottom() <= row.top());
        let name = cx.debug_bounds("composer-command-name-1").unwrap();
        let description = cx.debug_bounds("composer-command-description-1").unwrap();
        let branch = cx.debug_bounds("command-branch-1").unwrap();
        assert_eq!(branch.left(), second_header.left() + px(19.0));
        assert_eq!(branch.top(), second_header.bottom());
        assert!(branch.right() < name.left());
        assert_eq!(row.size.height, px(28.0));
        assert!(name.left() > second_header.left() && name.size.width > px(0.0));
        assert!(name.right() < description.left() && description.size.width > px(0.0));
        assert_eq!(name.center().y, description.center().y);
        cx.simulate_click(row.center(), gpui::Modifiers::none());
        view.read_with(cx, |home, cx| {
            assert_eq!(home.composer.read(cx).text(), "/help");
            assert_eq!(home.composer.read(cx).drawn_text_bounds().unwrap().size.height, px(28.0));
            assert_eq!(home.message_ui.slash.draft.as_ref().unwrap().command.application_id, "202");
        });
        assert!(cx.debug_bounds("composer-command-0").is_none());
        cx.simulate_keystrokes("backspace /");
        view.read_with(cx, |home, cx| {
            assert_eq!(home.composer.read(cx).text(), "/");
            assert!(home.message_ui.slash.draft.is_none());
        });
        assert!(cx.debug_bounds("composer-command-11").is_some());
        cx.simulate_keystrokes("up tab");
        view.read_with(cx, |home, _| {
            assert_eq!(home.message_ui.slash.draft.as_ref().unwrap().command.application_id, "202");
        });
    }

    #[gpui::test]
    fn slash_parameters_accept_tab_and_backspace_returns_to_the_composer(cx: &mut gpui::TestAppContext) {
        cx.update(|cx| {
            jubbio_ui::init(cx);
            crate::input::bind_keys(cx);
        });
        let (view, cx) = cx.add_window_view(|_, cx| {
            let mut home = HomeView::create(cx, false);
            home.bench_start("chat-search".into(), cx);
            home.bench = None;
            home
        });
        cx.simulate_resize(gpui::size(px(1250.0), px(800.0)));
        let command = serde_json::from_value(json!({"name": "lab-v2", "application_id": "101", "options": [
            {"name": "case", "type": 3, "required": true, "choices": [{"name": "All", "value": "all"}]},
            {"name": "count", "type": 4, "description": "Repeat count"}
        ]})).unwrap();
        cx.update(|window, cx| {
            view.update(cx, |home, cx| home.choose_composer_command(command, window, cx));
            window.draw(cx).clear();
        });
        assert!(cx.debug_bounds("slash-command-inline").is_some());
        cx.simulate_keystrokes("a tab 2");
        view.read_with(cx, |home, cx| {
            let draft = home.message_ui.slash.draft.as_ref().unwrap();
            assert_eq!(draft.options[0].read(cx).text(), "all");
            assert_eq!(draft.options[1].read(cx).text(), "2");
        });
        // Delete the value, move back from the empty second field, then erase "all".
        cx.simulate_keystrokes("backspace backspace backspace backspace backspace");
        view.read_with(cx, |home, cx| {
            let draft = home.message_ui.slash.draft.as_ref().unwrap();
            assert!(draft.options.iter().all(|input| input.read(cx).text().is_empty()));
        });
        cx.simulate_keystrokes("backspace x");
        view.read_with(cx, |home, cx| {
            assert!(home.message_ui.slash.draft.is_none());
            assert_eq!(home.composer.read(cx).text(), "x");
        });
    }
}

impl HomeView {
    pub(crate) fn select_profile_command(&mut self, user: i64, guild: Option<&str>, command: SlashCommand,
        window: &mut Window, cx: &mut Context<Self>) {
        let unavailable = |this: &mut Self, cx: &mut Context<Self>| {
            this.toast(crate::auth::ToastKind::Error, tr("chat.message.commandUnavailable"), "", cx);
        };
        if command.application_id == BUILTIN || command.application_id.is_empty() || command.id.is_empty()
            || command.name.trim().is_empty() || self.profile_blocked(user)
            || self.stores.profiles.deleted_bots.contains(&user)
            || self.message_ui.slash.deleted_apps.contains(&command.application_id) {
            return unavailable(self, cx);
        }
        if guild.is_none() {
            if !command.dm_permission { return unavailable(self, cx); }
            let current = self.dm.as_ref().map(|s| s.index);
            let target = self.data().and_then(|data| {
                current.filter(|&i| data.dms.get(i).is_some_and(|dm|
                    dm.participant.iter().chain(dm.participants.iter()).any(|p| p.user_id == user)))
                    .or_else(|| data.dms.iter().position(|dm| !dm.is_group &&
                        dm.participant.as_ref().is_some_and(|p| p.user_id == user)))
            });
            let Some(index) = target else { return unavailable(self, cx) };
            if Some(index) != current { self.open_dm_by_user(index, cx); }
        }
        let Some(scope) = self.command_scope() else { return unavailable(self, cx) };
        if scope.0 != guild.unwrap_or_default() { return unavailable(self, cx); }
        let text = self.composer.read(cx).text();
        if self.message_ui.slash.draft.is_some() || (!text.is_empty() && text != "/") {
            self.toast(crate::auth::ToastKind::Error, tr("botProfile.draft"), "", cx);
            return;
        }
        self.close_user_popover(cx);
        self.close_profile_modal(cx);
        if guild.is_none() { self.dm_profile_open = false; }
        self.composer.read(cx).focus(window);
        self.choose_composer_command(command, window, cx);
    }

    pub(super) fn open_command_mention(&mut self, id: String, path: String, window: &mut Window, cx: &mut Context<Self>) {
        let Some(scope) = self.command_scope() else { return };
        // Never overwrite text, including text entered while the command list was loading.
        if !self.composer.read(cx).text().is_empty() || self.message_ui.slash.draft.is_some() {
            self.composer.read(cx).focus(window);
            return;
        }
        let Some(session) = self.data().map(|data| data.session.clone()) else { return };
        let generation = self.realtime.generation;
        let args = UseSlashCommandAutocompleteProps {
            guild_id: Some(scope.0.clone()), channel_id: Some(scope.1.clone()), enabled: Some(true),
        };
        let task = cx.background_spawn(async move {
            crate::app_api::AppApi::for_session(session, 0).and_then(|api| list_commands(&api, &args))
        });
        cx.spawn_in(window, async move |view, cx| {
            let result = task.await;
            let _ = view.update_in(cx, |this, window, cx| {
                if this.realtime.generation != generation || this.command_scope().as_ref() != Some(&scope)
                    || !this.composer.read(cx).text().is_empty() || this.message_ui.slash.draft.is_some() { return; }
                if let Some(command) = result.ok().and_then(|list| referenced_command(&list, &id, &path)) {
                    this.composer.read(cx).focus(window);
                    this.choose_composer_command(command, window, cx);
                } else {
                    this.toast(crate::auth::ToastKind::Error, tr("chat.message.commandUnavailable"), "", cx);
                }
            });
        }).detach();
    }

    fn command_scope(&self) -> Option<Scope> {
        if self.editing.is_some() || self.composer_is_restricted() || !self.message_channel_permission(262144) { return None; }
        let (guild, channel) = self.open_scope()?;
        Some((guild.unwrap_or_default(), channel))
    }

    pub(crate) fn bot_commands_deleted(&mut self, app: &str) {
        let state = &mut self.message_ui.slash;
        state.deleted_apps.insert(app.to_owned());
        for (_, commands) in state.commands.values_mut() {
            commands.retain(|command| command.application_id != app);
        }
        if state.draft.as_ref().is_some_and(|draft| draft.command.application_id == app) {
            self.clear_composer_command();
        }
    }

    pub(crate) fn clear_command_cache(&mut self) {
        self.message_ui.slash.invalidate(None);
    }

    pub(crate) fn bot_left_command_guild(&mut self, guild: &str, app: &str, cx: &mut Context<Self>) {
        let state = &mut self.message_ui.slash;
        // A departure is local to this guild. The bot can be installed again.
        state.fetching.remove(guild);
        if let Some((_, commands)) = state.commands.get_mut(guild) {
            commands.retain(|command| command.application_id != app);
        }
        if state.draft.as_ref().is_some_and(|d| d.scope.0 == guild && d.command.application_id == app) {
            self.clear_composer_command();
        }
        if self.command_scope().is_some_and(|scope| scope.0 == guild) {
            // Restart a pending lookup without losing other visible commands.
            if self.message_ui.slash.draft.is_none() {
                self.refresh_composer_commands(cx);
            }
            cx.notify();
        }
    }

    pub(crate) fn guild_commands_changed(&mut self, guild: Option<&str>, cx: &mut Context<Self>) {
        self.message_ui.slash.invalidate(guild);
        if self.message_ui.slash.draft.is_some() || !self.composer.read(cx).text().starts_with('/') { return; }
        if guild.is_some_and(|id| self.command_scope().is_none_or(|scope| scope.0 != id)) { return; }
        self.refresh_composer_commands(cx);
        cx.notify();
    }

    pub(crate) fn refresh_composer_commands(&mut self, cx: &mut Context<Self>) {
        // Editing the main input (including cutting or replacing the selection) ends
        // command mode. Do this even when the new text is empty or not a query.
        if self.message_ui.slash.draft.as_ref().is_some_and(|draft| !draft.matches_text(self.composer.read(cx).text())) {
            self.clear_composer_command();
        }
        let text = self.composer.read(cx).text();
        if !text.starts_with('/') || text.chars().any(char::is_whitespace) { return; }
        let Some((guild, channel)) = self.command_scope() else { return };
        let key = availability::cache_key(&guild, &channel);
        let Some(request) = self.message_ui.slash.begin_fetch(&key) else { return };
        self.run_in_background(
            move |api| list_commands(&api, &UseSlashCommandAutocompleteProps {
                guild_id: Some(guild), channel_id: Some(channel), enabled: Some(true),
            }),
            move |this, commands, cx| {
                this.message_ui.slash.finish_fetch(key, request, commands.ok());
                cx.notify();
            }, cx,
        );
    }

    pub(super) fn is_inline_command(&self, text: &str) -> bool {
        self.message_ui.slash.draft.as_ref().is_some_and(|draft| draft.options.is_empty() && draft.matches_text(text))
    }

    pub(super) fn composer_commands(&self, query: &str) -> Option<(bool, Vec<SlashCommand>)> {
        let (guild, channel) = self.command_scope()?;
        if self.message_ui.slash.draft.is_some() { return None; }
        let mut commands = self.builtin_commands(&guild, query);
        let key = availability::cache_key(&guild, &channel);
        commands.extend(self.message_ui.slash.commands.get(&key).into_iter()
            .flat_map(|(_, commands)| commands.iter())
            .filter(|command| command.name.to_lowercase().contains(query)).cloned());
        Some((commands.is_empty() && self.message_ui.slash.fetching.contains_key(&key), commands))
    }

    pub(crate) fn clear_composer_command(&mut self) {
        self.message_ui.slash.draft = None;
        self.message_ui.slash.builtin_request = None;
        self.message_ui.bulk.cancel_clear();
        self.message_ui.slash.early_choices.clear();
    }

    pub(super) fn choose_composer_command(&mut self, command: SlashCommand, window: &mut Window, cx: &mut Context<Self>) {
        let Some(scope) = self.command_scope() else { return };
        if !availability::allowed(&scope.0, &scope.1, &command.application_id, command.dm_permission)
            || self.message_ui.slash.deleted_apps.contains(&command.application_id) {
            self.toast(crate::auth::ToastKind::Error, tr("chat.message.commandUnavailable"), "", cx);
            return;
        }
        let mut options = Vec::new();
        let request = crate::navigation::next_request_epoch();
        for (index, option) in command.options.iter().flatten().enumerate() {
            let placeholder = if option.description.is_empty() { &option.name } else { &option.description }.clone();
            let input = cx.new(|cx| TextInput::new(placeholder, false, cx).with_text_size(14.0).with_composer_mode());
            let focus = input.read(cx).focus_handle(cx);
            cx.on_focus(&focus, window, move |this, _, cx| {
                if this.message_ui.slash.draft.as_ref().is_some_and(|draft| draft.request == request) {
                    this.debounce_command_choice(index, cx);
                    cx.notify();
                }
            }).detach();
            cx.subscribe(&input, move |this, _, _: &Edited, cx| {
                this.debounce_command_choice(index, cx);
                cx.notify();
            }).detach();
            cx.subscribe(&input, |this, _, _: &Submit, cx| { this.send_composer_command(cx); }).detach();
            options.push(input);
        }
        self.reset_composer_autocomplete();
        self.composer.update(cx, |input, cx| input.set_text(&format!("/{}", command.name), cx));
        if options.is_empty() {
            self.composer.read(cx).focus(window);
        }
        self.message_ui.slash.draft = Some(Draft {
            scope, command, options, member: None, busy: false, request, autocomplete: None, debounce: None,
        });
        self.focus_command_option(0, window, cx);
        cx.notify();
    }

    pub(super) fn composer_command_input(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let draft = self.message_ui.slash.draft.as_ref()?;
        if self.command_scope().as_ref() != Some(&draft.scope) || draft.options.is_empty() { return None; }
        let mut form = div().debug_selector(|| "slash-command-inline".into())
            .w_full().min_w_0().flex().flex_wrap().items_center().gap(px(8.0)).py(px(2.0))
            .text_size(px(14.0)).line_height(px(24.0))
            .child(div().flex_none().rounded(px(6.0)).bg(Theme::accent_subtle())
                .px(px(8.0)).py(px(4.0)).line_height(px(20.0)).font(crate::theme::inter(FontWeight::SEMIBOLD))
                .text_color(Theme::accent_primary_text()).child(format!("/{}", draft.command.name)));
        for (index, (option, input)) in draft.command.options.iter().flatten().zip(&draft.options).enumerate() {
            if let Some((choice, member)) = draft.member.as_ref().filter(|_| option.name == "user")
                .and_then(|choice| Some((choice, choice.member.as_ref()?))) {
                let focus = input.read(cx).focus_handle(cx);
                form = form.child(div().id(("slash-member", index)).debug_selector(|| "slash-member".into())
                    .track_focus(&focus).cursor_pointer().flex().items_center().gap(px(5.0)).max_w_full()
                    .bg(Theme::accent_subtle()).text_color(Theme::accent_primary_text())
                    .font(crate::theme::inter(FontWeight::SEMIBOLD)).rounded(px(6.0)).h(px(26.0)).px(px(6.0))
                    .border_1().border_color(gpui::transparent_black())
                    .focus(|style| style.border_color(Theme::accent_primary_text()))
                    .child(member.avatar(18, cx))
                    .child(div().min_w_0().truncate().child(format!("@{}", choice.name)))
                    .child(div().flex_none().child("×"))
                    .on_click(cx.listener(move |this, _, window, cx| this.remove_command_member(index, window, cx)))
                    .on_key_down(cx.listener(move |this, event: &gpui::KeyDownEvent, window, cx| {
                        match event.keystroke.key.as_str() {
                            "backspace" | "delete" => this.remove_command_member(index, window, cx),
                            "enter" => { this.send_composer_command(cx); }
                            _ => return this.command_choice_key(index, event, window, cx),
                        }
                        cx.stop_propagation();
                    })));
                continue;
            }
            let value = input.read(cx).text();
            let visible = if !value.is_empty() { value } else if option.description.is_empty() { &option.name } else { &option.description };
            let required = option.required == Some(true);
            form = form.child(div().id(("slash-parameter", index)).relative().min_w(px(80.0)).max_w_full().min_h(px(24.0))
                .rounded(px(6.0)).border_1().border_color(if required { alpha(tw::amber_500(), 0.5) } else { Theme::border_strong() })
                .bg(if required { alpha(tw::amber_500(), 0.2) } else { alpha(Theme::surface_overlay(), 0.8) })
                .capture_key_down(cx.listener(move |this, event, window, cx| this.command_choice_key(index, event, window, cx)))
                // GPUI dispatches bound actions before raw key events. Leave nonempty
                // fields to TextInput so a single press only deletes one character.
                .capture_action(cx.listener(move |this, _: &crate::input::Backspace, window, cx| {
                    let Some(input) = this.message_ui.slash.draft.as_ref().and_then(|d| d.options.get(index)) else { return };
                    if !input.read(cx).text().is_empty() { return; }
                    cx.stop_propagation();
                    if index == 0 { this.cancel_slash_input(window, cx); }
                    else { this.focus_command_option(index - 1, window, cx); }
                }))
                // Measure the chip with the same text it displays, then give the editor that width.
                .child(div().invisible().px(px(8.0)).line_height(px(20.0)).whitespace_normal().child(SharedString::from(visible.to_owned())))
                .child(div().absolute().inset_0().px(px(8.0)).py(px(1.0)).child(input.clone())));
        }
        Some(form.into_any_element())
    }

    pub(super) fn composer_command_suggestions(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let draft = self.message_ui.slash.draft.as_ref()?;
        if self.command_scope().as_ref() != Some(&draft.scope) { return None; }
        let active = draft.autocomplete.as_ref()?;
        let index = active.index;
        let mut suggestions = div().id("slash-suggestions").max_h(px(280.0)).overflow_y_scroll()
            .track_scroll(&active.scroll).flex().flex_col().p(px(4.0));
            if let Some(choices) = &active.choices {
                if choices.is_empty() { suggestions = suggestions.child(tr("chat.noSuggestionsFound")); }
                for (at, choice) in choices.iter().enumerate() {
                    let choice = choice.clone();
                    suggestions = suggestions.child(div().id(("slash-suggestion", at)).min_h(px(30.0)).px(px(12.0)).py(px(6.0))
                        .debug_selector(move || format!("slash-suggestion-{at}"))
                        .flex_none().flex().items_center().gap(px(9.0))
                        .rounded(px(8.0)).cursor_pointer().hover(|s| s.bg(Theme::interactive_muted()))
                        .when(at == active.selected, |row| row.bg(Theme::accent_subtle()).text_color(Theme::accent_primary_text()))
                        .when_some(choice.member.as_ref(), |row, member| row.child(member.avatar(24, cx)))
                        .child(div().min_w_0().truncate().child(choice.name.clone()))
                        .when_some(choice.member.as_ref(), |row, member| row.child(div().min_w_0().truncate()
                            .text_size(px(12.0)).text_color(Theme::text_tertiary()).child(format!("@{}", member.username))))
                        .on_mouse_down(gpui::MouseButton::Left, |_, _, cx| cx.stop_propagation())
                        .on_click(cx.listener(move |this, _, window, cx| {
                            this.set_command_choice(index, choice.clone(), false, window, cx);
                        })));
                }
            } else {
                suggestions = suggestions.child(tr("chat.loadingSuggestions"));
            }
        Some(div().rounded(px(8.0)).border_1().border_color(Theme::border_default()).bg(Theme::surface_raised())
            .shadow_lg().text_size(px(14.0)).text_color(Theme::text_secondary()).child(suggestions).into_any_element())
    }

    fn focus_command_option(&self, index: usize, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(input) = self.message_ui.slash.draft.as_ref().and_then(|draft| draft.options.get(index)) {
            input.read(cx).focus(window);
        }
    }

    fn remove_command_member(&mut self, index: usize, window: &mut Window, cx: &mut Context<Self>) {
        let Some(draft) = self.message_ui.slash.draft.as_mut() else { return };
        if draft.busy || self.message_ui.slash.builtin_request.is_some() { return; }
        draft.member = None;
        self.focus_command_option(index, window, cx);
        cx.notify();
    }

    fn set_command_choice(&mut self, index: usize, choice: Choice, advance: bool, window: &mut Window, cx: &mut Context<Self>) {
        let Some(draft) = self.message_ui.slash.draft.as_mut() else { return };
        if draft.busy { return; }
        let Some(input) = draft.options.get(index) else { return };
        let member = draft.command.application_id == BUILTIN && choice.member.is_some();
        if member {
            input.update(cx, |input, cx| input.clear(cx));
            draft.member = Some(choice);
        } else {
            input.update(cx, |input, cx| input.set_text(&value_text(&choice.value), cx));
        }
        draft.autocomplete = None;
        draft.debounce = None;
        let next = if (advance || member) && index + 1 < draft.options.len() { index + 1 } else { index };
        self.focus_command_option(next, window, cx);
        cx.notify();
    }

    // TextInput binds the arrows and Enter before raw key listeners run.
    pub(super) fn command_suggestion_key(&mut self, stroke: &gpui::Keystroke, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let key = stroke.key.as_str();
        if stroke.modifiers.shift || !matches!(key, "up" | "down" | "enter" | "tab") { return false; }
        let Some(draft) = self.message_ui.slash.draft.as_mut() else { return false };
        let Some(active) = draft.autocomplete.as_mut() else { return false };
        let Some(choices) = active.choices.as_ref().filter(|list| !list.is_empty()) else { return false };
        let index = active.index;
        if !draft.options[index].read(cx).is_focused(window) { return false; }
        if matches!(key, "up" | "down") {
            let step = if key == "up" { choices.len() - 1 } else { 1 };
            active.selected = (active.selected + step) % choices.len();
            active.scroll.scroll_to_item(active.selected);
            cx.notify();
        } else {
            let choice = choices[active.selected].clone();
            self.set_command_choice(index, choice, key == "tab", window, cx);
        }
        true
    }

    fn command_choice_key(&mut self, index: usize, event: &gpui::KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let key = event.keystroke.key.as_str();
        let shift = event.keystroke.modifiers.shift;
        match key {
            "tab" if shift => self.focus_command_option(index.saturating_sub(1), window, cx),
            "tab" => self.focus_command_option(index + 1, window, cx),
            "escape" => self.cancel_slash_input(window, cx),
            _ => return,
        }
        cx.stop_propagation();
    }

    fn cancel_slash_input(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let channel = self.message_ui.slash.draft.as_ref().map(|draft| draft.scope.1.clone());
        self.clear_composer_command();
        if let Some(channel) = channel {
            self.clear_message_draft(&channel, cx);
        }
        self.composer.read(cx).focus(window);
        cx.notify();
    }

    fn debounce_command_choice(&mut self, index: usize, cx: &mut Context<Self>) {
        let Some(draft) = self.message_ui.slash.draft.as_mut() else { return };
        let Some(option) = draft.command.options.as_ref().and_then(|options| options.get(index)) else { return };
        if draft.busy { return; }
        draft.autocomplete = None;
        draft.debounce = None;
        let value = draft.options[index].read(cx).text().to_owned();
        if let Some(choices) = option.choices.as_ref().filter(|choices| !choices.is_empty()) {
            let query = value.to_lowercase();
            let choices = choices.iter().filter_map(|choice| {
                let value = serde_json::to_value(&choice.value).ok()?;
                (choice.name.to_lowercase().contains(&query) || value_text(&value).to_lowercase().contains(&query))
                    .then(|| Choice { name: choice.name.clone(), value, member: None })
            }).collect();
            draft.autocomplete = Some(Autocomplete {
                index, request: 0, interaction: None, choices: Some(choices), selected: 0, scroll: gpui::ScrollHandle::new(),
            });
            return;
        }
        if option.autocomplete != Some(true) { return; }
        if value.is_empty() { return; }
        let member_guild = (draft.command.application_id == BUILTIN).then(|| draft.scope.0.clone());
        let query = value.trim().trim_start_matches('@');
        if member_guild.is_some() && !query.is_empty() && query.bytes().all(|ch| ch.is_ascii_digit()) { return; }
        if member_guild.is_some() && query.chars().count() < 3 {
            // Short names are served from the visible guild members, just like @mentions.
            let Some(crate::home::Fetch::Ready(lines)) = self.server.as_ref().map(|server| &server.members) else { return };
            let query = query.to_lowercase();
            let mut seen = HashSet::new();
            let choices: Vec<_> = lines.iter().filter_map(|line| {
                let crate::server::Line::Member(m) = line else { return None };
                if m.user_id <= 0 || !seen.insert(m.user_id)
                    || !(m.name.to_lowercase().contains(&query) || m.username.to_lowercase().contains(&query)) { return None; }
                Some(Choice {
                    name: if m.name.is_empty() { m.username.clone() } else { m.name.clone() },
                    value: json!(m.user_id.to_string()),
                    member: Some(MemberProfile { username: m.username.clone(), avatar: m.avatar.clone() }),
                })
            }).take(10).collect();
            if !choices.is_empty() {
                draft.autocomplete = Some(Autocomplete {
                    index, request: 0, interaction: None, choices: Some(choices), selected: 0, scroll: gpui::ScrollHandle::new(),
                });
            }
            return;
        }
        let request = crate::navigation::next_request_epoch();
        draft.autocomplete = Some(Autocomplete {
            index, request, interaction: None, choices: None, selected: 0, scroll: gpui::ScrollHandle::new(),
        });
        let options: Vec<_> = draft.command.options.iter().flatten().zip(&draft.options).enumerate().filter_map(|(at, (option, input))| {
            let value = if at == index { json!(value) } else { option_value(option, input.read(cx).text())? };
            Some(json!({"name": option.name, "type": option.r#type, "value": value, "focused": at == index}))
        }).collect();
        let body = command_body(&draft.scope, &draft.command, options);
        let generation = self.realtime.generation;
        let scope = draft.scope.clone();
        draft.debounce = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(Duration::from_millis(300)).await;
            let _ = this.update(cx, |this, cx| {
                if this.realtime.generation != generation || this.command_scope().as_ref() != Some(&scope)
                    || !this.message_ui.slash.draft.as_ref().is_some_and(|draft| {
                        draft.scope == scope && draft.autocomplete.as_ref().is_some_and(|a| a.request == request)
                            && availability::allowed(&scope.0, &scope.1, &draft.command.application_id, draft.command.dm_permission)
                    }) { return; }
                if let Some(guild) = member_guild {
                    this.search_builtin_members(guild, value, request, cx);
                    return;
                }
                this.run_in_background(
                    move |api| api.request_json::<Value>(reqwest::Method::POST, "/api/v1/interactions/autocomplete", &body),
                    move |this, result, cx| {
                        if this.realtime.generation != generation { return; }
                        let Some(active) = this.message_ui.slash.draft.as_mut().and_then(|draft| draft.autocomplete.as_mut())
                            .filter(|active| active.request == request) else { return };
                        let interaction = result.ok().and_then(|result| crate::wire::id(&result["id"]));
                        active.choices = match interaction.as_ref() {
                            Some(id) => this.message_ui.slash.early_choices.remove(id),
                            None => Some(Vec::new()),
                        };
                        active.interaction = interaction;
                        cx.notify();
                    }, cx,
                );
            });
        }));
    }

    pub(crate) fn composer_command_choices(&mut self, data: &Value, cx: &mut Context<Self>) {
        if crate::wire::uint(&data["type"]) != Some(8) { return; }
        let Some(id) = crate::wire::id(&data["interaction_id"]) else { return };
        let Some(active) = self.message_ui.slash.draft.as_mut().and_then(|draft| draft.autocomplete.as_mut()) else { return };
        let choices = serde_json::from_value::<Vec<Choice>>(data["data"]["choices"].clone()).unwrap_or_default();
        if active.interaction.as_ref() == Some(&id) {
            active.choices = Some(choices);
            active.selected = 0;
            cx.notify();
        } else if active.interaction.is_none() && active.request != 0 {
            if self.message_ui.slash.early_choices.len() >= 16 { self.message_ui.slash.early_choices.clear(); }
            self.message_ui.slash.early_choices.insert(id, choices);
        }
    }

    pub(crate) fn send_composer_command(&mut self, cx: &mut Context<Self>) -> bool {
        if self.message_ui.slash.builtin_request.is_some() || self.message_ui.bulk.dialog_open() { return true; }
        let Some(draft) = self.message_ui.slash.draft.as_ref() else { return self.try_typed_builtin(cx) };
        if !draft.matches_text(self.composer.read(cx).text()) {
            self.clear_composer_command();
            return self.try_typed_builtin(cx);
        }
        if self.command_scope().as_ref() != Some(&draft.scope) || draft.busy || self.composer_retry_remaining().is_some()
            || !availability::allowed(&draft.scope.0, &draft.scope.1, &draft.command.application_id, draft.command.dm_permission) { return true; }
        let mut options = Vec::new();
        for (option, input) in draft.command.options.iter().flatten().zip(&draft.options) {
            let text = draft.option_text(&option.name, input.read(cx).text());
            if let Some(value) = option_value(option, text) {
                options.push(json!({"name":option.name, "value":value, "type":option.r#type}));
            } else if option.required == Some(true) || !text.trim().is_empty() {
                return true;
            }
        }
        if draft.command.application_id == BUILTIN {
            self.run_builtin(&draft.command.name.clone(), options, cx);
            return true;
        }
        let body = command_body(&draft.scope, &draft.command, options);
        let request = draft.request;
        let generation = self.realtime.generation;
        let sent_channel = draft.scope.1.clone();
        self.message_ui.slash.draft.as_mut().unwrap().busy = true;
        self.run_in_background(
            move |api| api.request_json::<Value>(reqwest::Method::POST, "/api/v1/interactions", &body),
            move |this, result, cx| {
                if this.realtime.generation != generation { return; }
                let same = this.message_ui.slash.draft.as_ref().is_some_and(|draft| draft.request == request);
                match result {
                    Ok(_) => {
                        if same {
                            this.clear_composer_command();
                            this.clear_message_draft(&sent_channel, cx);
                        }
                    }
                    Err(_) if same => {
                        if let Some(draft) = this.message_ui.slash.draft.as_mut() { draft.busy = false; }
                        this.toast(crate::auth::ToastKind::Error, tr("chat.message.sendFailed"), "", cx);
                    }
                    Err(_) => {}
                }
                cx.notify();
            }, cx,
        );
        cx.notify();
        true
    }
}
