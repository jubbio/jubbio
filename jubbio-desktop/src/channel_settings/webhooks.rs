//! Webhook edit panel of the channel settings (React `ChannelWebhooksSettings` collapsible editor:
//! avatar + name + target channel, remove avatar, cancel / save).
use super::{ChannelSettingsState, WebhookEdit};
use crate::{
    home::HomeView,
    input::TextInput,
    rest::webhooks::{UpdateWebhookPayload, Webhook},
    theme::{alpha, tw, Theme},
    ui::{icon, Select},
};
use gpui::{div, prelude::*, px, AnyElement, Context, FontWeight, SharedString};

const MAX_NAME_LENGTH: usize = 80;
const MAX_AVATAR_SIZE: usize = 5 * 1024 * 1024;

fn t(key: &str) -> &'static str {
    crate::i18n::tr_dynamic(&format!("serverSettings.channelSettings.webhooks.{key}"))
}

impl HomeView {
    pub(super) fn cs_start_webhook_edit(&mut self, webhook: &Webhook, cx: &mut Context<Self>) {
        let Some(state) = self.channel_settings.as_mut() else { return };
        if state.webhooks.edit.as_ref().is_some_and(|edit| edit.saving) { return; }
        if state.webhooks.edit.as_ref().is_some_and(|e| e.id == webhook.id) {
            state.webhooks.edit = None;
            cx.notify();
            return;
        }
        let name = cx.new(|cx| TextInput::new(t("namePlaceholder"), false, cx).with_max_len(MAX_NAME_LENGTH).with_text_size(14.0));
        name.update(cx, |input, cx| input.set_text(&webhook.name, cx));
        cx.subscribe(&name, |_, _, _: &crate::input::Edited, cx| cx.notify()).detach();
        let Some(state) = self.channel_settings.as_mut() else { return };
        let channel = state.channel_id.clone();
        state.webhooks.edit = Some(WebhookEdit {
            id: webhook.id.clone(),
            name,
            channel_id: if webhook.channel_id.is_empty() { channel } else { webhook.channel_id.clone() },
            preview_url: webhook.avatar_url.clone().filter(|u| !u.is_empty()),
            preview_path: None,
            upload: None,
            removed: false,
            saving: false,
        });
        cx.notify();
    }

