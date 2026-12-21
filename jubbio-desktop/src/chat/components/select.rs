use super::*;
use crate::input::{Submit, TextInput};
use gpui::{Bounds, Entity, Pixels, ScrollHandle, Window};
use std::{cell::Cell, rc::Rc};

pub(crate) struct Popup {
    instance: u64,
    revision: u64,
    message: Message,
    node: Value,
    key: String,
    search: Entity<TextInput>,
    options: Vec<Value>,
    loading: bool,
    error: bool,
    trigger: Rc<Cell<Option<Bounds<Pixels>>>>,
    scroll: ScrollHandle,
}

impl HomeView {
    pub(super) fn message_component_select(
        &mut self,
        message: &Message,
        node: &Value,
        key: String,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let cache = &mut self.message_ui.components;
        cache.cache_usage = cache.cache_usage.wrapping_add(1);
        if cache.choices.len() >= 128 && !cache.choices.contains_key(&key) {
            let oldest = cache
                .choices
                .iter()
                .filter(|(id, _)| {
                    !cache.pending.contains(*id) && !cache.popup.as_ref().is_some_and(|popup| &popup.key == *id)
                })
                .min_by_key(|(_, choice)| choice.used)
                .map(|(id, _)| id.clone());
            if let Some(oldest) = oldest {
                cache.choices.remove(&oldest);
            }
        }
        let used = cache.cache_usage;
        let state = self.message_ui.components.choices.entry(key.clone()).or_default();
        state.used = used;
        if state.snapshot != *node {
            state.snapshot = node.clone();
            state.selected = if let Some(options) = node["options"].as_array() {
                options
                    .iter()
                    .filter(|option| option["default"] == true)
                    .filter_map(|option| option["value"].as_str().map(str::to_owned))
                    .collect()
            } else {
                node["default_values"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter_map(|value| crate::wire::id(&value["id"]))
                    .collect()
            };
            for option in node["options"].as_array().into_iter().flatten() {
                if let (Some(value), Some(label)) = (option["value"].as_str(), option["label"].as_str()) {
                    state.labels.insert(value.to_owned(), label.to_owned());
                }
            }
        }
        let label = match state.selected.as_slice() {
            [] => node["placeholder"]
                .as_str()
                .map(str::to_owned)
                .unwrap_or_else(|| crate::i18n::tr("messageComponents.selectPlaceholder").to_owned()),
            [one] => state.labels.get(one).cloned().unwrap_or_else(|| one.clone()),
            values => crate::i18n::format(
                "messageComponents.selectedCount",
                &[("count", &values.len().to_string())],
            ),
        };
        let label_color = if state.selected.is_empty() {
            Theme::text_tertiary()
        } else {
            Theme::text_secondary()
        };
        let selected_emoji = match state.selected.as_slice() {
            [value] => node["options"]
                .as_array()
                .and_then(|options| {
                    options
                        .iter()
                        .find(|option| option["value"].as_str() == Some(value.as_str()))
                })
                .and_then(|option| option.get("emoji")),
            _ => None,
        };
        let selected_emoji = selected_emoji.and_then(|emoji| self.component_option_emoji(emoji, cx));
        let disabled =
            self.message_ui.read_only || node["disabled"] == true || self.message_ui.components.pending.contains(&key);
        let (message, node) = (message.clone(), node.clone());
        let anchor = self
            .message_ui
            .components
            .popup
            .as_ref()
            .filter(|popup| popup.key == key)
            .map(|popup| popup.trigger.clone());
        let open = anchor.is_some();
        div()
            .id(SharedString::from(key.clone()))
            .debug_selector({
                let key = key.clone();
                move || format!("component-select-trigger-{key}")
            })
            .relative()
            .press_scale(false)
            .when_some(anchor, |trigger, anchor| {
                trigger.child(
                    gpui::canvas(
                        move |bounds, window, _| {
                            let bounds = bounds.dilate(px(1.0));
                            let visible = bounds.intersect(&window.content_mask().bounds);
                            if visible.size.width > px(0.0) && visible.size.height > px(0.0) {
                                anchor.set(Some(bounds));
                            }
                        },
                        |_, _, _, _| {},
                    )
                    .absolute()
                    .inset_0(),
                )
            })
            .w_full()
            .max_w(px(400.0))
            .min_w_0()
            .px(px(12.0))
            .py(px(8.0))
            .rounded(px(6.0))
            .border_1()
            .border_color(Theme::border_default())
            .bg(if open {
                Theme::surface_inset()
            } else {
                Theme::surface_overlay()
            })
            .flex()
            .items_center()
            .gap(px(8.0))
            .text_size(px(14.0))
            .line_height(px(20.0))
            .text_color(label_color)
            .when(disabled, |button| button.opacity(0.5))
            .when(!disabled, |button| {
                button.cursor_pointer().hover(|style| style.bg(Theme::surface_inset()))
            })
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .items_center()
                    .gap(px(8.0))
                    .children(selected_emoji)
                    .child(div().min_w_0().truncate().child(SharedString::from(label))),
            )
            .child(
                icon(
                    if open {
                        "icons/lucide-chevron-up.svg"
                    } else {
                        "icons/lucide-chevron-down.svg"
                    },
                    16.0,
                    Theme::text_tertiary(),
                )
                .flex_none(),
            )
            .when(!disabled, |button| {
                button.on_click(cx.listener(move |this, _: &gpui::ClickEvent, window, cx| {
                    cx.stop_propagation();
                    if open {
                        this.message_ui.components.popup = None;
                        cx.notify();
                    } else {
                        this.open_message_component_select(message.clone(), node.clone(), key.clone(), window, cx);
                    }
                }))
            })
            .into_any_element()
    }

