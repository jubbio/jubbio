use super::*;

impl HomeView {
    pub(super) fn ss_emoji_pick(&mut self, animated: bool, cx: &mut Context<Self>) {
        let Some(state) = self.server_settings.as_ref() else {
            return;
        };
        let (guild, instance, generation) = (state.guild_id.clone(), state.instance, self.realtime.generation);
        if !self.resolved_guild_access(&guild).has(1 << 42) {
            return;
        }
        let Some(es) = state.emojis.as_ref().filter(|e| !e.busy) else {
            return;
        };
        if es
            .emojis
            .as_ref()
            .into_iter()
            .flatten()
            .filter(|e| e.animated == animated)
            .count()
            >= self.ss_emoji_slots()
        {
            return;
        }
        let request = crate::navigation::next_request_epoch();
        self.server_settings.as_mut().unwrap().emojis.as_mut().unwrap().request = request;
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
            let result = cx
                .background_spawn(async move {
                    use std::io::Read;
                    let file_name = path
                        .file_name()
                        .and_then(|n| n.to_str())
                        .unwrap_or("emoji.png")
                        .to_owned();
                    let name = path
                        .file_stem()
                        .and_then(|n| n.to_str())
                        .unwrap_or("emoji")
                        .chars()
                        .map(|c| if c.is_ascii_alphanumeric() || c == '_' { c } else { '_' })
                        .take(32)
                        .collect::<String>();
                    let mut bytes = Vec::new();
                    std::fs::File::open(path)
                        .map_err(|e| e.to_string())?
                        .take(512 * 1024 + 1)
                        .read_to_end(&mut bytes)
                        .map_err(|e| e.to_string())?;
                    if bytes.len() > 512 * 1024 {
                        return Err(crate::i18n::tr("serverSettings.emojis.fileTooLarge").to_owned());
                    }
                    let format = image::guess_format(&bytes)
                        .map_err(|_| crate::i18n::tr("serverSettings.emojis.invalidFormat").to_owned())?;
                    if format
                        != if animated {
                            image::ImageFormat::Gif
                        } else {
                            image::ImageFormat::Png
                        }
                    {
                        return Err(crate::i18n::tr("serverSettings.emojis.invalidFormat").to_owned());
                    }
                    let preview = Arc::new(gpui::Image::from_bytes(
                        if animated {
                            gpui::ImageFormat::Gif
                        } else {
                            gpui::ImageFormat::Png
                        },
                        bytes.clone(),
                    ));
                    Ok((
                        Arc::new(Upload::new(
                            file_name,
                            if animated { "image/gif" } else { "image/png" },
                            bytes,
                        )),
                        preview,
                        if name.is_empty() { "emoji".to_owned() } else { name },
                    ))
                })
                .await;
            let _ = this.update(cx, |this, cx| {
                if this.realtime.generation != generation
                    || !this.server_settings.as_ref().is_some_and(|s| {
                        s.guild_id == guild
                            && s.instance == instance
                            && s.emojis.as_ref().is_some_and(|e| e.request == request && !e.busy)
                    })
                {
                    return;
                }
                if !this.resolved_guild_access(&guild).has(1 << 42) {
                    return;
                }
                match result {
                    Ok((upload, preview, name)) => {
                        let input = this.ss_emoji_name_input(&name, cx);
                        this.server_settings.as_mut().unwrap().emojis.as_mut().unwrap().upload =
                            Some((upload, preview, input));
                    }
                    Err(error) => this.toast(crate::auth::ToastKind::Error, &error, "", cx),
                }
                cx.notify();
            });
        })
        .detach();
    }
}
