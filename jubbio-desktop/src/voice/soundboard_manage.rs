//! React AddSoundDialog and SoundboardButton management. No sound is played
//! while inspecting a file; all mutations require MANAGE_EMOJIS and a live scope.
use crate::{home::HomeView, input::{TextInput, Edited}, rest::{Upload, types::soundboard::GuildSoundCreatePayload}, ui::{Field, Dialog, Btn, BtnKind}};
use gpui::{div, prelude::*, px, Context, Entity, AnyElement};
use crate::i18n::tr;

pub(super) struct Draft {
    guild: String,
    epoch: u64,
    name: Entity<TextInput>,
    emoji: Entity<TextInput>,
    sound: Option<Upload>,
    image: Option<Upload>,
    duration: i64,
    volume: f32,
    busy: bool,
    picking: bool,
    error: Option<String>,
}

impl HomeView {
    pub(super) fn load_soundboard_preferences(&mut self) {
        if self.voice.sound_preferences_loaded { return; }
        self.voice.sound_preferences_loaded = true;
        let saved = crate::platform::prefs_dir().and_then(|p| std::fs::read(p.join("soundboard.json")).ok())
            .and_then(|bytes| serde_json::from_slice::<serde_json::Value>(&bytes).ok()).unwrap_or_default();
        self.voice.sound_volume = saved["volume"].as_f64().filter(|v| v.is_finite()).unwrap_or(0.8).clamp(0.0, 1.0) as f32;
        self.voice.sound_muted = saved["muted"].as_bool().unwrap_or(false);
    }
    pub(super) fn save_soundboard_preferences(&self) {
        if let Some(dir) = crate::platform::prefs_dir() {
            let _ = std::fs::create_dir_all(&dir);
            let _ = std::fs::write(dir.join("soundboard.json"), serde_json::json!({"volume":self.voice.sound_volume,"muted":self.voice.sound_muted}).to_string());
        }
    }
    pub(super) fn can_manage_voice_sounds(&self) -> bool {
        self.voice.guild_id.as_deref().is_some_and(|guild| self.resolved_guild_access(guild).has(1 << 42))
    }

    pub(super) fn voice_sound_add(&mut self, cx: &mut Context<Self>) {
        if !self.can_manage_voice_sounds() { return; }
        let Some(guild) = self.voice.guild_id.clone() else { return };
        let name = cx.new(|cx| TextInput::new(tr("soundboard.name"), false, cx).with_max_len(32));
        let emoji = cx.new(|cx| TextInput::new(tr("soundboard.emoji"), false, cx).with_max_len(8));
        for input in [&name, &emoji] {
            cx.subscribe(input, |_, _, _: &Edited, cx| cx.notify()).detach();
        }
        self.voice.sound_draft = Some(Draft { guild, epoch: crate::navigation::next_request_epoch(), name, emoji, sound: None, image: None, duration: 0, volume: 1.0, busy: false, picking: false, error: None });
        cx.notify();
    }