    fn component_option_emoji(&mut self, emoji: &Value, cx: &mut Context<Self>) -> Option<AnyElement> {
        if let Some(id) = crate::wire::id(&emoji["id"]) {
            let url = super::super::emoji::guild_emoji_url(&id, emoji["animated"] == true);
            let image = self.images.get_playing(&url, 20, true, cx)?;
            return Some(
                crate::media::picture(image, format!("component-emoji-{id}"))
                    .size(px(20.0))
                    .flex_none()
                    .into_any_element(),
            );
        }
        let name = emoji["name"].as_str().filter(|name| !name.is_empty())?;
        Some(
            div()
                .flex_none()
                .text_size(px(16.0))
                .child(SharedString::from(super::super::emoji::parse_shortcodes(name)))
                .into_any_element(),
        )
    }

    fn open_message_component_select(
        &mut self,
        message: Message,
        node: Value,
        key: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.message_ui.components.serial = self.message_ui.components.serial.wrapping_add(1);
        let instance = self.message_ui.components.serial;
        let search = cx
            .new(|cx| TextInput::new(crate::i18n::tr("messageComponents.searchOptions"), false, cx).with_max_len(100));
        cx.subscribe(&search, move |this, _, _: &Submit, cx| {
            if this
                .message_ui
                .components
                .popup
                .as_ref()
                .is_some_and(|popup| popup.instance == instance)
            {
                this.load_message_component_options(cx);
            }
        })
        .detach();
        cx.subscribe(&search, |this, _, _: &crate::input::Cancel, cx| {
            this.message_ui.components.popup = None;
            cx.notify();
        })
        .detach();
        let dynamic = crate::wire::uint(&node["type"]) != Some(3);
        let options = node["options"].as_array().cloned().unwrap_or_default();
        self.message_ui.components.popup = Some(Popup {
            instance,
            revision: 0,
            message,
            node,
            key,
            search: search.clone(),
            options,
            loading: false,
            error: false,
            trigger: Rc::default(),
            scroll: ScrollHandle::new(),
        });
        if dynamic {
            search.read(cx).focus(window);
            self.load_message_component_options(cx);
        }
        cx.notify();
    }

