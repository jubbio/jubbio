//! Private interaction responses remain in memory; normal responses arrive through MESSAGE_CREATE.
use super::*;
use crate::input::{Edited, Submit, TextInput};
use gpui::Entity;

pub(crate) struct Modal {
    instance: u64,
    raw: Value,
    inputs: Vec<(Value, Entity<TextInput>)>,
    errors: HashMap<String, String>,
    busy: bool,
    autofocus: bool,
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn dispatch(kind: &str, payload: Value) -> crate::gateway::GatewayEvent {
        let encoded = rmp_serde::to_vec_named(&payload).unwrap();
        crate::gateway::parse_event(kind, rmp_serde::from_slice(&encoded).unwrap())
    }

    #[gpui::test]
    fn bot_gateway_updates_the_source_and_opens_a_prefilled_modal(cx: &mut gpui::TestAppContext) {
        cx.update(|cx| {
            jubbio_ui::init(cx);
            crate::input::bind_keys(cx);
            let home = cx.new(|cx| {
                let mut home = HomeView::create(cx, false);
                home.bench_start("chat-search".into(), cx);
                home.bench = None;
                home
            });
            home.update(cx, |home, cx| {
                home.open_rows_mut().unwrap().push(Message {
                    id: "390".into(), flags: 32768, ..Default::default()
                });
                home.apply(vec![dispatch("INTERACTION_RESPONSE", json!({
                    "interaction_id": "400", "application_id": "700", "channel_id": "qa-lobby", "message_id": "390", "type": 7.0,
                    "data": {"components": [{"type": 10.0, "content": "Counter: 1"}]}
                }))], cx);
                let source = home.open_rows().unwrap().iter().find(|row| row.id == "390").unwrap();
                assert_eq!(crate::chat::message_policy::message_text(source), "Counter: 1");

                home.apply(vec![dispatch("INTERACTION_RESPONSE", json!({
                    "interaction_id": "401", "application_id": "700", "channel_id": "qa-lobby", "message_id": "390", "type": 9.0,
                    "data": {"title": "Lab", "custom_id": "modal", "components": [{"type": 1.0, "components": [
                        {"type": 4.0, "style": 2.0, "custom_id": "note", "label": "Note", "value": "Existing text", "max_length": 120.0}
                    ]}]}
                }))], cx);
                let modal = home.message_ui.components.modal.as_ref().unwrap();
                let input = modal.inputs[0].1.read(cx);
                assert!(input.is_multiline());
                assert_eq!(input.text(), "Existing text");

                home.apply(vec![dispatch("MESSAGE_UPDATE", json!({
                    "id": "390", "channel_id": "qa-lobby", "components": [{"type": 10.0, "content": "Counter: 2"}]
                }))], cx);
                let source = home.open_rows().unwrap().iter().find(|row| row.id == "390").unwrap();
                assert_eq!(crate::chat::message_policy::message_text(source), "Counter: 2");

                home.apply(vec![
                    dispatch("INTERACTION_RESPONSE", json!({"interaction_id": "410", "application_id": "700", "channel_id": "qa-lobby", "type": 5.0})),
                    dispatch("INTERACTION_RESPONSE", json!({"interaction_id": "410", "application_id": "700", "channel_id": "qa-lobby", "type": 4.0,
                        "data": {"flags": 64.0, "content": "Private answer"}})),
                    dispatch("INTERACTION_RESPONSE", json!({"interaction_id": "411", "application_id": "700", "channel_id": "qa-lobby", "message_id": "ephemeral-410", "type": 7.0,
                        "data": {"content": "Updated private answer"}})),
                ], cx);
                let rows = home.open_rows().unwrap();
                assert!(!rows.iter().any(|row| row.id == "deferred-410"));
                let private = rows.iter().find(|row| row.id == "ephemeral-410").unwrap();
                assert_eq!(private.content, "Updated private answer");
                assert_eq!(private.flags & 64, 64);
            });
        });
    }
}

use crate::chat::message_policy::patch_interaction_message as patch_message;

impl HomeView {
    pub(super) fn interaction_failure(&mut self, error: &crate::api::ApiError, cx: &mut Context<Self>) {
        self.toast(crate::auth::ToastKind::Error, crate::i18n::tr("chat.message.sendFailed"), &error.message, cx);
    }

    pub(crate) fn resolve_deferred_interaction(&mut self, channel: &str, interaction: &str) {
        let retain = |message: &Message| !message.deferred || message.interaction_id.as_deref() != Some(interaction);
        if let Some(locals) = self.message_ui.components.locals.get_mut(channel) {
            locals.retain(retain);
        }
        if self.open_rows().is_some_and(|rows| self.open_scope().is_some_and(|(_, open)| open == channel)
            && rows.iter().any(|row| !retain(row))) {
            if let Some(rows) = self.open_rows_mut() {
                rows.retain(retain);
            }
        }
    }

