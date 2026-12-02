use crate::{
    home::HomeView,
    i18n::{tr},
    input::{Edited, Submit, TextInput},
    rest::{
        components::app::message::text_editor_utils::use_slash_command_autocomplete::{list_commands, UseSlashCommandAutocompleteProps},
        developer::{SlashCommand, SlashCommandOption},
        message::{CommandPayload, CommandPayloadOptions, SendMessagePayload}},
    theme::Theme,
    ui::{Btn, BtnKind, Field, Select}};
use gpui::{div, prelude::*, px, AnyElement, Context, Entity, SharedString, Window};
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
        for (index, option) in command.options.iter().flatten().enumerate() {
            let placeholder = if option.description.is_empty() { &option.name } else { &option.description }.clone();
            let input = cx.new(|cx| TextInput::new(placeholder, false, cx));
            cx.subscribe(&input, move |this, _, _: &Edited, cx| {
                this.debounce_command_choice(index, cx);
                cx.notify();
            }).detach();
            cx.subscribe(&input, |this, _, _: &Submit, cx| { this.send_composer_command(cx); }).detach();
            options.push(input);
        }
        self.composer.update(cx, |input, cx| input.set_text(&format!("/{}", command.name), cx));
        if let Some(input) = options.first() { input.read(cx).focus(window); }
        self.message_ui.slash.draft = Some(Draft {
            scope, command, options, busy: false, request: crate::navigation::next_request_epoch(), autocomplete: None, debounce: None,
        });
        cx.notify();
    }

    pub(super) fn composer_command_layer(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let draft = self.message_ui.slash.draft.as_ref()?;
        if self.command_scope().as_ref() != Some(&draft.scope) || draft.options.is_empty() { return None; }
        let mut form = div().w_full().flex().flex_wrap().items_start().gap(px(8.0)).p(px(8.0))
            .border_t_1().border_color(Theme::border_subtle());
        for (index, (option, input)) in draft.command.options.iter().flatten().zip(&draft.options).enumerate() {
            if let Some(choices) = option.choices.as_ref().filter(|choices| !choices.is_empty()) {
                let value = input.read(cx).text();
                let view = cx.entity();
                let mut select = Select::new(("slash-param-choice", index), (!value.is_empty()).then(|| SharedString::from(value.to_owned())))
                    .placeholder(option.name.clone()).disabled(draft.busy)
                    .on_change(move |value, _, cx| view.update(cx, |this, cx| this.set_command_choice(index, value.as_str(), cx)));
                for choice in choices {
                    if let Ok(value) = serde_json::to_value(&choice.value) {
                        select = select.option(value_text(&value), choice.name.clone());
                    }
                }
                form = form.child(select);
            } else {
                let field = Field::new(("slash-parameter-input", index), input).label(option.name.clone()).box_height(32.0);
                form = form.child(div().id(("slash-parameter", index)).w(px(152.0))
                    .capture_key_down(cx.listener(move |this, event, window, cx| this.command_choice_key(index, event, window, cx)))
                    .child(if option.required == Some(true) { field.required() } else { field }));
            }
        }
        if let Some(active) = &draft.autocomplete {
            let index = active.index;
            let mut suggestions = div().w_full().flex().flex_wrap().gap(px(4.0));
            if let Some(choices) = &active.choices {
                if choices.is_empty() { suggestions = suggestions.child(tr("chat.noSuggestionsFound")); }
                for (at, choice) in choices.iter().enumerate() {
                    let value = value_text(&choice.value);
                    suggestions = suggestions.child(Btn::new(("slash-suggestion", at), choice.name.clone()).height(30.0)
                        .kind(if at == active.selected { BtnKind::Default } else { BtnKind::Secondary })
                        .on_click(cx.listener(move |this, _, window, cx| {
                            this.set_command_choice(index, &value, cx);
                            this.focus_command_option(index, window, cx);
                        })));
                }
            } else {
                suggestions = suggestions.child(tr("chat.loadingSuggestions"));
            }
            form = form.child(suggestions);
        }
        Some(form.into_any_element())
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
        let Some(active) = self.message_ui.slash.draft.as_mut().and_then(|draft| draft.autocomplete.as_mut()).filter(|active| active.index == index) else { return };
        let Some(choices) = active.choices.as_ref().filter(|choices| !choices.is_empty()) else { return };
        match event.keystroke.key.as_str() {
            "down" => active.selected = (active.selected + 1) % choices.len(),
            "up" => active.selected = (active.selected + choices.len() - 1) % choices.len(),
            "enter" | "tab" => {
                let value = value_text(&choices[active.selected].value);
                self.set_command_choice(index, &value, cx);
                self.focus_command_option(index, window, cx);
            }
            _ => return,
        }
        cx.stop_propagation();
        cx.notify();
    }

    fn debounce_command_choice(&mut self, index: usize, cx: &mut Context<Self>) {
        let Some(draft) = self.message_ui.slash.draft.as_mut() else { return };
        let Some(option) = draft.command.options.as_ref().and_then(|options| options.get(index)) else { return };
        if draft.busy || option.autocomplete != Some(true) { return; }
        draft.autocomplete = None;
        draft.debounce = None;
        let value = draft.options[index].read(cx).text().to_owned();
        if value.is_empty() { return; }
        let request = crate::navigation::next_request_epoch();
        draft.autocomplete = Some(Autocomplete { index, request, interaction: None, choices: None, selected: 0 });
        let body = json!({
            "application_id": draft.command.application_id, "name": draft.command.name,
            "guild_id": draft.scope.0, "channel_id": draft.scope.1,
            "options": [{ "name": option.name, "type": option.r#type, "value": value, "focused": true }],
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
        if data["type"] != 8 { return; }
        let Some(id) = crate::wire::id(&data["interaction_id"]) else { return };
        let Some(active) = self.message_ui.slash.draft.as_mut().and_then(|draft| draft.autocomplete.as_mut()) else { return };
        let choices = serde_json::from_value::<Vec<Choice>>(data["data"]["choices"].clone()).unwrap_or_default();
        if active.interaction.as_ref() == Some(&id) {
            active.choices = Some(choices);
            active.selected = 0;
            cx.notify();
        } else if active.interaction.is_none() {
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
