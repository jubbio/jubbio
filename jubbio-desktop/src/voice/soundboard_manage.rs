//! React AddSoundDialog and SoundboardButton management. No sound is played
//! while inspecting a file; all mutations require MANAGE_EMOJIS and a live scope.
use super::{board_wire, soundboard::Source};
use crate::{
    home::HomeView,
    input::{Edited, TextInput},
    rest::{types::soundboard::GuildSoundCreatePayload, Upload},
    ui::{Btn, BtnKind, Dialog, Field},
};
use crate::{
    i18n::tr,
    rest::types::soundboard::{GuildSound, GuildSoundUpdatePayload},
    theme::Theme,
};
use gpui::{div, prelude::*, px, AnyElement, Context, Entity};

pub(super) struct Draft {
    guild: String,
    settings: Option<u64>,
    epoch: u64,
    name: Entity<TextInput>,
    emoji: Entity<TextInput>,
    sound: Option<Source>,
    editing: Option<GuildSound>,
    pub(super) confirm: bool,
    start: i64,
    filename: String,
    image: Option<Upload>,
    duration: i64,
    volume: f32,
    busy: bool,
    picking: bool,
    error: Option<String>,
}

impl HomeView {
    fn sound_target(&self) -> Option<&str> {
        match &self.server_settings {
            Some(panel) if panel.active == "soundboard" && panel.access.has(1 << 42) => Some(&panel.guild_id),
            Some(_) => None,
            None => self.voice.guild_id.as_deref(),
        }
    }
    pub(super) fn can_manage_voice_sounds(&self) -> bool {
        self.sound_target()
            .is_some_and(|id| self.resolved_guild_access(id).has(1 << 42))
    }
    pub(crate) fn close_sound_editor(&mut self, cx: &mut Context<Self>) -> bool {
        if self.voice.sound_draft.take().is_none() {
            return false;
        }
        self.voice.board.stop_preview();
        cx.notify();
        true
    }
    pub(super) fn check_sound_editor_scope(&mut self) {
        if self.voice.sound_draft.as_ref().is_some_and(|d| {
            self.sound_target() != Some(&d.guild)
                || d.settings != self.server_settings.as_ref().map(|panel| panel.instance)
        }) {
            self.voice.board.stop_preview();
            self.voice.sound_draft = None;
        }
    }

    pub(super) fn voice_sound_add(&mut self, cx: &mut Context<Self>) {
        if !self.can_manage_voice_sounds() {
            return;
        }
        let Some(guild) = self.sound_target().map(str::to_string) else {
            return;
        };
        self.voice.soundboard_open = false;
        self.voice.board.stop_preview();
        let name = cx.new(|cx| TextInput::new(tr("soundboard.name"), false, cx).with_max_len(32));
        let emoji = cx.new(|cx| TextInput::new(tr("soundboard.emoji"), false, cx).with_max_len(16));
        for input in [&name, &emoji] {
            cx.subscribe(input, |_, _, _: &Edited, cx| cx.notify()).detach();
        }
        self.voice.sound_draft = Some(Draft {
            settings: self.server_settings.as_ref().map(|panel| panel.instance),
            guild,
            epoch: crate::navigation::next_request_epoch(),
            name,
            emoji,
            sound: None,
            editing: None,
            confirm: false,
            start: 0,
            filename: String::new(),
            image: None,
            duration: 0,
            volume: 1.0,
            busy: false,
            picking: false,
            error: None,
        });
        cx.notify();
    }

    pub(super) fn board_edit(&mut self, sound: GuildSound, cx: &mut Context<Self>) {
        if self.sound_target() != Some(&sound.guild_id) || !self.can_manage_voice_sounds() {
            return;
        }
        self.voice_sound_add(cx);
        if let Some(d) = &mut self.voice.sound_draft {
            d.name.update(cx, |input, cx| input.set_text(&sound.name, cx));
            d.emoji.update(cx, |input, cx| input.set_text(&sound.emoji, cx));
            d.duration = sound.duration_ms;
            d.volume = sound.volume as f32;
            d.editing = Some(sound);
        }
    }

