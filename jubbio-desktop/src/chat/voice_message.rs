//! Voice message recorder bar of the message input (React `VoiceRecorder`).
use crate::{home::HomeView, theme::Theme, ui::icon, voice_recorder::Recorder};
use gpui::{div, prelude::*, px, AnyElement, Context, FontWeight};

pub(crate) struct VoiceRec {
    /// `None` when the microphone could not be opened; `error` then explains why.
    recorder: Option<Recorder>,
    error: Option<String>,
    paused: bool,
    guild: Option<String>,
    channel: String,
}

impl VoiceRec {
    fn check_input(&mut self) {
        if self.recorder.as_ref().is_some_and(Recorder::input_failed) {
            self.recorder = None;
            self.error = Some(crate::i18n::tr("chat.voiceRecorder.micAccessDenied").to_owned());
        }
    }
}

const BAR_STEP: f32 = 5.0;

impl HomeView {
    pub(crate) fn start_voice_recording(&mut self, cx: &mut Context<Self>) {
        let scope = self.open_scope().and_then(|(guild, _)| guild);
        if !self.guard_message_moderation(scope.as_deref(), cx) { return; }
        if self.voice_rec.is_some() || self.editing.is_some() {
            return;
        }
        let Some((guild, channel)) = self.open_scope() else { return };
        let (recorder, error) = match Recorder::start(&self.voice.prefs.input_device) {
            Ok(recorder) => (Some(recorder), None),
            Err(message) => {
                eprintln!("voice recording failed: {message}");
                (None, Some(crate::i18n::tr("chat.voiceRecorder.micAccessDenied").to_owned()))
            }
        };
        let recording = recorder.is_some();
        self.voice_rec = Some(VoiceRec { recorder, error, paused: false, guild, channel });
        if recording {
            // Redraw ~10x a second for the timer and the level bars while recording.
            cx.spawn(async move |this, cx| loop {
                cx.background_executor().timer(std::time::Duration::from_millis(100)).await;
                let alive = this
                    .update(cx, |this, cx| {
                        let Some(rec) = this.voice_rec.as_mut() else { return false };
                        rec.check_input();
                        cx.notify();
                        rec.recorder.is_some()
                    })
                    .unwrap_or(false);
                if !alive {
                    break;
                }
            })
            .detach();
        }
        cx.notify();
    }

    pub(crate) fn cancel_voice_recording(&mut self, cx: &mut Context<Self>) {
        if self.voice_rec.take().is_some() {
            cx.notify();
        }
    }

    fn toggle_voice_pause(&mut self, cx: &mut Context<Self>) {
        if let Some(rec) = self.voice_rec.as_mut() {
            rec.paused = !rec.paused;
            if let Some(recorder) = &rec.recorder {
                recorder.set_paused(rec.paused);
            }
            cx.notify();
        }
    }

    /// React `stopAndSend`: the recording goes out as an attachment named `voice-message.<ext>`.
    fn stop_and_send_voice(&mut self, cx: &mut Context<Self>) {
        let Some((guild, channel)) = self.open_scope() else { return };
        if self.composer_retry_remaining().is_some()
            || self.message_ui.composer_sending.contains_key(&channel)
            || !self.message_channel_permission(super::message_policy::SEND_MESSAGES)
            || !self.guard_message_moderation(guild.as_deref(), cx)
        {
            return;
        }
        let Some(rec) = self.voice_rec.as_mut() else { return };
        rec.check_input();
        cx.notify();
        let Some(recorder) = rec.recorder.take() else { return };
        let Some(rec) = self.voice_rec.take() else { return };
        if guild != rec.guild || channel != rec.channel {
            return;
        }
        let wav = recorder.finish();
        let dir = std::env::temp_dir().join(format!("jubbio-voice-{:032x}", rand::random::<u128>()));
        if let Err(error) = std::fs::create_dir(&dir) {
            eprintln!("voice message could not be saved: {error}");
            return;
        }
        let path = dir.join("voice-message.wav");
        let attachment = super::composer::TemporaryAttachment(path.clone());
        if let Err(error) = std::fs::write(&path, &wav) {
            eprintln!("voice message could not be saved: {error}");
            return;
        }
        self.message_ui.temporary_attachments.push(attachment);
        let draft = super::composer::PendingSend {
            files: vec![path],
            reply: self.reply.take(),
            ..super::composer::PendingSend::new()
        };
        self.send_chat_draft(guild, channel, draft, cx);
    }