    pub(crate) fn message_interaction_event(&mut self, kind: &str, data: &Value, cx: &mut Context<Self>) {
        let Some(channel) = crate::wire::id(&data["channel_id"]) else {
            return;
        };
        let interaction = crate::wire::id(&data["interaction_id"]).unwrap_or_default();
        let application = crate::wire::id(&data["application_id"]);
        let response = &data["data"];
        let response_type = crate::wire::uint(&data["type"]).unwrap_or(4);
        if kind == "interaction_response" && response_type == 9 {
            if self.open_scope().is_some_and(|(_, open)| open == channel) {
                self.open_component_modal(data.clone(), cx);
            }
            return;
        }
        if kind == "interaction_response" && response_type == 7 {
            let id = crate::wire::id(&data["message_id"]);
            let update = |rows: &mut Vec<Message>| {
                let mut matching_private = rows.iter().enumerate().filter(|(_, message)| {
                    Self::message_ephemeral(message) && application.is_some() && message.application_id == application
                });
                let at = id
                    .as_ref()
                    .and_then(|id| rows.iter().position(|message| &message.id == id))
                    .or_else(|| {
                        if id.is_some() { return None; }
                        let (index, _) = matching_private.next()?;
                        matching_private.next().is_none().then_some(index)
                    });
                if let Some(index) = at {
                    patch_message(&mut rows[index], response, data);
                }
            };
            if let Some(rows) = self.message_ui.components.locals.get_mut(&channel) {
                update(rows);
            }
            if self.open_scope().is_some_and(|(_, open)| open == channel) {
                if let Some(rows) = self.open_rows_mut() {
                    update(rows);
                }
            }
            cx.notify();
            return;
        }
        let deferred = kind == "interaction_response" && response_type == 5;
        if !deferred && response_type != 4 && kind != "interaction_followup" {
            return;
        }
        let flags = crate::wire::uint(&response["flags"]).and_then(|flags| i64::try_from(flags).ok()).unwrap_or(0);
        if kind == "interaction_response" && !deferred {
            self.resolve_deferred_interaction(&channel, &interaction);
        }
        if !deferred && flags & 64 == 0 && !(kind == "interaction_followup" && data["ephemeral"] == true) {
            cx.notify();
            return;
        }
        let mut author = data["author"].clone();
        if crate::wire::id(&author["id"]).is_none() {
            author = serde_json::json!({"id": application, "username":"Bot", "display_name":"Bot"});
        }
        let author_id = crate::wire::id(&author["id"]).unwrap_or_default();
        let id = if kind == "interaction_followup" {
            format!(
                "ephemeral-followup-{interaction}-{}",
                crate::wire::id(&data["message_id"])
                    .unwrap_or_else(|| chrono::Utc::now().timestamp_millis().to_string())
            )
        } else {
            format!("{}-{interaction}", if deferred { "deferred" } else { "ephemeral" })
        };
        let message = Message {
            id,
            channel_id: channel.clone(),
            guild_id: crate::wire::id(&data["guild_id"]).unwrap_or_default(),
            author_id,
            author: serde_json::from_value(author).ok(),
            application_id: application,
            interaction_id: Some(interaction),
            interaction_metadata: data.get("interaction_metadata").cloned(),
            message_type: if deferred {
                "deferred_response"
            } else {
                "interaction_response"
            }
            .to_owned(),
            deferred,
            content: response["content"].as_str().unwrap_or_default().to_owned(),
            flags,
            ephemeral: !deferred,
            embeds: response["embeds"].clone(),
            mentions: response["mentions"].clone(),
            components: response["components"].as_array().cloned(),
            created_at: chrono::Utc::now().to_rfc3339(),
            ..Default::default()
        };
        let locals = self.message_ui.components.locals.entry(channel.clone()).or_default();
        locals.retain(|old| old.id != message.id);
        locals.push(message.clone());
        if self.open_scope().is_some_and(|(_, open)| open == channel) {
            if let Some(rows) = self.open_rows_mut() {
                rows.retain(|old| old.id != message.id);
                rows.push(message);
            }
        }
        cx.notify();
    }