    fn load_message_component_options(&mut self, cx: &mut Context<Self>) {
        let Some(popup) = self.message_ui.components.popup.as_mut() else {
            return;
        };
        let kind = crate::wire::uint(&popup.node["type"]).unwrap_or(3);
        let query = popup.search.read(cx).text().trim().to_owned();
        if kind == 3
            || popup.message.guild_id.is_empty()
            || matches!(kind, 5 | 7) && !query.is_empty() && query.chars().count() < 3
        {
            return;
        }
        popup.revision = popup.revision.wrapping_add(1);
        let (instance, revision) = (popup.instance, popup.revision);
        popup.loading = true;
        popup.error = false;
        popup.options.clear();
        let (guild, channel, node) = (
            popup.message.guild_id.clone(),
            popup.message.channel_id.clone(),
            popup.node.clone(),
        );
        self.run_in_background(
            move |api| load_options(&api, kind, &guild, &channel, &query, &node),
            move |this, result, cx| {
                if let Some(popup) = this
                    .message_ui
                    .components
                    .popup
                    .as_mut()
                    .filter(|popup| popup.instance == instance && popup.revision == revision)
                {
                    popup.loading = false;
                    match result {
                        Ok(options) => {
                            let choices = this.message_ui.components.choices.entry(popup.key.clone()).or_default();
                            for option in &options {
                                if let (Some(value), Some(label)) = (option["value"].as_str(), option["label"].as_str())
                                {
                                    choices.labels.insert(value.to_owned(), label.to_owned());
                                }
                            }
                            popup.options = options;
                            popup.scroll.set_offset(gpui::point(px(0.), px(0.)));
                        }
                        Err(_) => popup.error = true,
                    }
                }
                cx.notify();
            },
            cx,
        );
        cx.notify();
    }

    fn choose_message_component_option(&mut self, value: String, cx: &mut Context<Self>) {
        let Some(popup) = self.message_ui.components.popup.as_ref() else {
            return;
        };
        if popup.node["disabled"] == true || self.message_ui.components.pending.contains(&popup.key) {
            return;
        }
        let (key, node, message) = (popup.key.clone(), popup.node.clone(), popup.message.clone());
        let min = crate::wire::uint(&node["min_values"]).unwrap_or(1) as usize;
        let max = crate::wire::uint(&node["max_values"]).unwrap_or(1).clamp(1, 25) as usize;
        let choices = self.message_ui.components.choices.entry(key.clone()).or_default();
        let previous = choices.selected.clone();
        let snapshot = choices.snapshot.clone();
        if max == 1 {
            choices.selected = vec![value];
            self.message_ui.components.popup = None;
        } else if let Some(index) = choices.selected.iter().position(|selected| *selected == value) {
            choices.selected.remove(index);
        } else {
            if choices.selected.len() >= max {
                choices.selected.remove(0);
            }
            choices.selected.push(value);
        }
        let values = choices.selected.clone();
        if values.len() < min {
            cx.notify();
            return;
        }
        let Ok(kind) = crate::rest::components::app::message::message_components::SelectType::try_from(
            crate::wire::uint(&node["type"]).unwrap_or(3) as u8,
        ) else {
            return;
        };
        let input = crate::rest::components::app::message::message_components::SelectInteraction {
            target: component_target(&message, &node),
            component_type: kind,
            values,
        };
        self.message_ui.components.pending.insert(key.clone());
        self.run_in_background(
            move |api| crate::rest::components::app::message::message_components::choose_select_option(&api, &input),
            move |this, result, cx| {
                this.message_ui.components.pending.remove(&key);
                if let Err(error) = result {
                    if let Some(choice) = this.message_ui.components.choices.get_mut(&key).filter(|choice| choice.snapshot == snapshot) {
                        choice.selected = previous;
                    }
                    this.interaction_failure(&error, cx);
                }
                cx.notify();
            },
            cx,
        );
        cx.notify();
    }