    /// The bar that replaces the composer while recording, or `None` when not recording.
    pub(crate) fn voice_recorder_bar(&mut self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let rec = self.voice_rec.as_ref()?;
        let round = |id: &'static str| {
            div().id(id).size(px(44.0)).flex_none().rounded(px(999.0)).flex().items_center().justify_center().cursor_pointer()
        };
        let Some(recorder) = &rec.recorder else {
            return Some(
                div()
                    .flex()
                    .items_center()
                    .justify_center()
                    .gap(px(12.0))
                    .p(px(12.0))
                    .rounded(px(12.0))
                    .bg(Theme::surface_overlay())
                    .child(div().text_sm().text_color(Theme::danger()).child(rec.error.clone().unwrap_or_default()))
                    .child(
                        div()
                            .id("voice-error-close")
                            .text_xs()
                            .text_color(Theme::text_tertiary())
                            .cursor_pointer()
                            .child(icon("icons/lucide-x.svg", 14.0, Theme::text_tertiary()))
                            .on_click(cx.listener(|this, _, _, cx| this.cancel_voice_recording(cx))),
                    )
                    .into_any_element(),
            );
        };
        let seconds = recorder.seconds();
        let time = format!("{}:{:02}", seconds / 60, seconds % 60);
        let bars = recorder.bars(48);
        let paused = rec.paused;
        let pause_glyph: AnyElement = if paused {
            icon("icons/solar-play-bold.svg", 14.0, Theme::accent_primary_text()).into_any_element()
        } else {
            div()
                .flex()
                .gap(px(3.0))
                .child(div().w(px(3.5)).h(px(14.0)).rounded(px(1.0)).bg(Theme::accent_primary_text()))
                .child(div().w(px(3.5)).h(px(14.0)).rounded(px(1.0)).bg(Theme::accent_primary_text()))
                .into_any_element()
        };
        let mut wave = div().flex_1().min_w_0().h(px(28.0)).flex().items_center().justify_end().gap(px(BAR_STEP - 3.0)).overflow_hidden();
        for level in bars {
            wave = wave.child(div().w(px(3.0)).h(px((level * 28.0 * 0.85).max(3.0))).flex_none().rounded(px(1.5)).bg(Theme::accent_primary()));
        }
        Some(
            div()
                .flex()
                .items_center()
                .justify_center()
                .gap(px(12.0))
                .px(px(16.0))
                .py(px(12.0))
                .rounded(px(12.0))
                .bg(Theme::surface_overlay())
                .child(
                    round("voice-cancel")
                        .bg(Theme::danger())
                        .child(icon("icons/solar-trash-bin-trash-bold-duotone.svg", 24.0, Theme::text_primary()))
                        .on_click(cx.listener(|this, _, _, cx| this.cancel_voice_recording(cx))),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(10.0))
                        .flex_1()
                        .max_w(px(480.0))
                        .min_w_0()
                        .pl(px(10.0))
                        .pr(px(16.0))
                        .py(px(10.0))
                        .rounded(px(999.0))
                        .bg(Theme::surface_inset())
                        .child(
                            div()
                                .id("voice-pause")
                                .size(px(36.0))
                                .flex_none()
                                .rounded(px(999.0))
                                .flex()
                                .items_center()
                                .justify_center()
                                .bg(Theme::surface_overlay())
                                .cursor_pointer()
                                .child(pause_glyph)
                                .on_click(cx.listener(|this, _, _, cx| this.toggle_voice_pause(cx))),
                        )
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(6.0))
                                .flex_none()
                                .child(div().size(px(8.0)).rounded(px(999.0)).bg(Theme::danger()).opacity(if paused { 0.4 } else { 1.0 }))
                                .child(
                                    div()
                                        .min_w(px(36.0))
                                        .text_sm()
                                        .font(crate::theme::tabular(crate::theme::inter(FontWeight::MEDIUM)))
                                        .text_color(Theme::text_secondary())
                                        .child(time),
                                ),
                        )
                        .child(wave),
                )
                .child(
                    round("voice-send")
                        .bg(Theme::accent_primary())
                        .child(icon("icons/solar-plain-bold-duotone.svg", 24.0, Theme::text_primary()))
                        .on_click(cx.listener(|this, _, _, cx| this.stop_and_send_voice(cx))),
                )
                .into_any_element(),
        )
    }
}