    fn voice_sound_pick(&mut self, image: bool, cx: &mut Context<Self>) {
        if !self.can_manage_voice_sounds() { return; }
        let Some(draft) = self.voice.sound_draft.as_mut().filter(|d| !d.busy && !d.picking) else { return };
        let (epoch, guild) = (draft.epoch, draft.guild.clone());
        draft.picking = true;
        let filters = if image { crate::chat::composer_filters::image() } else {
            vec![(tr("voice.microphone").into(), ["mp3", "ogg", "wav", "webm", "mp4", "m4a"].into_iter().map(Into::into).collect())]
        };
        let prompt = cx.prompt_for_paths(gpui::PathPromptOptions { files: true, directories: false, multiple: false, prompt: None, filters });
        cx.spawn(async move |this, cx| {
            let paths = prompt.await;
            let selected = match paths { Ok(Ok(Some(paths))) => paths.into_iter().next(), _ => None };
            let result = if let Some(path) = selected {
                Some(cx.background_spawn(async move {
                    use std::io::Read;
                    let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("sound.wav").to_owned();
                    let mut bytes = Vec::new();
                    std::fs::File::open(&path).map_err(|e| e.to_string())?.take(512 * 1024 + 1).read_to_end(&mut bytes).map_err(|e| e.to_string())?;
                    if bytes.len() > 512 * 1024 { return Err(tr(if image { "soundboard.imageTooLarge" } else { "soundboard.tooLarge" }).to_owned()); }
                    let (mime, duration) = if image {
                        let format = image::guess_format(&bytes).map_err(|_| tr("soundboard.imageFormat").to_owned())?;
                        let mime = match format { image::ImageFormat::Png => "image/png", image::ImageFormat::Jpeg => "image/jpeg", image::ImageFormat::Gif => "image/gif", image::ImageFormat::WebP => "image/webp", _ => return Err(tr("soundboard.imageFormat").to_owned()) };
                        (mime, 0)
                    } else {
                        let duration = super::soundboard::duration_ms(&bytes).ok_or_else(|| tr("soundboard.unreadable").to_owned())?;
                        if duration > 5200 { return Err(tr("soundboard.tooLong").to_owned()); }
                        let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("").to_ascii_lowercase();
                        let mime = match ext.as_str() { "mp3" => "audio/mpeg", "ogg" => "audio/ogg", "wav" => "audio/wav", "webm" => "audio/webm", "mp4" | "m4a" => "audio/mp4", _ => return Err(tr("soundboard.unreadable").to_owned()) };
                        (mime, duration)
                    };
                    Ok((Upload::new(name, mime, bytes), duration))
                }).await)
            } else { None };
            let _ = this.update(cx, |this, cx| {
                if this.voice.guild_id.as_deref() != Some(guild.as_str()) || !this.can_manage_voice_sounds() { return; }
                let Some(draft) = this.voice.sound_draft.as_mut().filter(|d| d.epoch == epoch) else { return };
                draft.picking = false;
                if let Some(result) = result {
                    match result {
                        Ok((file, duration)) => {
                            draft.error = None;
                            if image { draft.image = Some(file); } else {
                                if draft.name.read(cx).text().is_empty() {
                                    let name = std::path::Path::new(&file.file_name).file_stem().and_then(|n| n.to_str()).unwrap_or("").chars().take(32).collect::<String>();
                                    draft.name.update(cx, |input, cx| input.set_text(&name, cx));
                                }
                                draft.sound = Some(file); draft.duration = duration;
                            }
                        }
                        Err(error) => draft.error = Some(error),
                    }
                }
                cx.notify();
            });
        }).detach();
        cx.notify();
    }

    fn voice_sound_submit(&mut self, cx: &mut Context<Self>) {
        if !self.can_manage_voice_sounds() { return; }
        let Some(session) = self.data().map(|d| d.session.clone()) else { return };
        let Some(draft) = self.voice.sound_draft.as_mut().filter(|d| !d.busy && !d.picking) else { return };
        let name = draft.name.read(cx).text().trim().to_owned();
        let Some(sound) = draft.sound.clone().filter(|_| name.chars().count() >= 2) else { return };
        let payload = GuildSoundCreatePayload { name, sound, image: draft.image.clone(), emoji: Some(draft.emoji.read(cx).text().trim().to_owned()), volume: f64::from(draft.volume), duration_ms: draft.duration };
        draft.busy = true; draft.error = None;
        let (guild, epoch) = (draft.guild.clone(), draft.epoch);
        cx.spawn(async move |this, cx| {
            let target = guild.clone();
            let result = cx.background_spawn(async move {
                let api = crate::app_api::AppApi::for_session(session, 0)?;
                crate::rest::soundboard::create_guild_sound(&api, &target, &payload)
            }).await;
            let _ = this.update(cx, |this, cx| {
                if this.voice.guild_id.as_deref() != Some(guild.as_str()) || !this.voice.sound_draft.as_ref().is_some_and(|d| d.epoch == epoch) { return; }
                match result {
                    Ok(sound) => {
                        this.voice.sounds.retain(|s| s.id != sound.id); this.voice.sounds.push(sound);
                        this.voice.sound_draft = None;
                        this.toast(crate::auth::ToastKind::Success, tr("soundboard.added"), "", cx);
                    }
                    Err(error) => { if let Some(draft) = &mut this.voice.sound_draft { draft.busy = false; draft.error = Some(error.to_string()); } }
                }
                cx.notify();
            });
        }).detach();
        cx.notify();
    }