    pub(crate) fn message_component_popup(&mut self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let popup = self.message_ui.components.popup.as_ref()?;
        let (instance, trigger, node, search, options, busy, error, guild, key, scroll) = (
            popup.instance,
            popup.trigger.clone(),
            popup.node.clone(),
            popup.search.clone(),
            popup.options.clone(),
            popup.loading,
            popup.error,
            popup.message.guild_id.clone(),
            popup.key.clone(),
            popup.scroll.clone(),
        );
        let dynamic = crate::wire::uint(&node["type"]) != Some(3);
        let selected = self
            .message_ui
            .components
            .choices
            .get(&key)
            .map(|choices| choices.selected.clone())
            .unwrap_or_default();
        let pending = self.message_ui.components.pending.contains(&key);
        let view = cx.entity().downgrade();
        let mut content = div()
            .debug_selector(|| "component-select-popup".into())
            .max_h(px(300.0))
            .flex()
            .flex_col()
            .py(px(4.0))
            .rounded(px(6.0))
            .border_1()
            .border_color(Theme::border_default())
            .bg(alpha(Theme::surface_overlay(), 1.0))
            .shadow_xl()
            .overflow_hidden();
        if dynamic && !guild.is_empty() {
            content = content.child(
                div()
                    .flex_none()
                    .px(px(8.0))
                    .pt(px(4.0))
                    .pb(px(8.0))
                    .child(
                        div()
                            .id("component-option-search")
                            .flex()
                            .items_center()
                            .min_h(px(34.0))
                            .px(px(8.0))
                            .rounded(px(4.0))
                            .border_1()
                            .border_color(Theme::border_default())
                            .focus(|style| style.border_color(Theme::interactive_active()))
                            .track_focus(&gpui::Focusable::focus_handle(search.read(cx), cx))
                            .bg(Theme::surface_inset())
                            .child(search.clone()),
                    )
                    .child(
                        div()
                            .mt(px(4.0))
                            .text_size(px(11.0))
                            .text_color(Theme::text_tertiary())
                            .child(SharedString::from(crate::i18n::tr(
                                if matches!(crate::wire::uint(&node["type"]), Some(5 | 7)) {
                                    "messageComponents.memberSearchHint"
                                } else {
                                    "messageComponents.searchHint"
                                },
                            ))),
                    ),
            );
        }
        if busy {
            content = content.child(
                div()
                    .px(px(12.0))
                    .py(px(8.0))
                    .flex()
                    .items_center()
                    .gap(px(8.0))
                    .text_size(px(12.0))
                    .text_color(Theme::text_tertiary())
                    .child(crate::ui::spinner(
                        "component-options-loading",
                        16.0,
                        Theme::text_tertiary(),
                    ))
                    .child(crate::i18n::tr("messageComponents.loadingOptions")),
            );
        } else if error {
            content = content.child(
                div()
                    .id("component-options-retry")
                    .px(px(12.0))
                    .py(px(8.0))
                    .cursor_pointer()
                    .text_size(px(12.0))
                    .child(SharedString::from(crate::i18n::tr("messageComponents.retryOptions")))
                    .on_click(cx.listener(|this, _, _, cx| this.load_message_component_options(cx))),
            );
        } else if options.is_empty() {
            content = content.child(
                div()
                    .px(px(12.0))
                    .py(px(8.0))
                    .text_size(px(12.0))
                    .text_color(Theme::text_tertiary())
                    .child(SharedString::from(crate::i18n::tr(if dynamic && guild.is_empty() {
                        "messageComponents.guildRequired"
                    } else {
                        "messageComponents.noOptions"
                    }))),
            );
        } else {
            let rows = div()
                .id("component-options")
                .min_h_0()
                .overflow_y_scroll()
                .track_scroll(&scroll)
                .children(options.iter().enumerate().map(|(index, option)| {
                    let value = option["value"].as_str().unwrap_or_default().to_owned();
                    div()
                        .id(("component-option", index))
                        .w_full()
                        .press_scale(false)
                        .px(px(12.0))
                        .py(px(8.0))
                        .flex()
                        .items_start()
                        .gap(px(12.0))
                        .when(selected.contains(&value), |row| {
                            row.bg(alpha(Theme::surface_inset(), 0.5))
                        })
                        .when(!pending, |row| {
                            row.cursor_pointer().hover(|style| style.bg(Theme::surface_inset()))
                        })
                        .children(
                            option
                                .get("emoji")
                                .and_then(|emoji| self.component_option_emoji(emoji, cx))
                                .map(|emoji| div().mt(px(2.0)).flex_none().child(emoji)),
                        )
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .flex()
                                .flex_col()
                                .child(
                                    div()
                                        .text_size(px(14.0))
                                        .line_height(px(20.0))
                                        .text_color(Theme::text_secondary())
                                        .child(SharedString::from(
                                            option["label"].as_str().unwrap_or_default().to_owned(),
                                        )),
                                )
                                .children(option["description"].as_str().filter(|value| !value.is_empty()).map(
                                    |text| {
                                        div()
                                            .mt(px(2.0))
                                            .text_size(px(12.0))
                                            .line_height(px(16.0))
                                            .text_color(Theme::text_tertiary())
                                            .child(SharedString::from(text.to_owned()))
                                    },
                                )),
                        )
                        .when(selected.contains(&value), |row| {
                            row.child(div().mt(px(2.0)).flex_none().child(icon(
                                "icons/lucide-check.svg",
                                16.0,
                                tw::emerald_400(),
                            )))
                        })
                        .when(!pending, |row| {
                            row.on_click(cx.listener(move |this, _, _, cx| {
                                cx.stop_propagation();
                                this.choose_message_component_option(value.clone(), cx);
                            }))
                        })
                }));
            content = content.child(rows);
        }
        // Resolve the trigger after the virtual list has laid out this frame's rows.
        trigger.set(None);
        let portal = gpui::canvas(
            move |_, window, cx| {
                let trigger = trigger.take()?;
                let mut element = crate::ui::popover(trigger.origin)
                    .above_trigger(trigger, px(4.0))
                    .width(trigger.size.width)
                    .bare()
                    .defer(false)
                    .on_dismiss(move |_, cx| {
                        let _ = view.update(cx, |this, cx| {
                            if this
                                .message_ui
                                .components
                                .popup
                                .as_ref()
                                .is_some_and(|popup| popup.instance == instance)
                            {
                                this.message_ui.components.popup = None;
                                cx.notify();
                            }
                        });
                    })
                    .child(content)
                    .into_any_element();
                element.prepaint_as_root(
                    gpui::Point::default(),
                    gpui::size(gpui::AvailableSpace::MinContent, gpui::AvailableSpace::MinContent),
                    window,
                    cx,
                );
                Some(element)
            },
            |_, element, window, cx| {
                if let Some(mut element) = element {
                    element.paint(window, cx);
                }
            },
        )
        .absolute();
        Some(gpui::deferred(portal).with_priority(20).into_any_element())
    }
}

