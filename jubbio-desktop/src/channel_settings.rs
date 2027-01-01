//! The channel settings panel (`components/app/server/ChannelSettingsPanel.tsx` +
//! `SettingPanelLayout.tsx`, and the `settings/Channel*Settings.tsx` tab components; Slint
//! secondary reference).
//!
//! Opened from a channel row's right-click menu ("Kanal Ayarları") by the server owner. Reuses the
//! shared `jubbio-ui::SettingPanelLayout` (dimmed backdrop, `max-w-7xl` card with a
//! header, a 280px grouped tab nav, the active tab's content, and a sticky "unsaved changes" bar).
//!
//! Tabs (React): General (name / topic / avatar preview / slowmode / NSFW), Permissions (public /
//! private visibility + an allow-list of roles & members with a per-target tri-state permission
//! matrix and a "Give access" picker), Webhooks (manage-webhooks only), and Forum (forum channels).
//! General settings include the native image picker and shared image crop dialog.
use crate::home::HomeView;
use crate::input::{Edited, TextInput};
use crate::rest::channels::{
    ChannelDetailsResponse, ChannelSettingsPayload, ItemChannelType,
};
use crate::rest::types::forum::ForumSettings;
use crate::rest::webhooks::Webhook;
use crate::server_settings::{decode_entities, separator};

use crate::theme::{alpha, tw, Theme};
use crate::ui::{icon, ConfirmDialog};
use gpui::{
    div, prelude::*, px, AnyElement, Context, Entity, FontWeight, SharedString,
    Window,
};

mod app_binding;
pub(crate) use app_binding::AppBinding;
mod hooks;
mod layout;
mod general;
mod webhooks;
mod forum;
pub use forum::TagDialog;

const NAME_MAX: usize = 50;
const TOPIC_MAX: usize = 256;

/// Slowmode options (seconds) shown in the General tab select (React `slowmodeOptions`).
const SLOWMODE_OPTIONS: &[(i64, &str)] = &[
    (0, "serverSettings.channelSettings.slowmodeNone"),
    (1, "serverSettings.channelSettings.seconds1"),
    (2, "serverSettings.channelSettings.seconds2"),
    (3, "serverSettings.channelSettings.seconds3"),
    (4, "serverSettings.channelSettings.seconds4"),
    (5, "serverSettings.channelSettings.seconds5"),
    (7, "serverSettings.channelSettings.seconds7"),
    (10, "serverSettings.channelSettings.seconds10"),
    (15, "serverSettings.channelSettings.seconds15"),
    (30, "serverSettings.channelSettings.seconds30"),
    (60, "serverSettings.channelSettings.minutes1"),
    (120, "serverSettings.channelSettings.minutes2"),
    (300, "serverSettings.channelSettings.minutes5"),
    (600, "serverSettings.channelSettings.minutes10"),
    (900, "serverSettings.channelSettings.minutes15"),
    (1800, "serverSettings.channelSettings.minutes30"),
    (3600, "serverSettings.channelSettings.hours1"),
    (7200, "serverSettings.channelSettings.hours2"),
    (21600, "serverSettings.channelSettings.hours6"),
];


use crate::settings_permissions::PermissionForm as ChannelPermsForm;

/// Loaded-once General form state + baselines for the dirty flag.
#[derive(Clone, Default)]
pub struct ChannelGeneralForm {
    pub confirm_to_text: bool,
    pub loaded: bool,
    pub avatar_url: Option<String>,
    pub nsfw: bool,
    pub slowmode: i64,
    pub channel_type: String,
    pub bitrate: i64,
    pub user_limit: i64,
    pub base_bitrate: i64,
    pub base_user_limit: i64,
    pub custom_user_limit: bool,
    pub avatar_removed: bool,
    pub avatar_upload: Option<std::sync::Arc<crate::rest::Upload>>,
    pub avatar_preview: Option<std::sync::Arc<gpui::RenderImage>>,
    // baselines
    pub base_name: String,
    pub base_topic: String,
    base_url: String,
    pub base_nsfw: bool,
    pub base_slowmode: i64,
}

/// Webhooks tab state.
#[derive(Default)]
pub struct WebhooksForm {
    pub loaded: bool,
    pub items: Vec<Webhook>,
    pub busy: bool,
    pub confirm_delete: Option<String>,
    pub edit: Option<WebhookEdit>,
}

/// The open webhook editor (React `editingId`, `editName`, avatar and channel state).
pub struct WebhookEdit {
    pub id: String,
    pub name: Entity<TextInput>,
    pub channel_id: String,
    pub preview_url: Option<String>,
    pub preview_path: Option<std::path::PathBuf>,
    pub upload: Option<crate::rest::Upload>,
    pub removed: bool,
    pub saving: bool,
}

/// Forum tab state (forum channels only).
#[derive(Default)]
pub struct ForumForm {
    pub loaded: bool,
    pub settings: Option<ForumSettings>,
    pub base: Option<ForumSettings>,
    pub saving: bool,
    pub guidelines: Option<Entity<TextInput>>,
    pub template: Option<Entity<TextInput>>,
    pub min_title: Option<Entity<TextInput>>,
    pub max_title: Option<Entity<TextInput>>,
    pub tags: Vec<crate::rest::types::forum::ForumTag>,
    pub tags_loaded: bool,
    pub tag_dialog: Option<TagDialog>,
}

/// Open/close + per-tab state of the channel settings panel.
pub struct ChannelSettingsState {
    pub guild_id: String,
    pub channel_id: String,
    pub channel_name: String,
    pub channel_type: String,
    pub active: &'static str,
    pub saving: bool,
    pub confirm_delete: bool,
    pub content_scroll: gpui::ScrollHandle,
    pub nav_scroll: gpui::ScrollHandle,
    pub motion: jubbio_ui::setting_panel::PanelMotion,
    pub name: Entity<TextInput>,
    pub topic: Entity<TextInput>,
    url: Option<Entity<TextInput>>,
    pub user_limit_input: Entity<TextInput>,
    pub avatar_crop: Option<crate::user_settings_profile_dialogs::CropState>,
    pub general: ChannelGeneralForm,
    screen_drawing: Option<bool>,
    drawing_pending: bool,
    pub perms: ChannelPermsForm,
    pub webhooks: WebhooksForm,
    pub forum: ForumForm,
}

