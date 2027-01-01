//! Channel General: the fields and conditions of React ChannelGeneralSettings.
use super::*;
use crate::settings_permissions::{name_error, settings_label};
use crate::ui::{Button, ButtonVariant, Field};
use jubbio_ui::Select;

impl ChannelSettingsState {
    pub(super) fn general_invalid(&self, cx: &Context<HomeView>) -> bool {
        if let Some(url) = &self.url {
            return name_error(self.name.read(cx).text(), false).is_some()
                || crate::url_channel::parse(url.read(cx).text()).is_none();
        }
        name_error(self.name.read(cx).text(), false).is_some()
            || (self.general.custom_user_limit
                && !self
                    .user_limit_input
                    .read(cx)
                    .text()
                    .parse::<i64>()
                    .is_ok_and(|n| (2..=99).contains(&n)))
    }
}

impl HomeView {
    pub(super) fn cs_convert_announcement(&mut self, cx: &mut Context<Self>) {
        let Some(state) = self.channel_settings.as_mut().filter(|s| !s.saving && s.general.loaded) else { return };
        let next = match state.general.channel_type.as_str() {
            "text" => "announcement",
            "announcement" if state.general.confirm_to_text => "text",
            "announcement" => {
                state.general.confirm_to_text = true;
                cx.notify();
                return;
            }
            _ => return,
        };
        let instance = state.name.entity_id();
        let (guild, channel) = (state.guild_id.clone(), state.channel_id.clone());
        let path = format!("/api/v1/channels/{guild}/{channel}");
        state.saving = true;
        state.general.confirm_to_text = false;
        cx.notify();
        self.run_in_background(move |api| api.silent_json::<serde_json::Value>(
            reqwest::Method::PATCH, &path, Some(&serde_json::json!({"type":next})),
        ), move |this, result, cx| {
            if let Some(state) = this.channel_settings.as_mut().filter(|s| s.name.entity_id() == instance) {
                state.saving = false;
                if result.is_ok() {
                    state.channel_type = next.into();
                    state.general.channel_type = next.into();
                }
            }
            if result.is_ok() {
                this.channel_event("channel_updated", &serde_json::json!({
                    "guild_id":guild, "channel_id":channel, "changes":{"type":next}
                }), cx);
            } else {
                this.toast(crate::auth::ToastKind::Error, crate::i18n::tr("announcement.convertFailed"), "", cx);
            }
            cx.notify();
        }, cx);
    }