fn load_options(
    api: &crate::app_api::AppApi,
    kind: u64,
    guild: &str,
    channel: &str,
    query: &str,
    node: &Value,
) -> Result<Vec<Value>, crate::api::ApiError> {
    let mut options = Vec::new();
    if matches!(kind, 5 | 7) {
        let members = if !query.is_empty() {
            crate::rest::guilds::search_guild_members(api, guild, query, None)?
        } else {
            crate::rest::guilds::get_guild_members(
                api,
                guild,
                Some(&crate::rest::guilds::GetGuildMembersOpts {
                    flat: Some(true),
                    channel_id: Some(channel.to_owned()),
                    ..Default::default()
                }),
            )?
            .members
            .unwrap_or_default()
        };
        options.extend(members.into_iter().map(|member| serde_json::json!({"value":member.user_id.to_string(),"label":member.nickname.filter(|value| !value.is_empty()).or(member.display_name).unwrap_or(member.username.clone()),"description":format!("@{}",member.username)})));
    }
    if matches!(kind, 6 | 7) {
        options.extend(crate::rest::guilds::get_guild_roles(api,guild)?.roles.into_iter().filter(|role| role.name.to_lowercase().contains(&query.to_lowercase())).map(|role| serde_json::json!({"value":role.id,"label":role.name,"description":format!("@{}",role.name)})));
    }
    if kind == 8 {
        let allowed = node["channel_types"].as_array();
        let allows = |kind: i64| allowed.is_none_or(|types| types.is_empty()
            || u64::try_from(kind).is_ok_and(|kind| types.iter().any(|value| crate::wire::uint(value) == Some(kind))));
        for category in api.list_channels(guild)? {
            if category.category_id != "0"
                && allows(4)
                && category.category_name.to_lowercase().contains(&query.to_lowercase())
            {
                options.push(serde_json::json!({"value":category.category_id,"label":category.category_name,"description":format!("#{}",category.category_name)}));
            }
            for channel in category.channels {
                let kind = match channel.channel_type.as_str() {
                    "text" => 0,
                    "voice" => 2,
                    "announcement" => 5,
                    "stage" => 13,
                    "forum" => 15,
                    "thread" => 11,
                    "rules" => 20,
                    "stream" => 21,
                    "app" => 22,
                    "url" => 23,
                    _ => -1,
                };
                if allows(kind)
                    && channel.name.to_lowercase().contains(&query.to_lowercase())
                {
                    options.push(serde_json::json!({"value":channel.id,"label":channel.name,"description":format!("#{}",channel.name)}));
                }
            }
        }
    }
    Ok(options)
}