impl ChannelSettingsState {
    fn new(
        guild_id: String,
        channel_id: String,
        channel_name: String,
        channel_type: String,
        cx: &mut Context<HomeView>,
    ) -> Self {
        let name = cx.new(|cx| {
            TextInput::new(crate::i18n::tr(if channel_type == "text" { "serverSettings.channelSettings.namePlaceholderText" } else { "serverSettings.channelSettings.namePlaceholderOther" }), false, cx)
                .with_max_len(NAME_MAX).with_inline_emojis().with_text_size(14.0)
                .with_placeholder_alpha(1.0)
        });
        let topic = cx.new(|cx| {
            TextInput::new(crate::i18n::tr("serverSettings.channelSettings.topicPlaceholder"), false, cx)
                .with_max_len(TOPIC_MAX).with_multiline().with_text_size(14.0)
                .with_placeholder_alpha(1.0)
        });
        cx.subscribe(&name, |this, _, _: &Edited, cx| {
            if this.channel_settings.is_some() {
                cx.notify();
            }
        })
        .detach();
        cx.subscribe(&topic, |this, _, _: &Edited, cx| {
            if this.channel_settings.is_some() {
                cx.notify();
            }
        })
        .detach();
        let user_limit_input = cx.new(|cx| TextInput::new("2–99", false, cx).with_digits_only().with_max_len(2).with_text_size(14.0));
        cx.subscribe(&user_limit_input, |this, input, _: &Edited, cx| {
            let value = input.read(cx).text().parse::<i64>().ok().filter(|n| (2..=99).contains(n));
            if let (Some(state), Some(value)) = (this.channel_settings.as_mut(), value) { state.general.user_limit = value; }
            cx.notify();
        }).detach();
        let url = (channel_type == "url").then(|| crate::url_channel::input(cx));
        Self {
            guild_id,
            channel_id,
            channel_name,
            channel_type,
            active: "general",
            saving: false,
            confirm_delete: false,
            content_scroll: gpui::ScrollHandle::new(),
            nav_scroll: gpui::ScrollHandle::new(),
            motion: Default::default(),
            name,
            topic,
            url,
            user_limit_input,
            avatar_crop: None,
            general: ChannelGeneralForm::default(),
            screen_drawing: None,
            drawing_pending: false,
            perms: ChannelPermsForm::default(),
            webhooks: WebhooksForm::default(),
            forum: ForumForm::default(),
        }
    }

    /// React `tabs` memo: General, Forum (forum only), Permissions, Webhooks.
    pub(crate) fn tabs(&self) -> Vec<super::server_settings::Tab> {
        use super::server_settings::Tab;
        let tr = crate::i18n::tr;
        let g_general = tr("serverSettings.channelSettings.generalGroup");
        let g_access = tr("serverSettings.channelSettings.accessGroup");
        let mut tabs = vec![Tab::new(
            "general",
            tr("serverSettings.channelSettings.generalTab"),
            "icons/solar-settings-bold.svg",
            &g_general,
        )];
        if self.channel_type == "forum" {
            tabs.push(Tab::new("forum", tr("forum.settingsTab"), "icons/solar-chat-round-dots-bold-duotone.svg", &g_general));
        }
        tabs.push(Tab::new("permissions", tr("serverSettings.channelSettings.permissionsTab"), "icons/solar-shield-bold-duotone.svg", &g_access));
        if self.channel_type == "url" {
            return tabs;
        }
        tabs.push(Tab::new(
            "webhooks",
            crate::i18n::tr("serverSettings.channelSettings.webhooks.tab"),
            "icons/lucide-webhook.svg",
            &g_access,
        ));
        tabs
    }

    /// Icon + gradient for the channel type (React `channelTypeConfig`).
    fn type_icon(&self) -> &'static str {
        crate::server::channel_type_icon(&self.channel_type)
    }

    fn general_dirty(&self, cx: &Context<HomeView>) -> bool {
        if !self.general.loaded {
            return false;
        }
        let g = &self.general;
        self.name.read(cx).text() != g.base_name
            || self.url.as_ref().is_some_and(|input| input.read(cx).text() != g.base_url)
            || self.topic.read(cx).text() != g.base_topic
            || g.nsfw != g.base_nsfw
            || g.slowmode != g.base_slowmode
            || g.bitrate != g.base_bitrate || g.user_limit != g.base_user_limit
            || g.avatar_removed || g.avatar_upload.is_some()
    }

    fn perms_dirty(&self) -> bool {
        if !self.perms.loaded {
            return false;
        }
        self.perms.is_private != self.perms.base_is_private
            || self.perms.targets.iter().any(|t| t.dirty())
    }

    fn forum_dirty(&self) -> bool {
        match (&self.forum.settings, &self.forum.base) {
            (Some(s), Some(b)) => !forum_eq(s, b),
            _ => false,
        }
    }


}

/// Compares the forum fields the UI can edit (React dirty diff, minus server-only fields).
fn forum_eq(a: &ForumSettings, b: &ForumSettings) -> bool {
    a.default_sort_order == b.default_sort_order
        && a.post_template == b.post_template
        && a.require_tag == b.require_tag
        && a.default_auto_archive_duration == b.default_auto_archive_duration
        && a.allow_voting == b.allow_voting
        && a.allow_downvotes == b.allow_downvotes
        && a.is_qa_mode == b.is_qa_mode
        && a.default_layout == b.default_layout
        && forum::normalize_guidelines(&a.guidelines) == forum::normalize_guidelines(&b.guidelines)
        && a.min_title_length == b.min_title_length
        && a.max_title_length == b.max_title_length
}

impl HomeView {
    pub(crate) fn bench_channel_settings(&mut self, kind: &str, tab: &str, cx: &mut Context<Self>) {
        let mut state = ChannelSettingsState::new("qa-guild".into(), "qa-chat".into(), "test-kanalı".into(), kind.into(), cx);
        state.active = state.tabs().into_iter().find(|item| item.id == tab).expect("invalid channel benchmark tab").id;
        state.name.update(cx, |input, cx| input.set_text("test-kanalı", cx));
        state.general.loaded = true;
        state.general.channel_type = kind.into();
        state.general.base_name = "test-kanalı".into();
        state.general.bitrate = 64;
        state.general.base_bitrate = 64;
        state.perms.loaded = true;
        state.webhooks.loaded = true;
        state.webhooks.items = (1..=8).map(|i| crate::rest::webhooks::Webhook {
            id: i.to_string(), guild_id: "qa-guild".into(), channel_id: "qa-chat".into(),
            name: format!("Örnek entegrasyon {i}"), is_active: true, ..Default::default()
        }).collect();
        state.forum.loaded = true;
        state.forum.tags_loaded = true;
        if kind == "forum" {
            use crate::rest::types::forum::{ForumSettings, ItemLayout, ItemSortOrder};
            let settings = ForumSettings {
                default_sort_order: ItemSortOrder::LatestActivity,
                post_template: String::new(), require_tag: false, auto_archive_days: 7,
                auto_lock_days: 0, default_auto_archive_duration: 1440, allow_voting: true,
                allow_downvotes: false, is_qa_mode: false, max_pinned_posts: 5,
                default_layout: ItemLayout::List, allow_private: false,
                guidelines: "Başlık ve içerik konuya uygun olmalı.".into(), slowmode_seconds: 0,
                min_title_length: 1, max_title_length: 100, min_content_length: 0,
            };
            let field = |value: &str, cx: &mut Context<Self>| cx.new(|cx| {
                let mut input = TextInput::new("", false, cx);
                input.set_text(value, cx);
                input
            });
            state.forum.guidelines = Some(field(&settings.guidelines, cx));
            state.forum.template = Some(field("", cx));
            state.forum.min_title = Some(field("1", cx));
            state.forum.max_title = Some(field("100", cx));
            state.forum.base = Some(settings.clone());
            state.forum.settings = Some(settings);
        }
        self.channel_settings = Some(state);
    }