    pub(crate) fn restore_local_interaction_messages(&mut self, channel: &str) {
        let locals = self
            .message_ui
            .components
            .locals
            .get(channel)
            .cloned()
            .unwrap_or_default();
        if !self.open_scope().is_some_and(|(_, open)| open == channel) {
            return;
        }
        if let Some(rows) = self.open_rows_mut() {
            for message in locals {
                if !rows.iter().any(|row| row.id == message.id) {
                    let time = chrono::DateTime::parse_from_rfc3339(&message.created_at).ok();
                    let at = time
                        .and_then(|time| {
                            rows.iter().position(|row| {
                                chrono::DateTime::parse_from_rfc3339(&row.created_at)
                                    .is_ok_and(|created| created > time)
                            })
                        })
                        .unwrap_or(rows.len());
                    rows.insert(at, message);
                }
            }
        }
    }

    pub(crate) fn dismiss_ephemeral_message(&mut self, message: &Message, cx: &mut Context<Self>) {
        if let Some(locals) = self.message_ui.components.locals.get_mut(&message.channel_id) {
            locals.retain(|row| row.id != message.id);
        }
        if let Some(rows) = self.open_rows_mut() {
            rows.retain(|row| row.id != message.id);
        }
        cx.notify();
    }

    fn open_component_modal(&mut self, raw: Value, cx: &mut Context<Self>) {
        if !raw["data"]["components"].is_array() {
            return;
        }
        self.message_ui.components.serial = self.message_ui.components.serial.wrapping_add(1);
        let instance = self.message_ui.components.serial;
        let mut inputs = Vec::new();
        for row in raw["data"]["components"].as_array().into_iter().flatten() {
            for node in row["components"].as_array().into_iter().flatten() {
                if crate::wire::uint(&node["type"]) != Some(4) || node["custom_id"].as_str().is_none() {
                    continue;
                }
                let input = cx.new(|cx| {
                    let mut input =
                        TextInput::new(node["placeholder"].as_str().unwrap_or_default().to_owned(), false, cx)
                            .with_max_len(crate::wire::uint(&node["max_length"]).unwrap_or(4000).min(4000) as usize);
                    if crate::wire::uint(&node["style"]) == Some(2) {
                        input = input.with_multiline();
                    }
                    if let Some(value) = node["value"].as_str() {
                        input.set_text(value, cx);
                    }
                    input
                });
                let id = node["custom_id"].as_str().unwrap().to_owned();
                cx.subscribe(&input, move |this, _, _: &Edited, cx| {
                    if let Some(modal) = this
                        .message_ui
                        .components
                        .modal
                        .as_mut()
                        .filter(|modal| modal.instance == instance)
                    {
                        modal.errors.remove(&id);
                        cx.notify();
                    }
                })
                .detach();
                if crate::wire::uint(&node["style"]) != Some(2) {
                    cx.subscribe(&input, move |this, _, _: &Submit, cx| {
                        if this
                            .message_ui
                            .components
                            .modal
                            .as_ref()
                            .is_some_and(|modal| modal.instance == instance)
                        {
                            this.submit_component_modal(cx);
                        }
                    })
                    .detach();
                }
                cx.subscribe(&input, |this, _, _: &crate::input::Cancel, cx| {
                    this.dismiss_component_modal(cx);
                })
                .detach();
                inputs.push((node.clone(), input));
            }
        }
        self.message_ui.components.popup = None;
        self.open_menu = None;
        self.message_ui.emoji_picker = None;
        self.message_ui.components.modal = Some(Modal {
            instance,
            raw,
            inputs,
            errors: HashMap::new(),
            busy: false,
            autofocus: true,
        });
        cx.notify();
    }

