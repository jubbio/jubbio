use super::*;

#[derive(Clone)]
pub(super) enum Asset {
    Banner,
    /// The image of the task / resource dialog that is open.
    TaskDraft,
    ResourceDraft,
}

impl HomeView {
    /// Sets (or clears) the picture of `target` and notes the change.
    pub(super) fn ss_orientation_set_asset(&mut self, target: &Asset, url: String, cx: &mut Context<Self>) {
        let Some(o) = self.server_settings.as_mut().and_then(|s| s.orientation.as_mut()).filter(|o| o.loaded && !o.busy) else { return };
        apply_asset(o, target, url);
        cx.notify();
    }

    pub(super) fn ss_orientation_pick(&mut self, target: Asset, cx: &mut Context<Self>) {
        if !self.ss_orientation_allowed() || self.ss_orientation_saving() {
            return;
        }
        let Some(s) = self.server_settings.as_mut() else { return };
        let (guild, instance) = (s.guild_id.clone(), s.instance);
        let Some(o) = s.orientation.as_mut() else { return };
        o.asset_request = crate::navigation::next_request_epoch();
        let request = o.asset_request;
        let paths = cx.prompt_for_paths(gpui::PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: None,
            filters: crate::chat::composer_filters::image(),
        });
        cx.spawn(async move |this, cx| {
            let Ok(Ok(Some(paths))) = paths.await else { return };
            let Some(path) = paths.into_iter().next() else { return };
            let banner = matches!(target, Asset::Banner);
            let read = cx
                .background_spawn(async move {
                    use std::io::Read;
                    let mut bytes = Vec::new();
                    std::fs::File::open(&path)
                        .map_err(|e| e.to_string())?
                        .take(if banner {
                            20 * 1024 * 1024 + 1
                        } else {
                            2 * 1024 * 1024 + 1
                        })
                        .read_to_end(&mut bytes)
                        .map_err(|e| e.to_string())?;
                    let key = if banner {
                        "orientation.guideBannerInvalid"
                    } else {
                        "orientation.imageInvalid"
                    };
                    let invalid = || crate::i18n::tr(key).to_owned();
                    if bytes.len() > if banner { 20 * 1024 * 1024 } else { 2 * 1024 * 1024 } {
                        return Err(invalid());
                    }
                    let format = image::guess_format(&bytes).map_err(|_| invalid())?;
                    if !matches!(format, image::ImageFormat::Png | image::ImageFormat::Jpeg) {
                        return Err(invalid());
                    }
                    let mut reader = image::ImageReader::with_format(std::io::Cursor::new(&bytes), format);
                    let mut limits = image::Limits::default();
                    limits.max_image_width = Some(4096);
                    limits.max_image_height = Some(4096);
                    reader.limits(limits);
                    let source = reader.decode().map_err(|_| invalid())?.to_rgba8();
                    if source.width() < 72 || source.height() < 72 || (!banner && source.width() != source.height()) {
                        return Err(invalid());
                    }
                    let name = path
                        .file_name()
                        .and_then(|n| n.to_str())
                        .unwrap_or("image.png")
                        .to_owned();
                    Ok((name, bytes, source, format == image::ImageFormat::Jpeg))
                })
                .await;
            let _ = this.update(cx, |this, cx| {
                if !this.ss_orientation_allowed() {
                    return;
                }
                let Some(s) = this.server_settings.as_mut().filter(|s| {
                    s.guild_id == guild
                        && s.instance == instance
                        && s.orientation
                            .as_ref()
                            .is_some_and(|o| o.asset_request == request && !o.busy)
                }) else {
                    return;
                };
                match read {
                    Ok((name, bytes, source, jpeg)) => {
                        if banner {
                            let mut crop = crate::user_settings_profile_dialogs::CropState::for_group(name, source);
                            crop.group = false;
                            crop.avatar = false;
                            crop.aspect = 1600.0 / 552.0;
                            crop.orientation = Some((guild.clone(), instance, request));
                            s.general_crop = Some(crop);
                        } else {
                            this.ss_orientation_upload(
                                guild.clone(),
                                instance,
                                request,
                                target,
                                crate::rest::Upload::new(name, if jpeg { "image/jpeg" } else { "image/png" }, bytes),
                                cx,
                            );
                        }
                    }
                    Err(error) => this.toast(crate::auth::ToastKind::Error, &error, "", cx),
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub(crate) fn ss_orientation_cropped(
        &mut self,
        (guild, instance, request): (String, u64, u64),
        bytes: Option<Vec<u8>>,
        cx: &mut Context<Self>,
    ) {
        let Some(s) = self.server_settings.as_mut().filter(|s| {
            s.guild_id == guild
                && s.instance == instance
                && s.general_crop
                    .as_ref()
                    .and_then(|c| c.orientation.as_ref())
                    .is_some_and(|t| t.2 == request)
        }) else {
            return;
        };
        s.general_crop = None;
        if let Some(bytes) = bytes {
            if bytes.len() > 2 * 1024 * 1024 {
                self.toast(
                    crate::auth::ToastKind::Error,
                    crate::i18n::tr("orientation.guideBannerInvalid"),
                    "",
                    cx,
                );
            } else {
                self.ss_orientation_upload(
                    guild,
                    instance,
                    request,
                    Asset::Banner,
                    crate::rest::Upload::new("guide-banner.jpg", "image/jpeg", bytes),
                    cx,
                );
            }
        }
        cx.notify();
    }

    fn ss_orientation_upload(
        &mut self,
        guild: String,
        instance: u64,
        request: u64,
        target: Asset,
        file: crate::rest::Upload,
        cx: &mut Context<Self>,
    ) {
        if !self.ss_orientation_allowed() {
            return;
        }
        let Some(o) = self
            .server_settings
            .as_mut()
            .filter(|s| s.guild_id == guild && s.instance == instance)
            .and_then(|s| s.orientation.as_mut())
            .filter(|o| o.asset_request == request && !o.busy)
        else {
            return;
        };
        o.busy = true;
        let id = guild.clone();
        let kind = if matches!(target, Asset::Banner) {
            UploadOnboardingAssetKind::Banner
        } else {
            UploadOnboardingAssetKind::Icon
        };
        self.run_in_background(
            move |client| api::upload_onboarding_asset(&client, &id, &file, Some(&kind)),
            move |this, result, cx| {
                let Some(o) = this
                    .server_settings
                    .as_mut()
                    .filter(|s| s.guild_id == guild && s.instance == instance)
                    .and_then(|s| s.orientation.as_mut())
                    .filter(|o| o.asset_request == request)
                else {
                    return;
                };
                o.busy = false;
                match result {
                    Ok(response) => apply_asset(o, &target, response.url),
                    Err(error) => o.error = Some(error.message),
                }
                cx.notify();
            },
            cx,
        );
        cx.notify();
    }
}

fn apply_asset(o: &mut OrientationState, target: &Asset, url: String) {
    match target {
        Asset::TaskDraft => {
            if let Some(d) = o.task_dialog.as_mut() {
                d.task.icon_url = Some(url);
            }
        }
        Asset::ResourceDraft => {
            if let Some(d) = o.resource_dialog.as_mut() {
                d.resource.icon_url = Some(url);
            }
        }
        _ => apply(&mut o.config, target, url),
    }
}

fn apply(c: &mut OnboardingConfig, target: &Asset, url: String) {
    if matches!(target, Asset::Banner) {
        c.guide.banner_url = Some(url);
    }
}