    /// Opens the channel settings panel for `channel_id` and loads its data.
    pub(crate) fn open_channel_settings(
        &mut self,
        guild_id: String,
        channel_id: String,
        channel_name: String,
        channel_type: String,
        cx: &mut Context<Self>,
    ) {
        let state = ChannelSettingsState::new(guild_id.clone(), channel_id.clone(), channel_name, channel_type, cx);
        let voice = matches!(state.channel_type.as_str(), "voice" | "stage");
        self.channel_settings = Some(state);
        if voice { self.cs_screen_drawing(None, cx); }
        self.load_channel_settings_details(guild_id, channel_id, cx);
        cx.notify();
    }

    pub(crate) fn close_channel_settings(&mut self, cx: &mut Context<Self>) {
        if self.channel_settings.is_some() {
            self.channel_settings = None;
            if self.message_ui.emoji_picker.as_ref().is_some_and(|p| matches!(p.source, crate::chat::emoji_picker::Source::Field(_))) { self.message_ui.emoji_picker = None; }
            cx.notify();
        }
    }

    fn cs_select_tab(&mut self, id: &'static str, cx: &mut Context<Self>) {
        if self.cs_block_navigation(cx) {
            return;
        }
        let Some(state) = self.channel_settings.as_mut() else { return };
        if state.active == id || (state.channel_type == "url" && !matches!(id, "general" | "permissions")) {
            return;
        }
        state.active = id;
        state.motion.tab_changed();
        state.content_scroll.set_offset(gpui::point(px(0.0), px(0.0)));
        // Lazily load the tab's data on first open.
        let (guild, channel) = (state.guild_id.clone(), state.channel_id.clone());
        match id {
            "permissions" if !state.perms.loaded => self.load_channel_permissions(guild, channel, cx),
            "webhooks" if !state.webhooks.loaded => self.load_channel_webhooks(guild, channel, cx),
            "forum" if !state.forum.loaded => self.load_channel_forum(guild, channel, cx),
            _ => cx.notify(),
        }
    }

    /// Loads channel details into the General form (React `getChannelDetails`).
    // This permission has its own manager-only endpoint, independent of
    // pending edits to the channel name, bitrate or unrelated channel flags.
    fn cs_screen_drawing(&mut self, enabled: Option<bool>, cx: &mut Context<Self>) {
        let Some(session) = self.data().map(|data| data.session.clone()) else { return };
        let Some(state) = self.channel_settings.as_mut() else { return };
        if state.drawing_pending { return; }
        let instance = state.name.entity_id();
        state.drawing_pending = true;
        let path = format!("/api/v1/voice/rooms/{}/{}/screen-drawing", state.guild_id, state.channel_id);
        let task = cx.background_spawn(async move {
            let api = crate::app_api::AppApi::for_session(session, 0)?;
            if let Some(value) = enabled {
                api.request_json::<serde_json::Value>(reqwest::Method::PUT, &path, &serde_json::json!({"enabled":value}))
            } else {
                api.get::<serde_json::Value>(&path, Vec::new())
            }
        });
        cx.spawn(async move |this, cx| {
            let result = task.await.ok().and_then(|v| v["enabled"].as_bool());
            let _ = this.update(cx, |this, cx| {
                let Some(state) = this.channel_settings.as_mut().filter(|s| s.name.entity_id() == instance) else { return };
                state.drawing_pending = false;
                if let Some(value) = result {
                    state.screen_drawing = Some(value);
                } else if enabled.is_some() {
                    this.toast(crate::auth::ToastKind::Error, crate::i18n::tr("screenPen.failed"), "", cx);
                }
                cx.notify();
            });
        }).detach();
        cx.notify();
    }