    fn submit_component_modal(&mut self, cx: &mut Context<Self>) {
        use crate::rest::components::app::interaction_modal::*;
        let Some(modal) = self.message_ui.components.modal.as_mut().filter(|modal| !modal.busy) else {
            return;
        };
        modal.errors.clear();
        let mut fields = HashMap::new();
        for (node, input) in &modal.inputs {
            let value = input.read(cx).text().to_owned();
            let count = value.encode_utf16().count();
            let id = node["custom_id"].as_str().unwrap().to_owned();
            let error = if node["required"] != false && value.is_empty() {
                Some(crate::i18n::tr("interactionModal.required").to_owned())
            } else if let Some(min) = crate::wire::uint(&node["min_length"]).filter(|&min| (count as u64) < min) {
                Some(crate::i18n::format(
                    "interactionModal.minLength",
                    &[("count", &min.to_string())],
                ))
            } else if let Some(max) = crate::wire::uint(&node["max_length"]).filter(|&max| count as u64 > max) {
                Some(crate::i18n::format(
                    "interactionModal.maxLength",
                    &[("count", &max.to_string())],
                ))
            } else {
                None
            };
            if let Some(error) = error {
                modal.errors.insert(id.clone(), error);
            }
            fields.insert(id, value);
        }
        if !modal.errors.is_empty() {
            cx.notify();
            return;
        }
        let mut components = Vec::new();
        for row in modal.raw["data"]["components"].as_array().into_iter().flatten() {
            let inputs = row["components"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|node| {
                    Some(ModalSubmitTextInput {
                        kind: TextInputType::TextInput,
                        custom_id: node["custom_id"].as_str()?.to_owned(),
                        value: fields.get(node["custom_id"].as_str()?)?.clone(),
                    })
                })
                .collect();
            components.push(ModalSubmitComponent {
                kind: ActionRowType::ActionRow,
                components: inputs,
            });
        }
        let input = ModalSubmitRequest {
            interaction_id: crate::wire::id(&modal.raw["interaction_id"]),
            application_id: crate::wire::id(&modal.raw["application_id"]).unwrap_or_default(),
            custom_id: modal.raw["data"]["custom_id"].as_str().unwrap_or_default().to_owned(),
            guild_id: crate::wire::id(&modal.raw["guild_id"]),
            channel_id: crate::wire::id(&modal.raw["channel_id"]).unwrap_or_default(),
            components,
        };
        modal.busy = true;
        let instance = modal.instance;
        self.run_in_background(
            move |api| submit_modal(&api, &input),
            move |this, result, cx| {
                if let Err(error) = &result {
                    this.interaction_failure(error, cx);
                }
                if let Some(modal) = this
                    .message_ui
                    .components
                    .modal
                    .as_mut()
                    .filter(|modal| modal.instance == instance)
                {
                    modal.busy = false;
                    if result.is_ok() {
                        this.message_ui.components.modal = None;
                    }
                }
                cx.notify();
            },
            cx,
        );
        cx.notify();
    }

    pub(crate) fn dismiss_component_modal(&mut self, cx: &mut Context<Self>) -> bool {
        if self.message_ui.components.modal.take().is_some() {
            cx.notify();
            return true;
        }
        false
    }

    pub(crate) fn message_component_modal(
        &mut self,
        window: &mut gpui::Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        if let Some(modal) = self.message_ui.components.modal.as_mut() {
            if modal.autofocus {
                if let Some((_, input)) = modal.inputs.first() {
                    input.read(cx).focus(window);
                }
                modal.autofocus = false;
            }
        }
        let modal = self.message_ui.components.modal.as_ref()?;
        let mut body = div()
            .id("interaction-modal-fields")
            .max_h(px(480.0))
            .overflow_y_scroll()
            .p(px(16.0));
        let mut fields = div().flex().flex_col().gap(px(16.0));
        for (index, (node, input)) in modal.inputs.iter().enumerate() {
            let id = node["custom_id"].as_str().unwrap_or_default();
            fields = fields.child(
                crate::ui::Field::new(("interaction-field", index), input)
                    .label(node["label"].as_str().unwrap_or_default().to_owned())
                    .when(node["required"] != false, |field| field.required())
                    .box_height(if crate::wire::uint(&node["style"]) == Some(2) { 96.0 } else { 40.0 })
                    .error(modal.errors.get(id).cloned().unwrap_or_default()),
            );
        }
        body = body.child(fields);
        let view = cx.entity().downgrade();
        let footer = crate::ui::dialog::dialog_footer()
            .px(px(16.0))
            .py(px(12.0))
            .gap(px(8.0))
            .child(
                crate::ui::DialogButton::new("interaction-modal-cancel", crate::i18n::tr("interactionModal.cancel"))
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.dismiss_component_modal(cx);
                    })),
            )
            .child(
                crate::ui::DialogButton::new(
                    "interaction-modal-submit",
                    crate::i18n::tr(if modal.busy {
                        "interactionModal.submitting"
                    } else {
                        "interactionModal.submit"
                    }),
                )
                .primary()
                .busy(modal.busy)
                .on_click(cx.listener(|this, _, _, cx| this.submit_component_modal(cx))),
            );
        Some(
            crate::ui::Dialog::new("interaction-modal")
                .plain()
                .max_width(450.0)
                .priority(240)
                .on_dismiss(move |_, cx| {
                    let _ = view.update(cx, |this, cx| {
                        this.dismiss_component_modal(cx);
                    });
                })
                .child(
                    crate::ui::dialog::dialog_header().child(crate::ui::dialog::dialog_title(
                        SharedString::from(modal.raw["data"]["title"].as_str().unwrap_or_default().to_owned()),
                        18.0,
                    )),
                )
                .child(body)
                .child(footer)
                .into_any_element(),
        )
    }
}
