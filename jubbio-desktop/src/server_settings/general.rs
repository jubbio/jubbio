//! GeneralSettings.tsx: one draft, four media targets, shared cropper and upload-type dialog.
use super::*;
use crate::rest::{Multipart, Upload};
use crate::ui::{Button, ButtonVariant, Dialog};
use gpui::{ImageSource, RenderImage};
use serde_json::{json, Value};
use std::sync::Arc;

const FILE_FIELDS: [&str; 4] = ["avatar", "banner", "splash", "discovery_splash"];
const URL_FIELDS: [&str; 4] = ["avatar_url", "banner_url", "splash_url", "discovery_splash_url"];
const PATCH_FIELDS: [&str; 10] = [
    "name",
    "description",
    "avatar_url",
    "banner_url",
    "splash_url",
    "discovery_splash_url",
    "is_public",
    "is_discoverable",
    "hide_offline",
    "default_notification_level",
];

#[derive(Clone, Default)]
pub(crate) struct MediaDraft {
    pub upload: Option<Arc<Upload>>,
    pub preview: Option<Arc<RenderImage>>,
    pub animated_preview: Option<Arc<gpui::Image>>,
    pub removed: bool,
    pub request: u64,
}

pub(super) fn url(form: &GeneralForm, index: usize) -> Option<&str> {
    match index {
        0 => form.avatar_url.as_deref(),
        1 => form.banner_url.as_deref(),
        2 => form.splash_url.as_deref(),
        _ => form.discovery_splash_url.as_deref(),
    }
}

fn values(form: &GeneralForm, name: &str, description: &str) -> Value {
    json!({"name": name, "description": description, "avatar_url":form.avatar_url, "banner_url":form.banner_url,
        "splash_url":form.splash_url, "discovery_splash_url":form.discovery_splash_url, "is_public":form.is_public,
        "is_discoverable":form.is_discoverable,"hide_offline":form.hide_offline,"default_notification_level":form.notification_level})
}

#[cfg(test)]
#[gpui::test]
fn server_settings_live_patch_preserves_unsaved_general_fields(cx: &mut gpui::TestAppContext) {
    cx.update(|cx| {
        jubbio_ui::init(cx);
        crate::input::bind_keys(cx);
        let view = cx.new(|cx| HomeView::create(cx, false));
        view.update(cx, |view, cx| {
            view.ss_fixture(cx);
            let state = view.server_settings.as_mut().unwrap();
            let base_name = state.general.base_name.clone();
            state.name.update(cx, |input, cx| input.set_text("Unsaved server name", cx));
            state.general.is_public = false;

            view.ss_general_patch("qa-guild", &json!({"description": "Updated remotely"}), cx);

            let state = view.server_settings.as_ref().unwrap();
            assert_eq!(state.name.read(cx).text(), "Unsaved server name");
            assert_eq!(state.general.base_name, base_name);
            assert!(!state.general.is_public);
            assert!(state.general.base_is_public);
            assert_eq!(state.desc.read(cx).text(), "Updated remotely");
            assert!(state.dirty(cx));
        });
    });
}

impl HomeView {
    
    pub(super) fn ss_general_load_members(&mut self, guild: String, cx: &mut Context<Self>) {
        let Some(instance) = self.server_settings.as_ref().map(|s| s.instance) else {
            return;
        };
        let target = guild.clone();
        self.run_in_background(
            move |api| crate::rest::guilds::get_guild_members(&api, &target, None),
            move |this, result, cx| {
                let Some(state) = this
                    .server_settings
                    .as_mut()
                    .filter(|s| s.guild_id == guild && s.instance == instance)
                else {
                    return;
                };
                if let Ok(page) = result {
                    if let Some(info) = page.page_info {
                        state.general_members = Some((info.total, info.online_count));
                    } else if let Some(rows) = page.members {
                        state.general_members = Some((rows.len() as i64, 0));
                    }
                    cx.notify();
                }
            },
            cx,
        );
    }