    fn load_channel_settings_details(&mut self, guild_id: String, channel_id: String, cx: &mut Context<Self>) {
        let Some(session) = self.data().map(|data| data.session.clone()) else { return };
        let Some(state) = self.channel_settings.as_ref() else { return };
        let instance = state.name.entity_id();
        let is_url = state.channel_type == "url";
        let task = cx.background_spawn(async move {
            let api = crate::app_api::AppApi::for_session(session, 0)?;
            let details = crate::rest::channels::get_channel_details(&api, &guild_id, &channel_id)?;
            let destination = if is_url || details.r#type == ItemChannelType::Url {
                Some(crate::url_channel::fetch(&api, &guild_id, &channel_id)?.to_string())
            } else {
                None
            };
            Ok::<_, crate::api::ApiError>((details, destination))
        });
        cx.spawn(async move |this, cx| {
            let result = task.await;
            this.update(cx, |this, cx| {
                let Some(state) = this.channel_settings.as_mut().filter(|s| s.name.entity_id() == instance) else { return };
                if let Ok((data, destination)) = result {
                    apply_general(state, &data, cx);
                    if let Some(destination) = destination {
                        state.channel_type = "url".into();
                        state.general.channel_type = "url".into();
                        state.url.get_or_insert_with(|| crate::url_channel::input(cx))
                            .update(cx, |input, cx| input.set_text(&destination, cx));
                        state.general.base_url = destination;
                    }
                    cx.notify();
                } else if is_url {
                    this.close_channel_settings(cx);
                    this.toast(crate::auth::ToastKind::Error, crate::i18n::tr("serverSettings.channelSettings.loadError"), "", cx);
                }
            })
            .ok();
        })
        .detach();
    }

    pub(crate) fn load_channel_permissions(&mut self, _guild_id: String, _channel_id: String, cx: &mut Context<Self>) {
        self.permission_reload(crate::settings_permissions::Scope::Channel, cx);
    }

    fn load_channel_webhooks(&mut self, guild_id: String, channel_id: String, cx: &mut Context<Self>) {
        let Some(session) = self.data().map(|data| data.session.clone()) else { return };
        let Some(instance) = self.channel_settings.as_ref().map(|s| s.name.entity_id()) else { return };
        let task = cx.background_spawn(async move {
            let api = crate::app_api::AppApi::for_session(session, 0)?;
            crate::rest::webhooks::get_channel_webhooks(&api, &guild_id, &channel_id)
        });
        cx.spawn(async move |this, cx| {
            let result = task.await;
            this.update(cx, |this, cx| {
                let Some(state) = this.channel_settings.as_mut().filter(|s| s.name.entity_id() == instance) else { return };
                state.webhooks.loaded = true;
                match result {
                    Ok(items) => state.webhooks.items = items,
                    Err(_) => {}
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    fn load_channel_forum(&mut self, guild_id: String, channel_id: String, cx: &mut Context<Self>) {
        let Some(session) = self.data().map(|data| data.session.clone()) else { return };
        let Some(instance) = self.channel_settings.as_ref().map(|s| s.name.entity_id()) else { return };
        let tags_session = session.clone();
        let (tags_guild, tags_channel) = (guild_id.clone(), channel_id.clone());
        let task = cx.background_spawn(async move {
            let api = crate::app_api::AppApi::for_session(session, 0)?;
            crate::rest::forum::get_forum_settings(&api, &guild_id, &channel_id)
        });
        cx.spawn(async move |this, cx| {
            let result = task.await;
            this.update(cx, |this, cx| {
                let Some(state) = this.channel_settings.as_mut().filter(|s| s.name.entity_id() == instance) else { return };
                let loaded = result.ok();
                if let Some(settings) = &loaded {
                    state.forum.base = Some(settings.clone());
                    state.forum.settings = Some(settings.clone());
                }
                state.forum.loaded = true;
                if let Some(settings) = loaded {
                    this.cs_forum_inputs(&settings, cx);
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
        // The tags are fetched on their own (React `ForumTagsSettings`).
        let tags_task = cx.background_spawn(async move {
            let api = crate::app_api::AppApi::for_session(tags_session, 0)?;
            crate::rest::forum::get_forum_tags(&api, &tags_guild, &tags_channel)
        });
        cx.spawn(async move |this, cx| {
            let result = tags_task.await;
            this.update(cx, |this, cx| {
                let Some(state) = this.channel_settings.as_mut() else { return };
                state.forum.tags = result.unwrap_or_default();
                state.forum.tags_loaded = true;
                cx.notify();
            })
            .ok();
        })
        .detach();
    }



    fn cs_save_general(&mut self, cx: &mut Context<Self>) {
        let Some(session) = self.data().map(|data| data.session.clone()) else { return };
        let Some(state) = self.channel_settings.as_mut() else { return };
        if state.saving || !state.general_dirty(cx) {
            return;
        }
        let name = state.name.read(cx).text().to_owned();
        let topic = state.topic.read(cx).text().to_owned();
        if state.general_invalid(cx) {
            return;
        }
        let g = state.general.clone();
        let (guild, channel) = (state.guild_id.clone(), state.channel_id.clone());
        let mut payload = ChannelSettingsPayload::default();
        if name != g.base_name {
            payload.name = Some(name.clone());
        }
        let submitted_url = state.url.as_ref().map(|input| input.read(cx).text().to_owned());
        if let Some(raw) = submitted_url.as_deref().filter(|raw| *raw != g.base_url) {
            let Some(url) = crate::url_channel::parse(raw) else { return };
            payload.url = Some(url.to_string());
        }
        let saved_url = payload.url.clone();
        if topic != g.base_topic {
            payload.topic = Some(topic.clone());
        }
        if g.nsfw != g.base_nsfw {
            payload.is_nsfw = Some(g.nsfw);
        }
        if g.slowmode != g.base_slowmode {
            payload.slowmode_seconds = Some(g.slowmode);
        }
        if g.bitrate != g.base_bitrate { payload.bitrate = Some(g.bitrate); }
        if g.user_limit != g.base_user_limit { payload.user_limit = Some(g.user_limit); }
        if g.avatar_removed { payload.avatar_url = Some(String::new()); }
        let saved = g.clone();
        let target = (guild.clone(), channel.clone());
        let instance = state.name.entity_id();
        state.saving = true;
        cx.notify();
        let task = cx.background_spawn(async move {
            let api = crate::app_api::AppApi::for_session(session, 0)?;
            if let Some(file) = g.avatar_upload {
                let form = crate::rest::Multipart::from_fields(&payload)?.file("avatar", (*file).clone());
                crate::rest::channels::update_channel_settings_with_file(&api, &guild, &channel, &form)
            } else {
                crate::rest::channels::update_channel_settings(&api, &guild, &channel, &payload)
            }
        });
        cx.spawn(async move |this, cx| {
            let result = task.await;
            this.update(cx, |this, cx| {
                let Some(state) = this.channel_settings.as_mut().filter(|s| (s.guild_id.as_str(), s.channel_id.as_str()) == (target.0.as_str(), target.1.as_str()) && s.name.entity_id() == instance) else { return };
                state.saving = false;
                if let Ok(updated) = &result {
                    state.general.base_name = name.clone();
                    state.general.base_topic = topic;
                    if let (Some(input), Some(saved_url)) = (&state.url, saved_url) {
                        if Some(input.read(cx).text()) == submitted_url.as_deref() {
                            input.update(cx, |input, cx| input.set_text(&saved_url, cx));
                        }
                        state.general.base_url = saved_url;
                    }
                    state.general.base_nsfw = saved.nsfw;
                    state.general.base_slowmode = saved.slowmode;
                    state.general.base_bitrate = saved.bitrate;
                    state.general.base_user_limit = saved.user_limit;
                    if saved.avatar_upload.is_some() || saved.avatar_removed {
                        state.general.avatar_url = updated.updated.get("avatar_url").and_then(|v| v.as_str()).filter(|s| !s.is_empty()).map(str::to_owned);
                        state.general.avatar_upload = None;
                        state.general.avatar_preview = None;
                        state.general.avatar_removed = false;
                    }
                    let committed_name = updated.updated.get("name").and_then(|value| value.as_str())
                        .map(decode_entities).unwrap_or_else(|| name.clone());
                    let committed_topic = updated.updated.get("topic").map(|value| decode_entities(value.as_str().unwrap_or_default()))
                        .unwrap_or_else(|| state.general.base_topic.clone());
                    if state.name.read(cx).text() == name {
                        state.name.update(cx, |input, cx| input.set_text(&committed_name, cx));
                    }
                    if state.topic.read(cx).text() == state.general.base_topic {
                        state.topic.update(cx, |input, cx| input.set_text(&committed_topic, cx));
                    }
                    state.general.base_name = committed_name.clone();
                    state.general.base_topic = committed_topic;
                    state.channel_name = committed_name;
                    // Only mirror an age change included in this request. A topic
                    // edit must not reset consent or undo a concurrent server edit.
                    if saved.nsfw != saved.base_nsfw {
                        let age = serde_json::json!({
                            "guild_id": target.0, "channel_id": target.1, "changes": {"is_nsfw": saved.nsfw}
                        });
                        this.channel_event("channel_updated", &age, cx);
                        this.room_permissions_changed("channel_updated", &age, cx);
                    }
                    if let Some(avatar) = updated.updated.get("avatar_url") {
                        this.channel_event("channel_updated", &serde_json::json!({
                            "guild_id": target.0, "channel_id": target.1, "changes": {"avatar_url": avatar}
                        }), cx);
                    }
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    pub(crate) fn cs_save_permissions(&mut self, cx: &mut Context<Self>) {
        self.permission_save(crate::settings_permissions::Scope::Channel, cx);
    }

    fn cs_save_forum(&mut self, cx: &mut Context<Self>) {
        let Some(session) = self.data().map(|data| data.session.clone()) else { return };
        let Some(state) = self.channel_settings.as_mut() else { return };
        if state.forum.saving || !state.forum_dirty() {
            return;
        }
        let (Some(cur), Some(base)) = (state.forum.settings.clone(), state.forum.base.clone()) else { return };
        let (guild, channel) = (state.guild_id.clone(), state.channel_id.clone());
        let instance = state.name.entity_id();
        let payload = forum_payload(&cur, &base);
        state.forum.saving = true;
        cx.notify();
        let task = cx.background_spawn(async move {
            let api = crate::app_api::AppApi::for_session(session, 0)?;
            crate::rest::forum::update_forum_settings(&api, &guild, &channel, &payload)
        });
        cx.spawn(async move |this, cx| {
            let result = task.await;
            this.update(cx, |this, cx| {
                let Some(state) = this.channel_settings.as_mut().filter(|s| s.name.entity_id() == instance) else { return };
                state.forum.saving = false;
                match result {
                    Ok(settings) => {
                        let unchanged = state.forum.settings.as_ref().is_some_and(|draft| forum_eq(draft, &cur));
                        state.forum.base = Some(settings.clone());
                        if unchanged {
                            state.forum.settings = Some(settings.clone());
                            this.cs_forum_fill_inputs(&settings, cx);
                        }
                    }
                    Err(_) => {}
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    /// Removes a target's channel permission override (React `removeChannelPermissionById`).
    pub(crate) fn cs_remove_permission(&mut self, permission_id: String, cx: &mut Context<Self>) {
        self.permission_remove(crate::settings_permissions::Scope::Channel, permission_id, cx);
    }

    /// Opens the "Give access" picker and loads roles + members.
    pub(crate) fn cs_open_picker(&mut self, cx: &mut Context<Self>) {
        self.permission_open_picker(crate::settings_permissions::Scope::Channel, cx);
    }

    /// Assigns the picked roles/members (React `assignBulkPermissions`) and reloads permissions.
    pub(crate) fn cs_assign(&mut self, cx: &mut Context<Self>) {
        self.permission_assign(crate::settings_permissions::Scope::Channel, cx);
    }

    fn cs_create_webhook(&mut self, cx: &mut Context<Self>) {
        let Some(session) = self.data().map(|data| data.session.clone()) else { return };
        let Some(state) = self.channel_settings.as_mut() else { return };
        if state.webhooks.busy || state.webhooks.items.len() >= 15 {
            return;
        }
        let (guild, channel) = (state.guild_id.clone(), state.channel_id.clone());
        let instance = state.name.entity_id();
        state.webhooks.busy = true;
        cx.notify();
        let task = cx.background_spawn(async move {
            let api = crate::app_api::AppApi::for_session(session, 0)?;
            crate::rest::webhooks::create_webhook(&api, &guild, &channel)
        });
        cx.spawn(async move |this, cx| {
            let result = task.await;
            this.update(cx, |this, cx| {
                let Some(state) = this.channel_settings.as_mut().filter(|s| s.name.entity_id() == instance) else { return };
                state.webhooks.busy = false;
                match result {
                    Ok(created) => state.webhooks.items.push(created),
                    Err(_) => {}
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    fn cs_delete_webhook(&mut self, webhook_id: String, cx: &mut Context<Self>) {
        let Some(session) = self.data().map(|data| data.session.clone()) else { return };
        let Some(state) = self.channel_settings.as_mut() else { return };
        if state.webhooks.busy { return; }
        let instance = state.name.entity_id();
        state.webhooks.busy = true;
        state.webhooks.confirm_delete = None;
        cx.notify();
        let wid = webhook_id.clone();
        let task = cx.background_spawn(async move {
            let api = crate::app_api::AppApi::for_session(session, 0)?;
            crate::rest::webhooks::delete_webhook(&api, &wid)
        });
        cx.spawn(async move |this, cx| {
            let result = task.await;
            this.update(cx, |this, cx| {
                let Some(state) = this.channel_settings.as_mut().filter(|s| s.name.entity_id() == instance) else { return };
                state.webhooks.busy = false;
                match result {
                    Ok(_) => state.webhooks.items.retain(|w| w.id != webhook_id),
                    Err(_) => {}
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }
}

/// Copies loaded channel details into the General form + baselines and the perms is_private baseline.
fn apply_general(state: &mut ChannelSettingsState, data: &ChannelDetailsResponse, cx: &mut Context<HomeView>) {
    let name = decode_entities(&data.name);
    let topic = decode_entities(data.topic.as_deref().unwrap_or(""));
    state.name.update(cx, |i, cx| i.set_text(&name, cx));
    state.topic.update(cx, |i, cx| i.set_text(&topic, cx));
    let slowmode = if data.slowmode_seconds != 0 { data.slowmode_seconds } else { data.rate_limit_per_user };
    state.general = ChannelGeneralForm {
        loaded: true,
        avatar_url: data.avatar_url.clone(),
        nsfw: data.is_nsfw,
        slowmode,
        channel_type: channel_type_str(&data.r#type),
        base_name: name,
        base_topic: topic,
        base_nsfw: data.is_nsfw,
        base_slowmode: slowmode,
        bitrate: data.bitrate.unwrap_or(64000),
        user_limit: data.user_limit.filter(|n| *n >= 2).unwrap_or(2),
        base_bitrate: data.bitrate.unwrap_or(64000),
        base_user_limit: data.user_limit.filter(|n| *n >= 2).unwrap_or(2),
        custom_user_limit: ![2, 4, 8, 15, 25].contains(&data.user_limit.unwrap_or(2)),
        ..Default::default()
    };
    let limit = state.general.user_limit.to_string();
    state.user_limit_input.update(cx, |input, cx| input.set_text(&limit, cx));
    // Seed the perms visibility baseline so the Permissions tab opens consistent.
    state.perms.is_private = data.is_private;
    state.perms.base_is_private = data.is_private;
}

fn channel_type_str(t: &ItemChannelType) -> String {
    match t {
        ItemChannelType::Text => "text",
        ItemChannelType::Voice => "voice",
        ItemChannelType::Announcement => "announcement",
        ItemChannelType::Rules => "rules",
        ItemChannelType::Stage => "stage",
        ItemChannelType::Forum => "forum",
        ItemChannelType::Thread => "thread",
        ItemChannelType::Stream => "stream",
        ItemChannelType::App => "app",
        ItemChannelType::Url => "url",
        ItemChannelType::Other => "text",
    }
    .to_owned()
}

/// Copies loaded channel permissions into the perms form targets + baselines.

/// Builds the forum PATCH payload from the changed UI fields (React `save` diff).
fn forum_payload(
    cur: &ForumSettings,
    base: &ForumSettings,
) -> crate::rest::types::forum::UpdateForumSettingsPayload {
    let mut p = crate::rest::types::forum::UpdateForumSettingsPayload::default();
    if cur.default_sort_order != base.default_sort_order {
        p.default_sort_order = Some(cur.default_sort_order.clone());
    }
    if cur.post_template != base.post_template {
        p.post_template = Some(cur.post_template.clone());
    }
    if cur.require_tag != base.require_tag {
        p.require_tag = Some(cur.require_tag);
    }
    if cur.default_auto_archive_duration != base.default_auto_archive_duration {
        p.default_auto_archive_duration = Some(cur.default_auto_archive_duration);
    }
    if cur.allow_voting != base.allow_voting {
        p.allow_voting = Some(cur.allow_voting);
    }
    if cur.allow_downvotes != base.allow_downvotes {
        p.allow_downvotes = Some(cur.allow_downvotes);
    }
    if cur.is_qa_mode != base.is_qa_mode {
        p.is_qa_mode = Some(cur.is_qa_mode);
    }
    if cur.default_layout != base.default_layout {
        p.default_layout = Some(cur.default_layout.clone());
    }
    if forum::normalize_guidelines(&cur.guidelines) != forum::normalize_guidelines(&base.guidelines) {
        p.guidelines = Some(cur.guidelines.clone());
    }
    if cur.min_title_length != base.min_title_length {
        p.min_title_length = Some(cur.min_title_length);
    }
    if cur.max_title_length != base.max_title_length {
        p.max_title_length = Some(cur.max_title_length);
    }
    p
}

// ---------------------------------------------------------------------------
// Tab bodies.
// ---------------------------------------------------------------------------



pub(crate) fn toggle_row(
    id: &'static str,
    title: &str,
    desc: &str,
    on: bool,
    handler: impl Fn(&gpui::ClickEvent, &mut Window, &mut gpui::App) + 'static,
) -> AnyElement {
    jubbio_ui::SwitchCard::new(gpui::ElementId::Name(gpui::SharedString::from(format!("{id}-card"))), SharedString::from(title.to_owned()), on)
        .description(SharedString::from(desc.to_owned()))
        .on_toggle(handler)
        .into_any_element()
}

impl HomeView {
    /// Webhooks tab (React `ChannelWebhooksSettings`): list + create + copy token/url + delete.
    /// Name/avatar editing needs a native file picker and inline editor; the list, create, copy and
    /// delete actions are the achievable subset (like Slint).
    fn cs_webhooks(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let state = self.channel_settings.as_ref().expect("open");
        if !state.webhooks.loaded {
            return div()
                .py(px(48.0))
                .flex()
                .justify_center()
                .child(crate::ui::spinner("cs-wh-load", 28.0, Theme::text_muted()))
                .into_any_element();
        }
        let items = state.webhooks.items.clone();
        let busy = state.webhooks.busy;
        let count = items.len();

        let create_btn = div()
            .id("cs-wh-create")
            .px(px(12.0))
            .py(px(6.0))
            .flex()
            .items_center()
            .gap(px(6.0))
            .rounded(px(8.0))
            .bg(Theme::accent_primary())
            .text_size(px(13.0))
            .font(crate::theme::inter(FontWeight::SEMIBOLD))
            .text_color(Theme::on_accent_button())
            .when(busy || count >= 15, |d| d.opacity(0.6))
            .when(!busy && count < 15, |d| d.cursor_pointer().hover(|s| s.bg(Theme::accent_primary_hover())))
            .on_click(cx.listener(|this, _, _, cx| this.cs_create_webhook(cx)))
            .child(icon("icons/lucide-plus.svg", 14.0, Theme::on_accent_button()))
            .child(SharedString::from(crate::i18n::tr("serverSettings.channelSettings.webhooks.createNew")));

        let header = div()
            .flex()
            .items_center()
            .justify_between()
            .child(crate::ui::SectionHeader::new(&crate::i18n::tr("serverSettings.channelSettings.webhooks.title")).icon("icons/lucide-webhook.svg").description(&crate::i18n::tr("serverSettings.channelSettings.webhooks.description")).mb(8.0).element())
            .when(count < 15, |d| d.child(create_btn));

        let body = if items.is_empty() {
            div()
                .py(px(48.0))
                .flex()
                .flex_col()
                .items_center()
                .gap(px(12.0))
                .child(icon("icons/lucide-webhook.svg", 48.0, Theme::text_muted()))
                .child(
                    div()
                        .text_size(px(15.0))
                        .font(crate::theme::inter(FontWeight::SEMIBOLD))
                        .text_color(Theme::text_secondary())
                        .child(SharedString::from(crate::i18n::tr("serverSettings.channelSettings.webhooks.empty"))),
                )
                .into_any_element()
        } else {
            let mut list = div()
                .flex()
                .flex_col()
                .rounded(px(12.0))
                .border_1()
                .border_color(Theme::border_default())
                .bg(alpha(Theme::surface_raised(), 0.5))
                .overflow_hidden();
            for webhook in &items {
                list = list.child(self.cs_webhook_row(webhook, cx));
                if self.channel_settings.as_ref().and_then(|s| s.webhooks.edit.as_ref()).is_some_and(|e| e.id == webhook.id) {
                    if let Some(panel) = self.cs_webhook_edit_panel(cx) {
                        list = list.child(panel);
                    }
                }
            }
            list.into_any_element()
        };

        div()
            .flex()
            .flex_col()
            .gap(px(16.0))
            .child(header)
            .child(body)
            .child(
                div()
                    .text_size(px(12.0))
                    .text_color(Theme::text_muted())
                    .child(SharedString::from(crate::i18n::format(
                        "serverSettings.channelSettings.webhooks.limitInfo",
                        &[("current", &count.to_string()), ("max", "15")],
                    ))),
            )
            .into_any_element()
    }

    fn cs_webhook_row(&mut self, webhook: &Webhook, cx: &mut Context<Self>) -> AnyElement {
        let wid = webhook.id.clone();
        let follower = webhook.source_channel_id.is_some();
        let token = webhook.token.clone();
        let url = format!("https://gateway.jubbio.com/api/v1/webhooks/{}/{}", webhook.id, webhook.token);
        let avatar = webhook.avatar_url.clone();
        let tile = match avatar.filter(|u| !u.is_empty()).and_then(|u| self.remote_picture(&u, 80, Some(40.0), 8.0, cx)) {
            Some(picture) => picture,
            None => icon("icons/lucide-webhook.svg", 20.0, Theme::text_tertiary()).into_any_element(),
        };
        div()
            .flex()
            .items_center()
            .gap(px(12.0))
            .px(px(16.0))
            .py(px(12.0))
            .border_b_1()
            .border_color(alpha(Theme::border_default(), 0.5))
            .child(
                div()
                    .size(px(40.0))
                    .flex_none()
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded(px(8.0))
                    .overflow_hidden()
                    .bg(alpha(Theme::surface_overlay(), 0.7))
                    .child(tile),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .child(
                        div()
                            .truncate()
                            .text_size(px(15.0))
                            .font(crate::theme::inter(FontWeight::MEDIUM))
                            .text_color(Theme::text_secondary())
                            .child(SharedString::from(webhook.name.clone())),
                    )
                    .child(
                        div()
                            .truncate()
                            .text_size(px(13.0))
                            .text_color(Theme::text_tertiary())
                            .child(SharedString::from(format!("ID: {wid}"))),
                    ),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.0))
                    .flex_none()
                    .when(follower, |row| row.child(icon(crate::server::channel_type_icon("announcement"), 18., tw::orange_400()))
                        .child(crate::i18n::tr("announcement.followedChannel")))
                    .when(!follower, |row| row.child(cs_icon_button("cs-wh-url", &webhook.id, "icons/solar-link-bold-duotone.svg", crate::i18n::tr("serverSettings.channelSettings.webhooks.copyUrl"), {
                        let url = url.clone();
                        cx.listener(move |this, _, _, cx| {
                            cx.write_to_clipboard(gpui::ClipboardItem::new_string(url.clone()));
                            this.toast(crate::auth::ToastKind::Success, crate::i18n::tr("serverSettings.channelSettings.webhooks.urlCopied"), "", cx);
                        })
                    }))
                    .child(cs_icon_button("cs-wh-token", &webhook.id, "icons/solar-copy-bold-duotone.svg", crate::i18n::tr("serverSettings.channelSettings.webhooks.copyToken"), {
                        let token = token.clone();
                        cx.listener(move |this, _, _, cx| {
                            cx.write_to_clipboard(gpui::ClipboardItem::new_string(token.clone()));
                            this.toast(crate::auth::ToastKind::Success, crate::i18n::tr("serverSettings.channelSettings.webhooks.tokenCopied"), "", cx);
                        })
                    }))
                    .child(cs_icon_button("cs-wh-edit", &webhook.id, "icons/solar-pen-bold-duotone.svg", crate::i18n::tr("serverSettings.channelSettings.webhooks.edit"), {
                        let webhook = webhook.clone();
                        cx.listener(move |this, _, _, cx| this.cs_start_webhook_edit(&webhook, cx))
                    })))
                    .child(
                        div()
                            .id(gpui::ElementId::Name(gpui::SharedString::from(format!("cs-wh-del-{wid}"))))
                            .size(px(32.0))
                            .flex()
                            .items_center()
                            .justify_center()
                            .rounded(px(8.0))
                            .bg(alpha(tw::red_500(), 0.1))
                            .cursor_pointer()
                            .hover(|s| s.bg(alpha(tw::red_500(), 0.2)))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                if let Some(state) = this.channel_settings.as_mut() {
                                    state.webhooks.confirm_delete = Some(wid.clone());
                                    cx.notify();
                                }
                            }))
                            .child(icon("icons/solar-trash-bin-trash-bold-duotone.svg", 16.0, tw::red_400())),
                    ),
            )
            .into_any_element()
    }

    /// The "Give access" picker dialog (React `GiveAccessToTheChannel`).
    /// Confirm dialogs: delete channel, delete webhook (React `ConfirmDialog`).
    fn cs_confirm_dialog(&mut self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let state = self.channel_settings.as_ref()?;
        if state.general.confirm_to_text {
            let view = cx.entity();
            return Some(crate::ui::ConfirmDialog::new("cs-announcement-confirm", crate::i18n::tr("announcement.channelToggle"))
                .description(crate::i18n::tr("announcement.convertToTextConfirm"))
                .icon(crate::server::channel_type_icon("announcement")).danger()
                .on_confirm(cx.listener(|this, _, _, cx| this.cs_convert_announcement(cx)))
                .on_cancel(cx.listener(|this, _, _, cx| {
                    if let Some(state) = &mut this.channel_settings { state.general.confirm_to_text = false; }
                    cx.notify();
                }))
                .on_dismiss(move |_, cx| view.update(cx, |this, cx| {
                    if let Some(state) = &mut this.channel_settings { state.general.confirm_to_text = false; }
                    cx.notify();
                })).into_any_element());
        }
        if state.confirm_delete {
            let name = state.channel_name.clone();
            return Some(cs_confirm(
                &crate::i18n::tr("serverSettings.channelSettings.deleteChannel"),
                &format!("#{name}"),
                &crate::i18n::tr("serverSettings.channelSettings.deleteChannelConfirmDesc"),
                cx.listener(|this, _, _, cx| {
                    if let Some(state) = this.channel_settings.as_ref() {
                        let (guild, channel) = (state.guild_id.clone(), state.channel_id.clone());
                        this.cs_delete_channel(guild, channel, cx);
                    }
                }),
                cx.listener(|this, _, _, cx| {
                    if let Some(state) = this.channel_settings.as_mut() {
                        state.confirm_delete = false;
                        cx.notify();
                    }
                }),
                cx,
            ));
        }
        if let Some(wid) = state.webhooks.confirm_delete.clone() {
            let name = state.webhooks.items.iter().find(|w| w.id == wid).map(|w| w.name.clone()).unwrap_or_default();
            let wid2 = wid.clone();
            return Some(cs_confirm(
                &crate::i18n::tr("serverSettings.channelSettings.webhooks.deleteTitle"),
                &name,
                &crate::i18n::tr("serverSettings.channelSettings.webhooks.deleteDesc"),
                cx.listener(move |this, _, _, cx| this.cs_delete_webhook(wid2.clone(), cx)),
                cx.listener(|this, _, _, cx| {
                    if let Some(state) = this.channel_settings.as_mut() {
                        state.webhooks.confirm_delete = None;
                        cx.notify();
                    }
                }),
                cx,
            ));
        }
        None
    }

    /// Deletes the channel (React `onChannelDeleted` → delete) then closes the panel.
    fn cs_delete_channel(&mut self, guild_id: String, channel_id: String, cx: &mut Context<Self>) {
        let Some(session) = self.data().map(|data| data.session.clone()) else { return };
        let task = cx.background_spawn(async move {
            let api = crate::app_api::AppApi::for_session(session, 0)?;
            crate::rest::channels::delete_channel(&api, &guild_id, &channel_id)
        });
        cx.spawn(async move |this, cx| {
            let result = task.await;
            this.update(cx, |this, cx| {
                if result.is_ok() {
                    this.close_channel_settings(cx);
                } else if let Some(state) = this.channel_settings.as_mut() {
                    state.confirm_delete = false;
                    cx.notify();
                }
            })
            .ok();
        })
        .detach();
    }
}

/// A 32px square icon button (webhook copy actions).
fn cs_icon_button(
    prefix: &'static str,
    key: &str,
    icon_path: &'static str,
    tooltip: &'static str,
    handler: impl Fn(&gpui::ClickEvent, &mut Window, &mut gpui::App) + 'static,
) -> AnyElement {
    crate::ui::IconButton::new(gpui::SharedString::from(format!("{prefix}-{key}")), icon_path)
        .tooltip(tooltip)
        .on_click(handler)
        .into_any_element()
}


/// Channel / webhook deletion confirm, on the shared `ConfirmDialog`.
pub(crate) fn cs_confirm(
    title: &str,
    name: &str,
    desc: &str,
    on_confirm: impl Fn(&gpui::ClickEvent, &mut Window, &mut gpui::App) + 'static,
    on_cancel: impl Fn(&gpui::ClickEvent, &mut Window, &mut gpui::App) + 'static,
    _cx: &mut Context<HomeView>,
) -> AnyElement {
    ConfirmDialog::new("cs-confirm", title.to_owned())
        .description(format!("{name} {desc}"))
        .icon("icons/solar-trash-bin-trash-bold-duotone.svg")
        .danger()
        .width(400.0)
        .show_close(false)
        .confirm_label(crate::i18n::tr("common.delete"))
        .on_confirm(on_confirm)
        .on_cancel(on_cancel)
        .into_any_element()
}

#[cfg(test)]
#[gpui::test]
fn topic_only_save_preserves_age_consent_and_does_not_replay_stale_flags(cx: &mut gpui::TestAppContext) {
    use crate::home::Fetch;
    use serde_json::json;
    cx.update(jubbio_ui::init);
    for original in [true, false] {
        let home = cx.new(|cx| {
            let mut home = HomeView::create(cx, false);
            home.bench_start("channel-settings/text/general".into(), cx);
            home
        });
        cx.run_until_parked();
        let (session, requests) = crate::app_api::fixture_session(vec![
            json!({"channel_id":"qa-chat","updated":{"topic":"new topic"}}),
        ]);
        home.update(cx, |home, cx| {
            home.data_mut().unwrap().session = session;
            let server = home.server.as_mut().unwrap();
            server.channel = Some("qa-chat".into());
            let Fetch::Ready(list) = &mut server.channels else { panic!() };
            let channel = list.iter_mut().flat_map(|g| &mut g.channels).find(|c| c.id == "qa-chat").unwrap();
            channel.is_nsfw = true;
            home.channel_sync.finish("qa-guild", Some(list.clone()), std::time::Instant::now());
            let settings = home.channel_settings.as_mut().unwrap();
            // The form can predate another moderator marking this channel 18+.
            settings.general.base_nsfw = original;
            settings.general.nsfw = original;
            settings.topic.update(cx, |field, cx| field.set_text("new topic", cx));
            home.cs_save_general(cx);
        });
        cx.run_until_parked();
        assert_eq!(requests().len(), 1);
        home.update(cx, |home, _| {
            assert_eq!(home.channel_settings.as_ref().unwrap().general.base_topic, "new topic");
            assert!(home.current_room("qa-guild", "qa-chat").unwrap().is_nsfw);
            assert_eq!(home.server.as_ref().unwrap().channel.as_deref(), Some("qa-chat"));
        });
    }
}

#[cfg(test)]
#[gpui::test]
fn channel_avatar_follows_saves_and_other_members_in_the_sidebar(cx: &mut gpui::TestAppContext) {
    use crate::home::Fetch;
    use serde_json::json;

    cx.update(jubbio_ui::init);
    let home = cx.new(|cx| {
        let mut home = HomeView::create(cx, false);
        home.bench_start("channel-settings/text/general".into(), cx);
        home
    });
    cx.run_until_parked();
    let (session, requests) = crate::app_api::fixture_session(vec![
        json!({"channel_id":"qa-chat","updated":{"avatar_url":"mine.png"}}),
        json!({"channel_id":"qa-chat","updated":{"avatar_url":""}}),
    ]);
    home.update(cx, |home, cx| {
        home.data_mut().unwrap().session = session;
        let Fetch::Ready(list) = &home.server.as_ref().unwrap().channels else { panic!() };
        home.channel_sync.finish("qa-guild", Some(list.clone()), std::time::Instant::now());
        home.guild_rows.insert("qa-guild".into(), json!({"is_owner":true,"channels":[{"id":"qa-chat"}]}));
        let form = &mut home.channel_settings.as_mut().unwrap().general;
        form.avatar_upload = Some(crate::rest::Upload::new("mine.png", "image/png", vec![1, 2, 3]).into());
        home.cs_save_general(cx);
    });
    cx.run_until_parked();
    let check = |home: &HomeView, expected: Option<&str>| {
        let server = home.server.as_ref().unwrap();
        assert_eq!(server.channel.as_deref(), Some("qa-lobby"));
        let Fetch::Ready(list) = &server.channels else { panic!() };
        let row = list.iter().flat_map(|group| &group.channels).find(|row| row.id == "qa-chat").unwrap();
        assert_eq!(row.avatar_url.as_deref(), expected);
        assert_eq!(home.channel_settings.as_ref().unwrap().general.avatar_url.as_deref(), expected);
        assert_eq!(home.guild_rows["qa-guild"]["channels"][0]["avatar_url"], expected.unwrap_or_default());
    };
    home.update(cx, |home, cx| {
        check(home, Some("mine.png"));
        for (changes, expected) in [
            (json!({"avatar_url":"other.png"}), Some("other.png")),
            (json!({"topic":"new topic"}), Some("other.png")),
            (json!({"avatar_url":""}), None),
            (json!({"avatar_url":"again.png"}), Some("again.png")),
        ] {
            home.apply(vec![crate::gateway::parse_event("channel_updated", json!({
                "guild_id":"qa-guild", "channel_id":"qa-chat", "updated_by":2, "changes":changes
            }))], cx);
            check(home, expected);
        }
        home.channel_settings.as_mut().unwrap().general.avatar_removed = true;
        home.cs_save_general(cx);
    });
    cx.run_until_parked();
    home.update(cx, |home, _| check(home, None));
    assert!(requests().iter().all(|line| line.starts_with("PATCH /api/v1/channels/qa-guild/qa-chat ")));
}

#[cfg(test)]
#[gpui::test]
fn url_channel_settings_load_validate_reset_and_save(cx: &mut gpui::TestAppContext) {
    use serde_json::json;
    cx.update(jubbio_ui::init);
    let (session, requests) = crate::app_api::fixture_session(vec![
        json!({"id":"20","type":"url","name":"docs"}),
        json!({"url":"https://example.org/original"}),
        json!({"channel_id":"20","updated":{"url_changed":true}}),
    ]);
    let home = cx.new(|cx| {
        let mut home = HomeView::create(cx, false);
        home.bench_start("chat-search".into(), cx);
        home.data_mut().unwrap().session = session;
        home
    });
    home.update(cx, |home, cx| {
        home.open_channel_settings("qa-guild".into(), "20".into(), "docs".into(), "url".into(), cx);
    });
    cx.run_until_parked();
    home.update(cx, |home, cx| {
        let state = home.channel_settings.as_ref().unwrap();
        assert_eq!(state.tabs().iter().map(|t| t.id).collect::<Vec<_>>(), ["general", "permissions"]);
        assert_eq!(state.general.channel_type, "url");
        let url = state.url.clone().unwrap();
        assert_eq!(url.read(cx).text(), "https://example.org/original");
        url.update(cx, |input, cx| input.set_text("http:///missing", cx));
        assert!(state.general_dirty(cx) && state.general_invalid(cx));
        home.cs_save_general(cx);
        assert!(!home.channel_settings.as_ref().unwrap().saving);
        home.cs_reset(cx);
        assert_eq!(url.read(cx).text(), "https://example.org/original");
        url.update(cx, |input, cx| input.set_text("HTTPS://EXAMPLE.ORG", cx));
        home.cs_save_general(cx);
    });
    cx.run_until_parked();
    home.update(cx, |home, cx| {
        let state = home.channel_settings.as_ref().unwrap();
        assert_eq!(state.url.as_ref().unwrap().read(cx).text(), "https://example.org/");
        assert!(!state.general_dirty(cx));
    });
    let calls = requests();
    assert_eq!(calls.iter().map(|line| line.trim_end()).collect::<Vec<_>>(), [
        "GET /api/v1/channels/qa-guild/20/settings HTTP/1.1",
        "GET /api/v1/channels/qa-guild/20/url HTTP/1.1",
        "PATCH /api/v1/channels/qa-guild/20 HTTP/1.1",
    ]);
}
