use crate::{
    home::HomeView,
    i18n::{tr},
    input::{Edited, Submit, TextInput},
    rest::{
        components::app::message::text_editor_utils::use_slash_command_autocomplete::{list_commands, UseSlashCommandAutocompleteProps},
        developer::{SlashCommand, SlashCommandOption},
        message::{CommandPayload, CommandPayloadOptions, SendMessagePayload}},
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
    fn slash_parameters_render_inside_the_composer_and_tab_accepts_a_choice(cx: &mut gpui::TestAppContext) {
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
    }
}

impl HomeView {
    fn command_scope(&self) -> Option<Scope> {
        if self.editing.is_some() || self.composer_is_restricted() || !self.message_channel_permission(262144) { return None; }
        let (guild, channel) = self.open_scope()?;
        Some((guild?, channel))
    }

    pub(crate) fn refresh_composer_commands(&mut self, cx: &mut Context<Self>) {
        let Some((guild, channel)) = self.command_scope() else { return };
        let text = self.composer.read(cx).text();
        if !text.starts_with('/') || text.chars().any(char::is_whitespace) { return; }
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
                    this.message_ui.slash.commands.insert(key, (Instant::now(), commands));
                }
                cx.notify();
            }, cx,
        );
    }

    pub(super) fn composer_commands(&self, query: &str) -> Option<(bool, Vec<SlashCommand>)> {
        let (guild, _) = self.command_scope()?;
        if self.message_ui.slash.draft.is_some() { return None; }
        let commands = self.message_ui.slash.commands.get(&guild).into_iter()
            .flat_map(|(_, commands)| commands.iter())
            .filter(|command| command.name.to_lowercase().contains(query)).take(10).cloned().collect();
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
        self.composer.update(cx, |input, cx| input.set_text(&format!("/{}", command.name), cx));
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
            .w_full().min_w_0().flex().flex_wrap().items_start().gap(px(8.0)).py(px(4.0))
            .text_size(px(14.0)).line_height(px(24.0))
            .child(div().flex_none().font(crate::theme::inter(FontWeight::SEMIBOLD))
                .text_color(Theme::accent_primary_text()).child(format!("/{}", draft.command.name)));
        for (index, (option, input)) in draft.command.options.iter().flatten().zip(&draft.options).enumerate() {
            let value = input.read(cx).text();
            let visible = if !value.is_empty() { value } else if option.description.is_empty() { &option.name } else { &option.description };
            let required = option.required == Some(true);
            form = form.child(div().id(("slash-parameter", index)).relative().min_w(px(80.0)).max_w_full().min_h(px(24.0))
                .rounded(px(6.0)).border_1().border_color(if required { alpha(tw::amber_500(), 0.5) } else { Theme::border_strong() })
                .bg(if required { alpha(tw::amber_500(), 0.2) } else { alpha(Theme::surface_overlay(), 0.8) })
                .capture_key_down(cx.listener(move |this, event, window, cx| this.command_choice_key(index, event, window, cx)))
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
        Some(div().absolute().bottom(gpui::relative(1.0)).left_0().right_0().mb(px(8.0))
            .rounded(px(8.0)).border_1().border_color(Theme::border_default()).bg(Theme::surface_raised())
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
            "backspace" if draft.options[index].read(cx).text().is_empty() => {
                if index == 0 { self.cancel_slash_input(window, cx); }
                else { self.focus_command_option(index - 1, window, cx); }
            }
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
        let body = json!({
            "application_id": draft.command.application_id, "name": draft.command.name,
            "guild_id": draft.scope.0, "channel_id": draft.scope.1,
            "options": options,
        });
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
        if self.composer.read(cx).text() != format!("/{}", draft.command.name) {
            self.clear_composer_command();
            return false;
        }
        if self.command_scope().as_ref() != Some(&draft.scope) || draft.busy || self.composer_retry_remaining().is_some() { return true; }
        let mut options = Vec::new();
        for (option, input) in draft.command.options.iter().flatten().zip(&draft.options) {
            let text = input.read(cx).text();
            if let Some(value) = option_value(option, text) {
                options.push(CommandPayloadOptions { name: option.name.clone(), value, r#type: option.r#type });
            } else if option.required == Some(true) || !text.trim().is_empty() {
                return true;
            }
        }
        let (guild, channel) = draft.scope.clone();
        let mut content = format!("/{}", draft.command.name);
        for option in &options {
            content.push(' ');
            content.push_str(&value_text(&option.value));
        }
        let limit = self.composer_message_limit();
        if content.encode_utf16().count() > limit || content.len() > limit * 4 { return true; }
        let command = CommandPayload {
            name: draft.command.name.clone(), application_id: draft.command.application_id.clone(),
            options: (!options.is_empty()).then_some(options),
        };
        let request = draft.request;
        let generation = self.realtime.generation;
        let sent_channel = channel.clone();
        self.message_ui.slash.draft.as_mut().unwrap().busy = true;
        self.run_in_background(
            move |api| crate::rest::message::send_channel_message(&api, &guild, &channel, &SendMessagePayload {
                content, command: Some(command), ..Default::default()
            }),
            move |this, result, cx| {
                if this.realtime.generation != generation { return; }
                let same = this.message_ui.slash.draft.as_ref().is_some_and(|draft| draft.request == request);
                match result {
                    Ok(message) => {
                        if same {
                            this.clear_composer_command();
                            this.clear_message_draft(&sent_channel, cx);
                        }
                        if let Ok(value) = serde_json::to_value(message) {
                            this.apply(vec![crate::gateway::parse_event("message_created", value)], cx);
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