    pub(super) fn cs_general(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let tr = |key: &str| crate::i18n::tr_dynamic(key);
        let state = self.channel_settings.as_ref().expect("open");
        if !state.general.loaded {
            return crate::settings_permissions::permission_skeleton();
        }
        let (name, topic, limit) = (state.name.clone(), state.topic.clone(), state.user_limit_input.clone());
        let url = state.url.clone();
        let error = name_error(name.read(cx).text(), false);
        let (name_len, topic_len) = (
            name.read(cx).text().encode_utf16().count(),
            topic.read(cx).text().encode_utf16().count(),
        );
        let g = state.general.clone();
        let saving = state.saving;
        let (drawing, drawing_pending) = (state.screen_drawing, state.drawing_pending);
        let initial = name
            .read(cx)
            .text()
            .chars()
            .next()
            .unwrap_or('#')
            .to_uppercase()
            .to_string();
        let image = g.avatar_preview.clone().or_else(|| {
            if g.avatar_removed {
                None
            } else {
                g.avatar_url.as_deref().and_then(|url| self.images.get(url, 80, cx))
            }
        });
        let mut avatar = div()
            .id("channel-avatar-change")
            .group("channel-avatar")
            .size(px(80.0))
            .flex_none()
            .relative()
            .rounded(px(16.0))
            .overflow_hidden()
            .bg(alpha(Theme::surface_overlay(), 0.6))
            .flex()
            .items_center()
            .justify_center()
            .cursor_pointer()
            .on_click(cx.listener(|this, _, _, cx| this.cs_choose_avatar(cx)));
        avatar = if let Some(image) = image {
            avatar.child(
                gpui::img(image)
                    .size_full()
                    .rounded(px(16.0))
                    .object_fit(gpui::ObjectFit::Cover),
            )
        } else {
            avatar.child(
                div()
                    .text_size(px(18.0))
                    .text_color(Theme::text_secondary())
                    .child(SharedString::from(initial)),
            )
        };
        avatar = avatar.child(
            div()
                .absolute()
                .inset_0()
                .rounded(px(16.0))
                .bg(alpha(tw::black(), 0.5))
                .opacity(0.0)
                .group_hover("channel-avatar", |s| s.opacity(1.0))
                .flex()
                .flex_col()
                .items_center()
                .justify_center()
                .gap(px(4.0))
                .child(icon("icons/solar-camera-bold-duotone.svg", 20.0, tw::white()))
                .child(
                    div()
                        .text_size(px(10.0))
                        .text_color(alpha(tw::white(), 0.8))
                        .child(SharedString::from(tr("serverSettings.general.change"))),
                ),
        );
        let mut avatar_actions = div().flex().flex_col().gap(px(6.0)).child(
            Button::new(
                "channel-avatar-upload",
                tr("serverSettings.channelSettings.changeAvatar"),
            )
            .variant(ButtonVariant::Outline)
            .disabled(saving)
            .on_click(cx.listener(|this, _, _, cx| this.cs_choose_avatar(cx))),
        );
        if (g.avatar_upload.is_some() || g.avatar_url.is_some()) && !g.avatar_removed {
            avatar_actions = avatar_actions.child(
                Button::new("channel-avatar-remove", tr("serverSettings.general.remove"))
                    .variant(ButtonVariant::Destructive)
                    .disabled(saving)
                    .on_click(cx.listener(|this, _, _, cx| {
                        if let Some(state) = this.channel_settings.as_mut() {
                            state.general.avatar_upload = None;
                            state.general.avatar_preview = None;
                            state.general.avatar_removed = true;
                        }
                        cx.notify();
                    })),
            );
        }
        let emoji = div()
            .id("channel-name-emoji")
            .size(px(28.0))
            .flex_none()
            .relative()
            .flex()
            .items_center()
            .justify_center()
            .rounded(px(4.0))
            .cursor_pointer()
            .child(crate::ui::anchor::probe("channel-name-emoji"))
            .hover(|s| s.bg(Theme::interactive_hover()))
            .child(icon(
                "icons/solar-emoji-funny-circle-bold.svg",
                20.0,
                Theme::text_tertiary(),
            ))
            .on_click(cx.listener(|this, _, window, cx| {
                let Some(anchor) = crate::ui::anchor::bounds("channel-name-emoji") else {
                    return;
                };
                if let Some(input) = this.channel_settings.as_ref().map(|s| s.name.clone()) {
                    this.open_field_emoji_picker(input, anchor, cx);
                }
                let _ = window;
            }));
        let app_trigger = (g.channel_type == "app").then(|| self.cs_app_binding_trigger(cx));
        let mut content = div()
            .w_full()
            .min_w_0()
            .flex()
            .flex_col()
            .gap(px(32.0))
            .children(app_trigger)
            .when(matches!(g.channel_type.as_str(), "text" | "announcement"), |content| {
                let enabled = g.channel_type == "announcement";
                let control = div().flex().items_center().gap(px(12.)).rounded(px(12.))
                    .border_1().border_color(Theme::border_default()).bg(alpha(Theme::surface_raised(), 0.5)).px(px(16.)).py(px(12.))
                    .child(icon(crate::server::channel_type_icon("announcement"), 20., tw::orange_500()))
                    .child(div().flex_1().min_w_0()
                        .child(div().text_size(px(16.)).line_height(px(22.)).font(crate::theme::inter(FontWeight::SEMIBOLD))
                            .text_color(Theme::text_secondary()).child(tr("announcement.channelToggle")))
                        .child(div().text_size(px(14.)).line_height(px(19.)).text_color(Theme::text_muted()).child(tr("announcement.channelToggleHint"))))
                    .child(crate::ui::Switch::new("cs-announcement", enabled)
                        .disabled(saving || g.confirm_to_text)
                        .on_toggle(cx.listener(|this, _, _, cx| this.cs_convert_announcement(cx))));
                content.child(control)
            })
            .when(url.is_none(), |content| content.child(
                div()
                    .child(crate::ui::SectionHeader::new(tr("serverSettings.channelSettings.channelAvatar")).icon("icons/solar-gallery-bold-duotone.svg").description(tr("serverSettings.channelSettings.channelAvatarDesc")).mb(8.0).element())
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(16.0))
                            .child(avatar)
                            .child(avatar_actions),
                    ),
            )
            .child(separator()))
            .child(
                div()
                    .w_full()
                    .child(crate::ui::SectionHeader::new(tr("serverSettings.channelSettings.channelName")).icon("icons/lucide-hash.svg").description(&crate::i18n::format("serverSettings.channelSettings.channelNameDesc", &[("max", "50")])).mb(8.0).element())
                    .child(
                        Field::new("channel-name", &name)
                            .label(tr("serverSettings.channelSettings.nameLabel"))
                            .label_size(14.0)
                            .icon(crate::server::channel_type_icon(&g.channel_type))
                            .right(emoji)
                            .error(error.clone().map(|error| SharedString::from(error)).unwrap_or_default()),
                    )
                    .child(crate::server_settings::counter(name_len, NAME_MAX)),
            )
            .child(separator());
        if let Some(url) = url {
            return content.child(crate::url_channel::field(&url, cx)).into_any_element();
        }
        content = content.child(
                div()
                    .child(crate::ui::SectionHeader::new(tr("serverSettings.channelSettings.channelTopic")).icon("icons/solar-chat-square-bold-duotone.svg").description(&crate::i18n::format("serverSettings.channelSettings.channelTopicDesc", &[("max", "256")])).mb(8.0).element())
                    .child(
                        Field::new("channel-topic", &topic)
                            .label(tr("serverSettings.channelSettings.topicLabel"))
                            .box_height(80.0),
                    )
                    .child(crate::server_settings::counter(topic_len, TOPIC_MAX)),
            )
            .child(separator());
        let mut slowmode = Select::new("channel-slowmode", Some(SharedString::from(g.slowmode.to_string())))
            .full_width()
            .disabled(saving);
        for (value, key) in SLOWMODE_OPTIONS {
            let color = match *value {
                0 => tw::emerald_400(),
                1..=5 => tw::sky_400(),
                6..=30 => tw::blue_400(),
                31..=300 => tw::amber_400(),
                _ => tw::rose_400(),
            };
            slowmode = slowmode.option(value.to_string(), tr(key)).option_details(
                tr(&format!("serverSettings.channelSettings.slowmodeHint{value}").replace("Hint0", "HintNone")),
                Some(("icons/solar-clock-circle-bold-duotone.svg", color)),
            );
        }
        content = content.child(
            div()
                .child(crate::ui::SectionHeader::new(tr("serverSettings.channelSettings.slowmode")).icon("icons/solar-clock-circle-bold-duotone.svg").description(tr("serverSettings.channelSettings.slowmodeDesc")).mb(8.0).element())
                .child(settings_label(tr("serverSettings.channelSettings.slowmodeDuration")))
                .child(slowmode.on_change(cx.listener(|this, value: &SharedString, _, cx| {
                    if let (Some(state), Ok(value)) = (this.channel_settings.as_mut(), value.parse()) {
                        state.general.slowmode = value;
                    }
                    cx.notify();
                }))),
        );
        // Age and password controls share the community section below.
        if matches!(g.channel_type.as_str(), "voice" | "stage") {
            let mut bitrate = Select::new("channel-bitrate", Some(SharedString::from(g.bitrate.to_string())))
                .full_width()
                .disabled(saving);
            for (value, title, path, color) in [
                (
                    32000,
                    "Low",
                    "icons/solar-wi-fi-router-minimalistic-bold-duotone.svg",
                    tw::orange_400(),
                ),
                (
                    64000,
                    "Standard",
                    "icons/solar-wi-fi-router-bold-duotone.svg",
                    tw::blue_400(),
                ),
                (
                    96000,
                    "High",
                    "icons/solar-soundwave-bold-duotone.svg",
                    tw::purple_400(),
                ),
                (128000, "Premium", "icons/solar-bolt-bold-duotone.svg", tw::amber_400()),
            ] {
                bitrate = bitrate
                    .option(
                        value.to_string(),
                        format!(
                            "{} · {} kbps",
                            tr(&format!("serverSettings.channelSettings.bitrate{title}")),
                            value / 1000
                        ),
                    )
                    .option_details(
                        tr(&format!("serverSettings.channelSettings.bitrate{title}Desc")),
                        Some((path, color)),
                    );
            }
            let mut limits = Select::new(
                "channel-user-limit",
                Some(SharedString::from(if g.custom_user_limit {
                    "custom".to_owned()
                } else {
                    g.user_limit.to_string()
                })),
            )
            .full_width()
            .disabled(saving);
            for value in [2, 4, 8, 15, 25] {
                limits = limits
                    .option(
                        value.to_string(),
                        tr(&format!("serverSettings.channelSettings.userLimit{value}")),
                    )
                    .option_details(
                        tr(&format!("serverSettings.channelSettings.userLimit{value}Desc")),
                        Some((
                            if value == 2 {
                                "icons/solar-user-check-bold-duotone.svg"
                            } else {
                                "icons/solar-users-group-rounded-bold-duotone.svg"
                            },
                            Theme::text_tertiary(),
                        )),
                    );
            }
            limits = limits
                .option("custom", tr("serverSettings.channelSettings.userLimitCustom"))
                .option_details(
                    tr("serverSettings.channelSettings.userLimitCustomDesc"),
                    Some(("icons/solar-pen-bold-duotone.svg", tw::purple_400())),
                );
            content = content.child(separator()).child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(24.0))
                    .child(crate::ui::SectionHeader::new(tr("serverSettings.channelSettings.voiceSettings")).icon(crate::server::channel_type_icon(&g.channel_type)).description(tr("serverSettings.channelSettings.voiceSettingsDesc")).mb(8.0).element())
                    .children(drawing.map(|enabled| div().flex().items_center().gap(px(12.))
                        .child(icon("icons/solar-pen-bold-duotone.svg", 20., Theme::text_secondary()))
                        .child(div().flex_1().min_w_0()
                            .child(div().text_size(px(16.)).font(crate::theme::inter(FontWeight::SEMIBOLD))
                                .text_color(Theme::text_secondary()).child(tr("screenPen.setting")))
                            .child(div().text_size(px(14.)).line_height(px(19.)).text_color(Theme::text_muted())
                                .child(tr("screenPen.description"))))
                        .child(crate::ui::Switch::new("cs-screen-drawing", enabled)
                            .disabled(drawing_pending || saving)
                            .on_toggle(cx.listener(move |this, _, _, cx| this.cs_screen_drawing(Some(!enabled), cx))))))
                    .child(
                        div()
                            .child(settings_label(tr("serverSettings.channelSettings.bitrate")))
                            .child(bitrate.on_change(cx.listener(|this, value: &SharedString, _, cx| {
                                if let (Some(state), Ok(value)) = (this.channel_settings.as_mut(), value.parse()) {
                                    state.general.bitrate = value;
                                }
                                cx.notify();
                            })))
                            .child(
                                div()
                                    .mt(px(6.0))
                                    .text_size(px(12.0))
                                    .text_color(Theme::text_muted())
                                    .child(SharedString::from(tr("serverSettings.channelSettings.bitrateNote"))),
                            ),
                    )
                    .child(
                        div()
                            .child(crate::ui::SectionHeader::new(tr("serverSettings.channelSettings.userLimit")).icon("icons/solar-users-group-rounded-bold-duotone.svg").description(tr("serverSettings.channelSettings.userLimitDesc")).mb(8.0).element())
                            .child(settings_label(tr("serverSettings.channelSettings.userLimit")))
                            .child(limits.on_change(cx.listener(|this, value: &SharedString, _, cx| {
                                if let Some(state) = this.channel_settings.as_mut() {
                                    state.general.custom_user_limit = value.as_ref() == "custom";
                                    if let Ok(value) = value.parse() {
                                        state.general.user_limit = value;
                                    }
                                    let text = state.general.user_limit.to_string();
                                    state.user_limit_input.update(cx, |input, cx| input.set_text(&text, cx));
                                }
                                cx.notify();
                            })))
                            .when(g.custom_user_limit, |d| {
                                d.child(
                                    div()
                                        .mt(px(8.0))
                                        .child(Field::new("channel-custom-limit", &limit).box_height(36.0))
                                        .child(div().text_size(px(12.0)).text_color(Theme::text_muted()).child(
                                            SharedString::from(tr("serverSettings.channelSettings.userLimitRange")),
                                        )),
                                )
                            }),
                    ),
            );
        }
        content.children(self.community_channel_fields(cx)).into_any_element()
    }

    fn cs_choose_avatar(&mut self, cx: &mut Context<Self>) {
        let Some(state) = self.channel_settings.as_ref().filter(|s| !s.saving) else {
            return;
        };
        let channel = state.channel_id.clone();
        let instance = state.name.entity_id();
        let prompt = cx.prompt_for_paths(gpui::PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: None,
            filters: crate::chat::composer_filters::image(),
        });
        cx.spawn(async move |this, cx| {
            let Ok(Ok(Some(paths))) = prompt.await else { return };
            let Some(path) = paths.into_iter().next() else { return };
            let work = cx.background_spawn(async move {
                let name = path
                    .file_name()
                    .and_then(|n| n.to_str())
                    .unwrap_or("image.png")
                    .to_owned();
                let ext = path.extension().and_then(|s| s.to_str()).unwrap_or("").to_lowercase();
                if !matches!(ext.as_str(), "jpg" | "jpeg" | "png" | "webp") {
                    return Err(crate::i18n::tr("serverSettings.general.invalidFormat").to_owned());
                }
                let bytes = std::fs::read(&path).map_err(|e| e.to_string())?;
                if bytes.len() > 10 * 1024 * 1024 {
                    return Err(crate::i18n::format(
                        "serverSettings.general.fileTooLarge",
                        &[("size", &(bytes.len() / (1024 * 1024)).to_string()), ("max", "10")],
                    ));
                }
                let image = image::ImageReader::new(std::io::Cursor::new(bytes))
                    .with_guessed_format()
                    .map_err(|e| e.to_string())?
                    .decode()
                    .map_err(|e| e.to_string())?;
                Ok((name, image.to_rgba8()))
            });
            let result = work.await;
            let _ = this.update(cx, |this, cx| {
                if !this
                    .channel_settings
                    .as_ref()
                    .is_some_and(|s| s.channel_id == channel && s.name.entity_id() == instance)
                {
                    return;
                }
                match result {
                    Ok((name, image)) => {
                        this.channel_settings.as_mut().unwrap().avatar_crop =
                            Some(crate::user_settings_profile_dialogs::CropState::for_channel(
                                channel, instance, name, image,
                            ));
                        cx.notify();
                    }
                    Err(error) => this.toast(crate::auth::ToastKind::Error, &error, "", cx),
                }
            });
        })
        .detach();
    }
}