    /// Same partial-field semantics as useGuildGeneralSettingsSync / markPristine.
    pub(crate) fn ss_general_patch(&mut self, guild: &str, patch: &Value, cx: &mut Context<Self>) {
        let Some(state) = self.server_settings.as_mut().filter(|s| s.guild_id == guild) else {
            return;
        };
        if !PATCH_FIELDS.iter().any(|key| patch.get(*key).is_some()) {
            return;
        }
        state.general_revision = state.general_revision.wrapping_add(1);
        let draft = state.general.clone();
        let name = state.name.read(cx).text().to_owned();
        let description = state.desc.read(cx).text().to_owned();
        let mut merged = values(&draft, &draft.base_name, &draft.base_desc);
        merged["is_public"] = json!(draft.base_is_public);
        merged["is_discoverable"] = json!(draft.base_is_discoverable);
        merged["hide_offline"] = json!(draft.base_hide_offline);
        merged["default_notification_level"] = json!(draft.base_notification_level);
        for key in PATCH_FIELDS {
            if let Some(value) = patch.get(key) {
                merged[key] = value.clone();
            }
        }
        if let Ok(data) = serde_json::from_value::<GuildGeneralSettings>(merged) {
            apply_general(state, &data, cx);
            if name != draft.base_name {
                state.name.update(cx, |input, cx| input.set_text(&name, cx));
            }
            if description != draft.base_desc {
                state.desc.update(cx, |input, cx| input.set_text(&description, cx));
            }
            if draft.is_public != draft.base_is_public {
                state.general.is_public = draft.is_public;
            }
            if draft.is_discoverable != draft.base_is_discoverable {
                state.general.is_discoverable = draft.is_discoverable;
            }
            if draft.hide_offline != draft.base_hide_offline {
                state.general.hide_offline = draft.hide_offline;
            }
            if draft.notification_level != draft.base_notification_level {
                state.general.notification_level = draft.notification_level;
            }
            state.general.media = draft.media;
        }
        cx.notify();
    }

    pub(super) fn ss_general_save(&mut self, cx: &mut Context<Self>) {
        let Some(state) = self
            .server_settings
            .as_ref()
            .filter(|s| s.active == "general" && !s.saving)
        else {
            return;
        };
        let (guild, instance) = (state.guild_id.clone(), state.instance);
        if !self.resolved_guild_access(&guild).has(crate::permissions::MANAGE_GUILD) {
            return;
        }
        let form = state.general.clone();
        let name = state.name.read(cx).text().to_owned();
        let description = state.desc.read(cx).text().to_owned();
        let mut submitted = values(&form, &name, &description);
        for index in 0..4 {
            if form.media[index].removed {
                submitted[URL_FIELDS[index]] = Value::Null;
            }
        }
        let baseline = json!({"name":form.base_name,"description":form.base_desc,"is_public":form.base_is_public,
            "is_discoverable":form.base_is_discoverable,"hide_offline":form.base_hide_offline,"default_notification_level":form.base_notification_level});
        let mut payload = HashMap::<String, Value>::new();
        for key in [
            "name",
            "description",
            "is_public",
            "is_discoverable",
            "hide_offline",
            "default_notification_level",
        ] {
            if submitted[key] != baseline[key] {
                payload.insert(key.into(), submitted[key].clone());
            }
        }
        let has_media = form.media.iter().any(|m| m.upload.is_some() || m.removed);
        if payload.is_empty() && !has_media {
            return;
        }
        let state = self.server_settings.as_mut().unwrap();
        state.saving = true;
        state.general.error = None;
        cx.notify();
        let target = guild.clone();
        self.run_in_background(
            move |api| {
                if has_media {
                    let mut body = Multipart::new();
                    for (key, value) in &payload {
                        body = body.text(
                            key,
                            value.as_str().map(str::to_owned).unwrap_or_else(|| value.to_string()),
                        );
                    }
                    for index in 0..4 {
                        let media = &form.media[index];
                        if let Some(upload) = &media.upload {
                            body = body.file(FILE_FIELDS[index], (**upload).clone());
                        } else if media.removed && url(&form, index).is_some() {
                            body = body.text(URL_FIELDS[index], "");
                        }
                    }
                    crate::rest::guilds::update_general_settings(&api, &target, &body)
                } else {
                    crate::rest::guilds::update_general_settings_json(&api, &target, &payload)
                }
            },
            move |this, result, cx| {
                if !this
                    .server_settings
                    .as_ref()
                    .is_some_and(|s| s.guild_id == guild && s.instance == instance)
                {
                    return;
                }
                this.server_settings.as_mut().unwrap().saving = false;
                match result {
                    Ok(response) => {
                        let mut committed = submitted;
                        for key in PATCH_FIELDS {
                            if let Some(value) = response.get(key) {
                                committed[key] = value.clone();
                            }
                        }
                        if let Ok(data) = serde_json::from_value::<GuildGeneralSettings>(committed.clone()) {
                            let state = this.server_settings.as_mut().unwrap();
                            state.general_revision = state.general_revision.wrapping_add(1);
                            apply_general(state, &data, cx);
                        }
                        if let Some(summary) = this
                            .data_mut()
                            .and_then(|d| d.guilds.iter_mut().find(|g| g.id == guild))
                        {
                            if let Some(name) = committed["name"].as_str() {
                                summary.name = decode_entities(name);
                            }
                            crate::guild_update::image(&mut summary.avatar_url, &committed, "avatar_url");
                            crate::guild_update::image(&mut summary.banner_url, &committed, "banner_url");
                        }
                        if let Some(row) = this.guild_rows.get_mut(&guild) {
                            for key in PATCH_FIELDS {
                                row[key] = committed[key].clone();
                            }
                        }
                    }
                    Err(error) => {
                        if error.status == Some(403) && error.details.get("required_tier").is_some() {
                            this.server_settings.as_mut().unwrap().tier_error = Some(error.message.clone());
                        }
                        this.server_settings.as_mut().unwrap().general.error = Some(error.message.clone());
                    }
                }
                cx.notify();
            },
            cx,
        );
    }