    fn preview_draft(&mut self, cx: &mut Context<Self>) {
        let Some(d) = &self.voice.sound_draft else { return };
        let mut sound = d.editing.clone().unwrap_or_default();
        sound.volume = f64::from(d.volume);
        let raw = d.sound.as_ref().and_then(|s| s.wav(d.start, d.duration));
        if d.editing.is_some() || raw.is_some() {
            self.start_board_sound(sound, String::new(), None, raw, cx);
        }
    }

    fn voice_sound_pick(&mut self, image: bool, cx: &mut Context<Self>) {
        if !self.can_manage_voice_sounds() {
            return;
        }
        let Some(draft) = self.voice.sound_draft.as_mut().filter(|d| !d.busy && !d.picking) else {
            return;
        };
        let (epoch, guild) = (draft.epoch, draft.guild.clone());
        draft.picking = true;
        let filters = if image {
            crate::chat::composer_filters::image()
        } else {
            vec![(
                tr("soundboard.pick").into(),
                ["mp3", "ogg", "wav"].into_iter().map(Into::into).collect(),
            )]
        };
        let prompt = cx.prompt_for_paths(gpui::PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: None,
            filters,
        });
        cx.spawn(async move |this, cx| {
            let paths = prompt.await;
            let selected = match paths {
                Ok(Ok(Some(paths))) => paths.into_iter().next(),
                _ => None,
            };
            let result = if let Some(path) = selected {
                Some(
                    cx.background_spawn(async move {
                        use std::io::Read;
                        let name = path
                            .file_name()
                            .and_then(|n| n.to_str())
                            .unwrap_or("sound.wav")
                            .to_owned();
                        let mut bytes = Vec::new();
                        let limit = if image { 512 * 1024 } else { 8 * 1024 * 1024 };
                        std::fs::File::open(&path)
                            .map_err(|e| e.to_string())?
                            .take(limit + 1)
                            .read_to_end(&mut bytes)
                            .map_err(|e| e.to_string())?;
                        if bytes.len() > limit as usize {
                            return Err(tr(if image {
                                "soundboard.imageTooLarge"
                            } else {
                                "soundboard.sourceLimit"
                            })
                            .to_owned());
                        }
                        if image {
                            let format =
                                image::guess_format(&bytes).map_err(|_| tr("soundboard.imageFormat").to_owned())?;
                            let mime = match format {
                                image::ImageFormat::Png => "image/png",
                                image::ImageFormat::Jpeg => "image/jpeg",
                                image::ImageFormat::Gif => "image/gif",
                                image::ImageFormat::WebP => "image/webp",
                                _ => return Err(tr("soundboard.imageFormat").to_owned()),
                            };
                            Ok((name.clone(), Some(Upload::new(name, mime, bytes)), None))
                        } else {
                            let source =
                                Source::decode(&bytes).ok_or_else(|| tr("soundboard.unreadable").to_owned())?;
                            Ok((name, None, Some(source)))
                        }
                    })
                    .await,
                )
            } else {
                None
            };
            let _ = this.update(cx, |this, cx| {
                if this.sound_target() != Some(guild.as_str()) || !this.can_manage_voice_sounds() {
                    return;
                }
                let Some(draft) = this.voice.sound_draft.as_mut().filter(|d| d.epoch == epoch) else {
                    return;
                };
                draft.picking = false;
                if let Some(result) = result {
                    match result {
                        Ok((filename, file, source)) => {
                            draft.error = None;
                            if image {
                                draft.image = file;
                            } else if let Some(source) = source {
                                if draft.name.read(cx).text().is_empty() {
                                    let name = std::path::Path::new(&filename)
                                        .file_stem()
                                        .and_then(|n| n.to_str())
                                        .unwrap_or("")
                                        .chars()
                                        .filter(|c| c.is_alphanumeric() || matches!(*c, ' ' | '-' | '_'))
                                        .take(32)
                                        .collect::<String>();
                                    draft.name.update(cx, |input, cx| input.set_text(&name, cx));
                                }
                                draft.duration = source.ms.min(5000);
                                draft.start = 0;
                                draft.sound = Some(source);
                                draft.filename = filename;
                                this.voice.board.stop_preview();
                            }
                        }
                        Err(error) => draft.error = Some(error),
                    }
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    fn voice_sound_submit(&mut self, cx: &mut Context<Self>) {
        if !self.can_manage_voice_sounds() {
            return;
        }
        let Some(session) = self.data().map(|d| d.session.clone()) else {
            return;
        };
        let Some(draft) = self.voice.sound_draft.as_mut().filter(|d| !d.busy && !d.picking) else {
            return;
        };
        let name = draft.name.read(cx).text().trim().to_owned();
        if !board_wire::valid_name(&name) {
            draft.error = Some(tr("soundboard.invalidName").into());
            cx.notify();
            return;
        }
        let emoji = draft.emoji.read(cx).text().trim().to_owned();
        let volume = f64::from(draft.volume);
        let id = draft.editing.as_ref().map(|s| s.id.clone());
        let sound = draft.sound.as_ref().and_then(|s| s.wav(draft.start, draft.duration));
        if sound.is_none() && id.is_none() {
            return;
        }
        let image = draft.image.clone();
        let duration_ms = draft.duration;
        self.voice.board.stop_preview();
        draft.busy = true;
        draft.error = None;
        let (guild, epoch) = (draft.guild.clone(), draft.epoch);
        cx.spawn(async move |this, cx| {
            let target = guild.clone();
            let result = cx
                .background_spawn(async move {
                    let api = crate::app_api::AppApi::for_session(session, 0)?;
                    if let Some(id) = id {
                        let payload = GuildSoundUpdatePayload {
                            name: Some(name),
                            emoji: Some(emoji),
                            volume: Some(volume),
                        };
                        crate::rest::soundboard::update_guild_sound(&api, &target, &id, &payload)
                    } else {
                        let sound = Upload::new("clip.wav".to_string(), "audio/wav", sound.unwrap());
                        let payload = GuildSoundCreatePayload {
                            name,
                            sound,
                            emoji: Some(emoji),
                            volume,
                            image,
                            duration_ms,
                        };
                        crate::rest::soundboard::create_guild_sound(&api, &target, &payload)
                    }
                })
                .await;
            let _ = this.update(cx, |this, cx| {
                if this.sound_target() != Some(guild.as_str())
                    || !this.voice.sound_draft.as_ref().is_some_and(|d| d.epoch == epoch)
                {
                    return;
                }
                match result {
                    Ok(sound) => {
                        this.voice.sounds.retain(|s| s.id != sound.id);
                        this.voice.sounds.push(sound);
                        this.voice.sound_draft = None;
                        if this.server_settings.is_none() {
                            this.toggle_voice_soundboard(cx);
                        }
                    }
                    Err(error) => {
                        if let Some(draft) = &mut this.voice.sound_draft {
                            draft.busy = false;
                            draft.error = Some(error.to_string());
                        }
                    }
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    pub(super) fn voice_sound_delete(&mut self, id: &str, cx: &mut Context<Self>) {
        if !self.can_manage_voice_sounds() || !self.voice.sound_deleting.insert(id.to_owned()) {
            return;
        }
        let (Some(guild), Some(session)) = (
            self.sound_target().map(str::to_string),
            self.data().map(|d| d.session.clone()),
        ) else {
            return;
        };
        let id = id.to_owned();
        cx.spawn(async move |this, cx| {
            let (target, sound) = (guild.clone(), id.clone());
            let result = cx
                .background_spawn(async move {
                    let api = crate::app_api::AppApi::for_session(session, 0)?;
                    crate::rest::soundboard::delete_guild_sound(&api, &target, &sound)
                })
                .await;
            let _ = this.update(cx, |this, cx| {
                if this.sound_target() != Some(guild.as_str()) {
                    return;
                }
                this.voice.sound_deleting.remove(&id);
                match result {
                    Ok(()) => {
                        this.voice.sounds.retain(|s| s.id != id);
                        if this
                            .voice
                            .sound_draft
                            .as_ref()
                            .and_then(|d| d.editing.as_ref())
                            .is_some_and(|s| s.id == id)
                        {
                            this.voice.sound_draft = None;
                            if this.server_settings.is_none() {
                                this.toggle_voice_soundboard(cx);
                            }
                        }
                    }
                    Err(error) => this.toast(crate::auth::ToastKind::Error, &error.to_string(), "", cx),
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    pub(crate) fn voice_sound_add_dialog(&mut self, cx: &mut Context<Self>) -> Option<AnyElement> {
        if !self.can_manage_voice_sounds() {
            self.voice.sound_draft = None;
            return None;
        }
        self.check_sound_editor_scope();
        let draft = self.voice.sound_draft.as_ref()?;
        let editing = draft.editing.is_some();
        let busy = draft.busy
            || draft.picking
            || draft
                .editing
                .as_ref()
                .is_some_and(|s| self.voice.sound_deleting.contains(&s.id));
        let valid = (editing || draft.sound.is_some()) && draft.name.read(cx).text().trim().chars().count() >= 2;
        let mut body = crate::ui::dialog::dialog_body()
            .flex()
            .flex_col()
            .gap(px(12.))
            .text_size(px(13.))
            .text_color(Theme::text_secondary());
        if !editing {
            let filename = if draft.sound.is_some() {
                draft.filename.clone()
            } else {
                tr("soundboard.pick").to_owned()
            };
            body = body.child(
                Btn::new("board-file", filename)
                    .kind(BtnKind::Secondary)
                    .disabled(busy)
                    .on_click(cx.listener(|this, _, _, cx| this.voice_sound_pick(false, cx))),
            );
        }
        if let Some(source) = &draft.sound {
            let ms = source.ms;
            let mut waveform = div()
                .flex()
                .items_center()
                .gap(px(2.))
                .h(px(60.))
                .px(px(8.))
                .rounded(px(10.))
                .bg(Theme::surface_inset());
            for (i, peak) in source.peaks.iter().enumerate() {
                let t = (i as i64) * ms / (source.peaks.len() as i64);
                let on = t >= draft.start && t < draft.start + draft.duration;
                waveform = waveform.child(
                    div()
                        .flex_1()
                        .h(px((peak.sqrt() * 47.).clamp(3., 47.)))
                        .rounded(px(2.))
                        .bg(if on {
                            Theme::accent_primary()
                        } else {
                            Theme::text_muted()
                        }),
                );
            }
            body = body.child(waveform);
            for start in [true, false] {
                let t = if start {
                    draft.start
                } else {
                    draft.start + draft.duration
                };
                let label = tr(if start { "soundboard.start" } else { "soundboard.end" });
                body = body.child(
                    div()
                        .flex()
                        .gap(px(8.))
                        .items_center()
                        .child(div().w(px(72.)).child(label))
                        .child(
                            div().flex_1().child(
                                crate::ui::Slider::new(if start { "clip-start" } else { "clip-end" }, t as f32)
                                    .range(0., ms as f32)
                                    .step(1.)
                                    .on_change(cx.listener(move |this, value: &f32, _, cx| {
                                        if let Some(d) = this.voice.sound_draft.as_mut().filter(|d| !d.busy) {
                                            let min = ms.min(100);
                                            if start {
                                                d.start = (*value as i64).clamp(0, ms - min);
                                                d.duration = d.duration.min(ms - d.start);
                                            } else {
                                                d.duration =
                                                    (*value as i64 - d.start).clamp(min, 5000.min(ms - d.start));
                                            }
                                            this.voice.board.stop_preview();
                                            cx.notify();
                                        }
                                    })),
                            ),
                        )
                        .child(div().w(px(58.)).child(format!("{:.2} s", t as f32 / 1000.))),
                );
            }
        } else if !editing {
            body = body.child("MP3, OGG, WAV · 8 MB · 5 s");
        }
        body = body
            .child(Field::new("sound-add-name", &draft.name).box_height(40.))
            .child(
                div()
                    .flex()
                    .gap(px(8.))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .child(Field::new("sound-add-emoji", &draft.emoji).box_height(40.)),
                    )
                    .when(!editing, |d| {
                        d.child(
                            Btn::new(
                                "sound-add-image",
                                draft
                                    .image
                                    .as_ref()
                                    .map(|f| f.file_name.clone())
                                    .unwrap_or_else(|| tr("soundboard.image").into()),
                            )
                            .kind(BtnKind::Secondary)
                            .disabled(busy)
                            .on_click(cx.listener(|this, _, _, cx| this.voice_sound_pick(true, cx))),
                        )
                    }),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .child(tr("server.volumeLevel"))
                    .child(
                        div().flex_1().child(
                            crate::ui::Slider::new("sound-add-volume", draft.volume * 100.)
                                .range(0., 100.)
                                .step(1.)
                                .on_change(cx.listener(|this, value: &f32, _, cx| {
                                    if let Some(d) = this.voice.sound_draft.as_mut().filter(|d| !d.busy) {
                                        d.volume = *value / 100.;
                                    }
                                    cx.notify()
                                })),
                        ),
                    )
                    .child(format!("{:.0}%", draft.volume * 100.)),
            )
            .children(draft.error.clone().map(|e| div().text_color(Theme::danger()).child(e)));
        let mut footer = crate::ui::dialog::dialog_footer();
        if let Some(s) = &draft.editing {
            let id = s.id.clone();
            if draft.confirm {
                body = body.child(
                    div()
                        .text_color(Theme::danger())
                        .child(tr("soundboard.deleteConfirm").replace("{{name}}", &s.name)),
                );
            }
            footer = footer.child(
                Btn::new("sound-delete", tr("common.delete"))
                    .kind(BtnKind::Danger)
                    .disabled(busy)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if let Some(d) = &mut this.voice.sound_draft {
                            if d.confirm {
                                this.voice.board.stop_preview();
                                this.voice_sound_delete(&id, cx);
                            } else {
                                d.confirm = true;
                                cx.notify()
                            }
                        }
                    })),
            );
        }
        footer = footer
            .child(div().flex_1())
            .child(
                Btn::new("sound-preview", tr("soundboard.preview"))
                    .kind(BtnKind::Secondary)
                    .disabled(busy || (!editing && draft.sound.is_none()))
                    .on_click(cx.listener(|this, _, _, cx| this.preview_draft(cx))),
            )
            .child(
                Btn::new(
                    "sound-submit",
                    tr(if busy {
                        "common.loading"
                    } else if editing {
                        "common.save"
                    } else {
                        "soundboard.add"
                    }),
                )
                .disabled(busy || !valid)
                .on_click(cx.listener(|this, _, _, cx| this.voice_sound_submit(cx))),
            );
        let weak = cx.entity().downgrade();
        Some(
            Dialog::new("voice-add-sound")
                .plain()
                .max_width(432.)
                .on_dismiss(move |_, cx| {
                    let _ = weak.update(cx, |this, cx| {
                        this.voice.board.stop_preview();
                        this.voice.sound_draft = None;
                        cx.notify();
                    });
                })
                .child(
                    crate::ui::dialog::dialog_header().child(crate::ui::dialog::dialog_title(
                        tr(if editing { "common.edit" } else { "soundboard.addTitle" }),
                        18.,
                    )),
                )
                .child(body)
                .child(footer)
                .into_any_element(),
        )
    }
}