    pub(super) fn voice_sound_delete(&mut self, id: &str, cx: &mut Context<Self>) {
        if !self.can_manage_voice_sounds() || !self.voice.sound_deleting.insert(id.to_owned()) { return; }
        let (Some(guild), Some(session)) = (self.voice.guild_id.clone(), self.data().map(|d| d.session.clone())) else { return };
        let id = id.to_owned();
        cx.spawn(async move |this, cx| {
            let (target, sound) = (guild.clone(), id.clone());
            let result = cx.background_spawn(async move {
                let api = crate::app_api::AppApi::for_session(session, 0)?;
                crate::rest::soundboard::delete_guild_sound(&api, &target, &sound)
            }).await;
            let _ = this.update(cx, |this, cx| {
                if this.voice.guild_id.as_deref() != Some(guild.as_str()) { return; }
                this.voice.sound_deleting.remove(&id);
                match result {
                    Ok(()) => this.voice.sounds.retain(|s| s.id != id),
                    Err(error) => this.toast(crate::auth::ToastKind::Error, &error.to_string(), "", cx),
                }
                cx.notify();
            });
        }).detach();
        cx.notify();
    }

    pub(super) fn voice_sound_add_dialog(&mut self, cx: &mut Context<Self>) -> Option<AnyElement> {
        if !self.can_manage_voice_sounds() { self.voice.sound_draft = None; return None; }
        let draft = self.voice.sound_draft.as_ref()?;
        let busy = draft.busy || draft.picking;
        let valid = draft.sound.is_some() && draft.name.read(cx).text().trim().chars().count() >= 2;
        let file = draft.sound.as_ref().map(|f| format!("{} · {:.1} sn", f.file_name, draft.duration as f32 / 1000.0)).unwrap_or_else(|| tr("soundboard.pick").to_owned());
        let image = draft.image.as_ref().map(|f| f.file_name.clone()).unwrap_or_else(|| tr("soundboard.image").to_owned());
        let body = crate::ui::dialog::dialog_body().flex().flex_col().gap(px(12.0))
            .child(Btn::new("sound-add-file", file).kind(BtnKind::Secondary).disabled(busy).on_click(cx.listener(|this, _, _, cx| this.voice_sound_pick(false, cx))))
            .child(Field::new("sound-add-name", &draft.name).box_height(40.0))
            .child(div().flex().gap(px(8.0)).child(div().flex_1().min_w_0().child(Field::new("sound-add-emoji", &draft.emoji).box_height(40.0)))
                .child(Btn::new("sound-add-image", image).kind(BtnKind::Secondary).disabled(busy).on_click(cx.listener(|this, _, _, cx| this.voice_sound_pick(true, cx)))))
            .child(div().text_size(px(13.0)).text_color(crate::theme::Theme::text_secondary())
                .child(format!("{}: %{}", tr("voice.outputLevel"), (draft.volume * 100.0).round())))
            .child(crate::ui::Slider::new("sound-add-volume", draft.volume * 100.0).range(10.0, 100.0).step(5.0)
                .on_change(cx.listener(|this, value: &f32, _, cx| { if let Some(d) = this.voice.sound_draft.as_mut().filter(|d| !d.busy) { d.volume = *value / 100.0; } cx.notify(); })))
            .children(draft.error.clone().map(|e| div().text_color(crate::theme::Theme::danger()).text_size(px(13.0)).child(e)));
        let weak = cx.entity().downgrade();
        Some(Dialog::new("voice-add-sound").plain().max_width(448.0).on_dismiss(move |_, cx| { let _ = weak.update(cx, |this, cx| { this.voice.sound_draft = None; cx.notify(); }); })
            .child(crate::ui::dialog::dialog_header().child(crate::ui::dialog::dialog_title(tr("soundboard.addTitle"), 18.0))
                .child(crate::ui::dialog::dialog_description(tr("soundboard.addDescription"), 13.0)))
            .child(body).child(crate::ui::dialog::dialog_footer().child(Btn::new("sound-add-submit", if busy { tr("common.loading") } else { tr("soundboard.add") })
                .disabled(busy || !valid).on_click(cx.listener(|this, _, _, cx| this.voice_sound_submit(cx)))))
            .into_any_element())
    }
}
