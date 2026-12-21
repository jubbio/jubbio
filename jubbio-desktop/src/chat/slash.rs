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

#[derive(Default)]
pub(super) struct State {
    commands: HashMap<String, (Instant, Vec<SlashCommand>)>,
    fetching: HashSet<String>,
    draft: Option<Draft>,
    early_choices: HashMap<String, Vec<Choice>>,
}

struct Draft {
    scope: Scope,
    command: SlashCommand,
    options: Vec<Entity<TextInput>>,
    busy: bool,
    request: u64,
    autocomplete: Option<Autocomplete>,
    debounce: Option<gpui::Task<()>>,
}

impl Draft {
    fn matches_text(&self, text: &str) -> bool {
        text.strip_prefix('/') == Some(self.command.name.as_str())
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
}

fn command_leaves(mut commands: Vec<SlashCommand>) -> Vec<SlashCommand> {
    // Keep keyboard and mouse indices in the same bot order, including subcommands.
    commands.sort_by(|a, b| a.application_id.cmp(&b.application_id));
    let mut leaves = Vec::new();
    for command in commands {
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
    let mut command = commands.iter().find(|c| c.id == id && c.name == root)?.clone();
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
        Some((guild?, channel))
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
        if self.message_ui.slash.commands.get(&guild).is_some_and(|(at, _)| at.elapsed() < Duration::from_secs(60))
            || !self.message_ui.slash.fetching.insert(guild.clone()) { return; }
        let generation = self.realtime.generation;
        let key = guild.clone();
        self.run_in_background(
            move |api| list_commands(&api, &UseSlashCommandAutocompleteProps {
                guild_id: Some(guild), channel_id: Some(channel), enabled: Some(true),
            }),
            move |this, commands, cx| {
                if this.realtime.generation != generation { return; }
                this.message_ui.slash.fetching.remove(&key);
                if let Ok(commands) = commands {
                    this.message_ui.slash.commands.insert(key, (Instant::now(), command_leaves(commands)));
                }
                cx.notify();
            }, cx,
        );
    }

    pub(super) fn is_inline_command(&self, text: &str) -> bool {
        self.message_ui.slash.draft.as_ref().is_some_and(|draft| draft.options.is_empty() && draft.matches_text(text))
    }

    pub(super) fn composer_commands(&self, query: &str) -> Option<(bool, Vec<SlashCommand>)> {
        let (guild, _) = self.command_scope()?;
        if self.message_ui.slash.draft.is_some() { return None; }
        let commands = self.message_ui.slash.commands.get(&guild).into_iter()
            .flat_map(|(_, commands)| commands.iter())
            .filter(|command| command.name.to_lowercase().contains(query)).cloned().collect();
        Some((self.message_ui.slash.fetching.contains(&guild), commands))
    }

    pub(crate) fn clear_composer_command(&mut self) {
        self.message_ui.slash.draft = None;
        self.message_ui.slash.early_choices.clear();
    }

    pub(super) fn choose_composer_command(&mut self, command: SlashCommand, window: &mut Window, cx: &mut Context<Self>) {
        let Some(scope) = self.command_scope() else { return };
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
            scope, command, options, busy: false, request, autocomplete: None, debounce: None,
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
                    let value = value_text(&choice.value);
                    suggestions = suggestions.child(div().id(("slash-suggestion", at)).min_h(px(30.0)).px(px(12.0)).py(px(6.0))
                        .rounded(px(8.0)).cursor_pointer().hover(|s| s.bg(Theme::interactive_muted()))
                        .when(at == active.selected, |row| row.bg(Theme::accent_subtle()).text_color(Theme::accent_primary_text()))
                        .child(choice.name.clone())
                        .on_mouse_down(gpui::MouseButton::Left, |_, _, cx| cx.stop_propagation())
                        .on_click(cx.listener(move |this, _, window, cx| {
                            this.set_command_choice(index, &value, cx);
                            this.focus_command_option(index, window, cx);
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

    fn set_command_choice(&mut self, index: usize, value: &str, cx: &mut Context<Self>) {
        let Some(draft) = self.message_ui.slash.draft.as_mut() else { return };
        if draft.busy { return; }
        if let Some(input) = draft.options.get(index) { input.update(cx, |input, cx| input.set_text(value, cx)); }
        draft.autocomplete = None;
        draft.debounce = None;
        cx.notify();
    }

    fn command_choice_key(&mut self, index: usize, event: &gpui::KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let Some(draft) = self.message_ui.slash.draft.as_mut() else { return };
        let key = event.keystroke.key.as_str();
        let shift = event.keystroke.modifiers.shift;
        if let Some(active) = draft.autocomplete.as_mut().filter(|active| active.index == index) {
            if let Some(choices) = active.choices.as_ref().filter(|choices| !choices.is_empty()) {
                match key {
                    "up" | "down" => {
                        let step = if key == "up" { choices.len() - 1 } else { 1 };
                        active.selected = (active.selected + step) % choices.len();
                        active.scroll.scroll_to_item(active.selected);
                        cx.stop_propagation();
                        cx.notify();
                        return;
                    }
                    "enter" | "tab" if !shift => {
                        let value = value_text(&choices[active.selected].value);
                        self.set_command_choice(index, &value, cx);
                        if key == "tab" { self.focus_command_option(index + 1, window, cx); }
                        cx.stop_propagation();
                        return;
                    }
                    _ => {}
                }
            }
        }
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
                    .then(|| Choice { name: choice.name.clone(), value })
            }).collect();
            draft.autocomplete = Some(Autocomplete {
                index, request: 0, interaction: None, choices: Some(choices), selected: 0, scroll: gpui::ScrollHandle::new(),
            });
            return;
        }
        if option.autocomplete != Some(true) { return; }
        if value.is_empty() { return; }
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
        draft.debounce = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(Duration::from_millis(300)).await;
            let _ = this.update(cx, |this, cx| {
                if this.realtime.generation != generation { return; }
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
        let Some(draft) = self.message_ui.slash.draft.as_ref() else { return false };
        if !draft.matches_text(self.composer.read(cx).text()) {
            self.clear_composer_command();
            return false;
        }
        if self.command_scope().as_ref() != Some(&draft.scope) || draft.busy || self.composer_retry_remaining().is_some() { return true; }
        let mut options = Vec::new();
        for (option, input) in draft.command.options.iter().flatten().zip(&draft.options) {
            let text = input.read(cx).text();
            if let Some(value) = option_value(option, text) {
                options.push(json!({"name":option.name, "value":value, "type":option.r#type}));
            } else if option.required == Some(true) || !text.trim().is_empty() {
                return true;
            }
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