    fn cs_pick_webhook_avatar(&mut self, cx: &mut Context<Self>) {
        let Some(editor) = self.channel_settings.as_ref()
            .and_then(|state| state.webhooks.edit.as_ref())
            .filter(|edit| !edit.saving)
            .map(|edit| edit.name.entity_id()) else { return };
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
            let read = cx.background_spawn({
                let path = path.clone();
                async move {
                    let ext = path.extension().and_then(|s| s.to_str()).unwrap_or("").to_lowercase();
                    let content_type = match ext.as_str() {
                        "jpg" | "jpeg" => "image/jpeg",
                        "png" => "image/png",
                        "webp" => "image/webp",
                        _ => return Err(t("avatarInvalidType")),
                    };
                    let bytes = std::fs::read(&path).map_err(|_| t("avatarInvalidType"))?;
                    if bytes.len() > MAX_AVATAR_SIZE {
                        return Err(t("avatarTooLarge"));
                    }
                    let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("avatar.png").to_owned();
                    Ok(crate::rest::Upload::new(name, content_type, bytes))
                }
            });
            let result = read.await;
            let _ = this.update(cx, |this, cx| {
                let Some(edit) = this.channel_settings.as_mut().and_then(|s| s.webhooks.edit.as_mut())
                    .filter(|edit| edit.name.entity_id() == editor && !edit.saving) else { return };
                match result {
                    Ok(upload) => {
                        edit.upload = Some(upload);
                        edit.preview_path = Some(path);
                        edit.removed = false;
                    }
                    Err(error) => this.toast(crate::auth::ToastKind::Error, error, "", cx),
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn cs_save_webhook_edit(&mut self, cx: &mut Context<Self>) {
        let Some(session) = self.data().map(|data| data.session.clone()) else { return };
        let Some(state) = self.channel_settings.as_mut() else { return };
        let instance = state.name.entity_id();
        let channel = state.channel_id.clone();
        let Some(edit) = state.webhooks.edit.as_mut() else { return };
        if edit.saving {
            return;
        }
        let name = edit.name.read(cx).text().trim().to_owned();
        if name.is_empty() {
            return;
        }
        let Some(current) = state.webhooks.items.iter().find(|w| w.id == edit.id).cloned() else { return };
        let mut payload = UpdateWebhookPayload::default();
        if name != current.name {
            payload.name = Some(name);
        }
        let current_channel = if current.channel_id.is_empty() { channel.clone() } else { current.channel_id.clone() };
        if !edit.channel_id.is_empty() && edit.channel_id != current_channel {
            payload.channel_id = Some(edit.channel_id.clone());
        }
        if let Some(upload) = edit.upload.clone() {
            payload.avatar = Some(upload);
        } else if edit.removed && current.avatar_url.as_deref().is_some_and(|u| !u.is_empty()) {
            payload.avatar_url = Some(String::new());
        }
        if payload.name.is_none() && payload.channel_id.is_none() && payload.avatar.is_none() && payload.avatar_url.is_none() {
            state.webhooks.edit = None;
            cx.notify();
            return;
        }
        edit.saving = true;
        let id = edit.id.clone();
        let editor = edit.name.entity_id();
        let moved_to = payload.channel_id.clone().filter(|c| *c != channel);
        cx.notify();
        let task = cx.background_spawn({
            let id = id.clone();
            async move {
                let api = crate::app_api::AppApi::for_session(session, 0)?;
                crate::rest::webhooks::update_webhook(&api, &id, &payload)
            }
        });
        cx.spawn(async move |this, cx| {
            let result = task.await;
            let _ = this.update(cx, |this, cx| {
                let ok = result.is_ok();
                if let Some(state) = this.channel_settings.as_mut().filter(|s| s.name.entity_id() == instance) {
                    match result {
                        Ok(updated) => {
                            if moved_to.is_some() {
                                state.webhooks.items.retain(|w| w.id != id);
                            } else if let Some(slot) = state.webhooks.items.iter_mut().find(|w| w.id == id) {
                                *slot = updated;
                            }
                            if state.webhooks.edit.as_ref().is_some_and(|edit| edit.name.entity_id() == editor) {
                                state.webhooks.edit = None;
                            }
                        }
                        Err(_) => {
                            if let Some(edit) = state.webhooks.edit.as_mut().filter(|edit| edit.name.entity_id() == editor) {
                                edit.saving = false;
                            }
                        }
                    }
                }
                if ok {
                    this.toast(crate::auth::ToastKind::Success, t("updated"), "", cx);
                } else {
                    this.toast(crate::auth::ToastKind::Error, t("updateError"), "", cx);
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// The text channels the webhook can move to (React `textChannels`).
    fn cs_webhook_channels(&self, guild: &str) -> Vec<(String, String)> {
        self.known_channels(guild)
            .unwrap_or_default()
            .into_iter()
            .flat_map(|category| category.channels)
            .filter(|c| matches!(c.channel_type.as_str(), "" | "text" | "announcement" | "forum"))
            .map(|c| (c.id, c.name))
            .collect()
    }

    pub(super) fn cs_webhook_edit_panel(&mut self, cx: &mut Context<Self>) -> Option<AnyElement> {
        // the stored avatar goes through the image store before the state is borrowed
        let remote_preview = {
            let url = self.channel_settings.as_ref().and_then(|s| s.webhooks.edit.as_ref()).and_then(|e| e.preview_url.clone().filter(|_| !e.removed && e.preview_path.is_none()));
            url.and_then(|url| self.remote_picture(&url, 192, Some(96.0), 12.0, cx))
        };
        let state: &ChannelSettingsState = self.channel_settings.as_ref()?;
        let channels = self.cs_webhook_channels(&state.guild_id);
        let state = self.channel_settings.as_ref()?;
        let edit = state.webhooks.edit.as_ref()?;
        let saving = edit.saving;
        let name_empty = edit.name.read(cx).text().trim().is_empty();
        let has_preview = edit.preview_path.is_some() || (edit.preview_url.is_some() && !edit.removed);
        let preview: AnyElement = if let Some(path) = edit.preview_path.clone() {
            gpui::img(path).size(px(96.0)).object_fit(gpui::ObjectFit::Cover).rounded(px(12.0)).into_any_element()
        } else if let Some(picture) = remote_preview {
            picture
        } else {
            icon("icons/lucide-webhook.svg", 32.0, Theme::text_muted()).into_any_element()
        };
        let label = |text: &'static str| div().mb(px(4.0)).text_size(px(11.0)).text_color(Theme::text_muted()).child(text);
        let field = |content: AnyElement| {
            div()
                .flex_1()
                .min_w_0()
                .rounded(px(12.0))
                .bg(alpha(Theme::surface_inset(), 0.4))
                .border_1()
                .border_color(Theme::border_subtle())
                .px(px(12.0))
                .py(px(8.0))
                .child(content)
        };
        let mut select = Select::new("cs-wh-channel", Some(SharedString::from(edit.channel_id.clone()))).full_width().compact(true).disabled(saving);
        for (id, name) in channels {
            select = select.option(id, format!("# {name}"));
        }
        let select = select.on_change(cx.listener(|this, value: &SharedString, _, cx| {
            if let Some(edit) = this.channel_settings.as_mut().and_then(|s| s.webhooks.edit.as_mut()) {
                edit.channel_id = value.to_string();
            }
            cx.notify();
        }));
        let avatar_tile = div()
            .id("cs-wh-avatar")
            .group("cs-wh-avatar")
            .relative()
            .size(px(96.0))
            .flex()
            .items_center()
            .justify_center()
            .rounded(px(12.0))
            .bg(alpha(Theme::surface_inset(), 0.4))
            .border_1()
            .border_color(Theme::border_subtle())
            .overflow_hidden()
            .cursor_pointer()
            .on_click(cx.listener(|this, _, _, cx| this.cs_pick_webhook_avatar(cx)))
            .child(preview)
            .child(
                div()
                    .absolute()
                    .inset_0()
                    .flex()
                    .items_center()
                    .justify_center()
                    .bg(gpui::rgba(0x00000080))
                    .opacity(0.0)
                    .group_hover("cs-wh-avatar", |s| s.opacity(1.0))
                    .child(icon("icons/solar-camera-bold-duotone.svg", 20.0, Theme::text_primary())),
            );
        let remove = has_preview.then(|| {
            div()
                .id("cs-wh-avatar-remove")
                .flex()
                .items_center()
                .gap(px(4.0))
                .text_size(px(11.0))
                .text_color(tw::red_400())
                .cursor_pointer()
                .hover(|s| s.text_color(tw::red_300()))
                .on_click(cx.listener(|this, _, _, cx| {
                    if let Some(edit) = this.channel_settings.as_mut().and_then(|s| s.webhooks.edit.as_mut()) {
                        edit.upload = None;
                        edit.preview_path = None;
                        edit.removed = true;
                    }
                    cx.notify();
                }))
                .child(icon("icons/solar-trash-bin-trash-bold-duotone.svg", 12.0, tw::red_400()))
                .child(t("remove"))
        });
        let cancel = div()
            .id("cs-wh-cancel")
            .h(px(36.0))
            .px(px(16.0))
            .flex()
            .items_center()
            .rounded(px(12.0))
            .bg(alpha(Theme::surface_inset(), 0.4))
            .text_size(px(14.0))
            .font(crate::theme::inter(FontWeight::MEDIUM))
            .text_color(Theme::text_secondary())
            .cursor_pointer()
            .hover(|s| s.bg(Theme::interactive_muted()))
            .on_click(cx.listener(|this, _, _, cx| {
                if let Some(state) = this.channel_settings.as_mut() {
                    state.webhooks.edit = None;
                }
                cx.notify();
            }))
            .child(t("cancel"));
        let disabled = saving || name_empty;
        let save = div()
            .id("cs-wh-save")
            .h(px(36.0))
            .px(px(16.0))
            .flex()
            .items_center()
            .gap(px(6.0))
            .rounded(px(12.0))
            .bg(Theme::accent_primary())
            .text_size(px(14.0))
            .font(crate::theme::inter(FontWeight::MEDIUM))
            .text_color(Theme::on_accent_button())
            .when(disabled, |d| d.opacity(0.5))
            .when(!disabled, |d| d.cursor_pointer().hover(|s| s.bg(Theme::accent_primary_hover())))
            .on_click(cx.listener(move |this, _, _, cx| {
                if !disabled {
                    this.cs_save_webhook_edit(cx);
                }
            }))
            .when(!saving, |d| d.child(icon("icons/lucide-check.svg", 16.0, Theme::on_accent_button())))
            .child(if saving { t("saving") } else { t("save") });
        Some(
            div()
                .px(px(16.0))
                .pb(px(16.0))
                .pt(px(12.0))
                .flex()
                .flex_col()
                .gap(px(12.0))
                .border_t_1()
                .border_color(Theme::border_subtle())
                .child(
                    div()
                        .flex()
                        .items_start()
                        .gap(px(16.0))
                        .child(div().flex().flex_col().items_center().gap(px(8.0)).flex_none().child(avatar_tile).children(remove))
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .flex()
                                .flex_col()
                                .gap(px(8.0))
                                .child(
                                    div()
                                        .flex()
                                        .gap(px(8.0))
                                        .child(field(div().child(label(t("nameLabel"))).child(edit.name.clone()).into_any_element()))
                                        .child(field(div().child(label(t("channelLabel"))).child(select).into_any_element())),
                                )
                                .child(div().px(px(4.0)).text_size(px(11.0)).text_color(Theme::text_muted()).child(t("avatarHint"))),
                        ),
                )
                .child(div().flex().items_center().gap(px(8.0)).justify_end().child(cancel).child(save))
                .into_any_element(),
        )
    }
}