    pub(super) fn ss_general_begin_media(&mut self, index: usize, cx: &mut Context<Self>) {
        let Some(state) = self.server_settings.as_mut().filter(|s| !s.saving) else {
            return;
        };
        if index < 2 {
            state.upload_picker = Some(UploadTarget::General(index));
            cx.notify();
        } else {
            self.ss_general_pick_media(index, false, cx);
        }
    }

    pub(super) fn ss_pick_upload(&mut self, target: UploadTarget, animated: bool, cx: &mut Context<Self>) {
        match target {
            UploadTarget::General(index) => self.ss_general_pick_media(index, animated, cx),
            UploadTarget::RoleIcon => self.ss_role_pick_icon(animated, cx),
        }
    }

    pub(super) fn ss_general_pick_media(&mut self, index: usize, animated: bool, cx: &mut Context<Self>) {
        if index >= 4 {
            return;
        }
        let Some(state) = self.server_settings.as_ref().filter(|s| !s.saving) else {
            return;
        };
        let (guild, instance, generation) = (state.guild_id.clone(), state.instance, self.realtime.generation);
        let tier = self
            .stores
            .guild_fuel
            .get(&guild)
            .and_then(|row| crate::wire::uint(&row["boost_tier"]))
            .unwrap_or(0);
        if !self.resolved_guild_access(&guild).has(crate::permissions::MANAGE_GUILD)
            || (animated && (index > 1 || tier < if index == 0 { 1 } else { 3 }))
        {
            return;
        }
        let request = crate::navigation::next_request_epoch();
        self.server_settings.as_mut().unwrap().general.media[index].request = request;
        self.server_settings.as_mut().unwrap().upload_picker = None;
        let prompt = cx.prompt_for_paths(gpui::PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: None,
            filters: crate::chat::composer_filters::image(),
        });
        cx.notify();
        cx.spawn(async move |this, cx| {
            let Ok(Ok(Some(paths))) = prompt.await else { return };
            let Some(path) = paths.into_iter().next() else { return };
            let result = cx
                .background_spawn(async move {
                    use std::io::Read;
                    let name = path
                        .file_name()
                        .and_then(|n| n.to_str())
                        .unwrap_or("image.png")
                        .to_owned();
                    let mut bytes = Vec::new();
                    std::fs::File::open(path)
                        .map_err(|e| e.to_string())?
                        .take(10 * 1024 * 1024 + 1)
                        .read_to_end(&mut bytes)
                        .map_err(|e| e.to_string())?;
                    if bytes.len() > 10 * 1024 * 1024 {
                        return Err(crate::i18n::format(
                            "serverSettings.general.fileTooLarge",
                            &[
                                ("size", &format!("{:.2}", bytes.len() as f64 / 1048576.0)),
                                ("max", "10"),
                            ],
                        ));
                    }
                    let format = image::guess_format(&bytes)
                        .map_err(|_| crate::i18n::tr("serverSettings.general.invalidFormat").to_owned())?;
                    if animated {
                        if format != image::ImageFormat::Gif {
                            return Err(crate::i18n::tr("serverSettings.general.gifOnly").to_owned());
                        }
                        let preview = Arc::new(gpui::Image::from_bytes(gpui::ImageFormat::Gif, bytes.clone()));
                        Ok((name, Some((bytes, preview)), None))
                    } else {
                        if !matches!(
                            format,
                            image::ImageFormat::Png | image::ImageFormat::Jpeg | image::ImageFormat::WebP
                        ) {
                            return Err(crate::i18n::tr("serverSettings.general.invalidFormat").to_owned());
                        }
                        let source = image::load_from_memory_with_format(&bytes, format)
                            .map_err(|e| e.to_string())?
                            .to_rgba8();
                        Ok((name, None, Some(source)))
                    }
                })
                .await;
            let _ = this.update(cx, |this, cx| {
                if this.realtime.generation != generation
                    || !this.resolved_guild_access(&guild).has(crate::permissions::MANAGE_GUILD)
                {
                    return;
                }
                let Some(state) = this.server_settings.as_mut().filter(|s| {
                    s.guild_id == guild && s.instance == instance && s.general.media[index].request == request
                }) else {
                    return;
                };
                match result {
                    Ok((name, Some((bytes, preview)), _)) => {
                        state.general.media[index] = MediaDraft {
                            upload: Some(Arc::new(Upload::new(name, "image/gif", bytes))),
                            animated_preview: Some(preview),
                            request,
                            ..Default::default()
                        };
                    }
                    Ok((name, _, Some(source))) => {
                        let mut crop = crate::user_settings_profile_dialogs::CropState::for_group(name, source);
                        crop.group = false;
                        crop.guild = Some((guild, instance, index, request));
                        crop.aspect = if index == 0 { 1.0 } else { 16.0 / 9.0 };
                        state.general_crop = Some(crop);
                    }
                    Err(error) => this.toast(crate::auth::ToastKind::Error, &error, "", cx),
                    _ => {}
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub(super) fn ss_general_media_dialog(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        if let Some(error) = self.server_settings.as_ref()?.tier_error.clone() {
            let guild = self.server_settings.as_ref()?.guild_id.clone();
            let close = cx.entity();
            return Some(
                Dialog::new("ss-tier-required")
                    .plain()
                    .max_width(384.0)
                    .on_dismiss(move |_, cx| {
                        close.update(cx, |this, cx| {
                            if let Some(s) = this.server_settings.as_mut() {
                                s.tier_error = None;
                            }
                            cx.notify();
                        })
                    })
                    .child(
                        crate::ui::dialog::dialog_header()
                            .child(crate::ui::dialog::dialog_title(
                                crate::i18n::tr("serverSettings.save.tierRequired"),
                                18.0,
                            ))
                            .child(crate::ui::dialog::dialog_description(error, 13.0)),
                    )
                    .child(
                        crate::ui::dialog::dialog_footer()
                            .child(
                                Button::new("ss-tier-close", crate::i18n::tr("common.close"))
                                    .variant(ButtonVariant::Outline)
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        if let Some(s) = this.server_settings.as_mut() {
                                            s.tier_error = None;
                                        }
                                        cx.notify();
                                    })),
                            )
                            .child(
                                Button::new("ss-tier-fuel", crate::i18n::tr("fuel.title")).on_click(cx.listener(
                                    move |this, _, _, cx| {
                                        if let Some(s) = this.server_settings.as_mut() {
                                            s.tier_error = None;
                                        }
                                        this.open_guild_fuel(guild.clone(), cx);
                                    },
                                )),
                            ),
                    )
                    .into_any_element(),
            );
        }
        if self.server_settings.as_ref()?.general_crop.is_some() {
            return Some(self.crop_dialog(window, cx));
        }
        self.ss_general_type_picker(cx)
    }

    pub(super) fn ss_general_image(
        &mut self,
        form: &GeneralForm,
        index: usize,
        width: u32,
        height: u32,
        cx: &mut Context<Self>,
    ) -> Option<ImageSource> {
        if form.media[index].removed {
            return None;
        }
        form.media[index]
            .preview
            .clone()
            .map(ImageSource::Render)
            .or_else(|| form.media[index].animated_preview.clone().map(ImageSource::Image))
            .or_else(|| {
                url(form, index)
                    .and_then(|url| self.images.get_cover_playing(url, width, height, true, cx))
                    .map(ImageSource::Render)
            })
    }
}
