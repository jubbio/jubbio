//! The "audio" section of voice settings: devices with the microphone test, input mode, processing and reset.
use super::controls::{line, note, panel, title, toggle_row, Level};
use super::{levels, mic_gain, trs, HomeView, Prefs, ShortcutKind, Theme, DEFAULT};
use crate::home::Fetch;
use crate::theme::alpha;
use crate::ui::{icon, Select};
use gpui::{canvas, div, fill, point, prelude::*, px, relative, size, AnyElement, Bounds, Context, FontWeight, SharedString, Window};

const DELAYS: &[f32] = &[0., 50., 100., 200., 300., 500.];
const SENSITIVITIES: &[f32] = &[-60., -45., -30., -20.];

/// `repeating-linear-gradient(90deg, #000 0 4px, transparent 4px 7px)` over the level and its track.
fn meter(percent: f32) -> impl IntoElement {
    let lit = level_color(percent);
    let track = Theme::surface_inset();
    canvas(
        |_, _, _| (),
        move |bounds, _, window, _| {
            let width = f32::from(bounds.size.width);
            let level = width * percent / 100.;
            let mut paint = |from: f32, to: f32, color: gpui::Rgba| {
                if to > from {
                    let origin = point(bounds.left() + px(from), bounds.top());
                    window.paint_quad(fill(Bounds::new(origin, size(px(to - from), bounds.size.height)), color));
                }
            };
            let mut start = 0f32;
            while start < width {
                let end = (start + 4.).min(width);
                let edge = level.clamp(start, end);
                paint(start, edge, lit);
                paint(edge, end, track);
                start += 7.;
            }
        },
    )
    .size_full()
}

fn level_color(percent: f32) -> gpui::Rgba {
    if percent > 70. {
        Theme::danger()
    } else if percent > 40. {
        Theme::status_warning()
    } else {
        Theme::accent_primary()
    }
}

fn caution(key: &'static str) -> gpui::Div {
    div()
        .flex()
        .items_center()
        .gap(px(6.))
        .text_size(px(12.))
        .line_height(px(16.))
        .text_color(Theme::status_warning())
        .child(icon("icons/solar-danger-triangle-bold-duotone.svg", 16., Theme::status_warning()))
        .child(div().min_w_0().child(trs(key)))
}

impl HomeView {
    /// Applies a change to the draft and refreshes the save bar.
    fn edit_voice_prefs(&mut self, cx: &mut Context<Self>, edit: impl FnOnce(&mut Prefs)) {
        if let Some(state) = self.settings.as_mut() {
            edit(&mut state.voice.prefs);
        }
        self.settings_recompute_dirty();
        cx.notify();
    }

    pub(super) fn voice_audio_sections(&mut self, width: f32, window: &mut Window, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let Some(state) = self.settings.as_ref() else { return Vec::new() };
        let prefs = state.voice.prefs.clone();
        let wide = width >= 544.;

        let input = self.voice_device_field(true, &prefs, cx);
        let output = self.voice_device_field(false, &prefs, cx);
        let devices = div()
            .w_full()
            .flex()
            .map(|d| if wide { d.flex_row() } else { d.flex_col() })
            .child(input)
            .child(if wide { div().w(px(1.)).flex_none().bg(Theme::border_subtle()) } else { line() })
            .child(output);
        let devices = panel(vec![devices.into_any_element(), self.voice_mic_test(width, cx)]);

        let modes = div()
            .w_full()
            .grid()
            .grid_cols(if wide { 2 } else { 1 })
            .gap(px(8.))
            .p(px(12.))
            .child(self.voice_mode_option(false, !prefs.push_to_talk, cx))
            .child(self.voice_mode_option(true, prefs.push_to_talk, cx));
        let mut mode = vec![modes.into_any_element()];
        if prefs.push_to_talk {
            mode.extend(self.voice_talk_key_rows(&prefs, cx));
        } else {
            let level = Level {
                unit: " dB",
                range: (-100., 0.),
                presets: SENSITIVITIES,
                limits: Some(("voice.sensitive", "voice.insensitive")),
                ..Level::percent("voice-sensitivity", "voice.inputSensitivity", prefs.input_sensitivity, 0.)
            };
            let view = cx.entity().downgrade();
            mode.push(div().w_full().p(px(16.)).child(level.view(move |value, _, cx| {
                let _ = view.update(cx, |this, cx| this.edit_voice_prefs(cx, |prefs| prefs.input_sensitivity = value.clamp(-100., 0.)));
            })).into_any_element());
        }

        // The meters only run while they can be seen and this device's microphone is in the call.
        let block = crate::user_settings::page::cull(window, cx, "voice-processing");
        let sending = block.visible && self.voice.sends_microphone();
        let measured = if sending { levels::live(window, cx) } else { None };
        let processing = block.visible.then(|| {
            let rows = vec![
                toggle_row("voice-noise", "voice.noiseSuppression", Some("voice.noiseSuppressionDesc"), prefs.noise_suppression, false, (true, false),
                    cx.listener(|this, _, _, cx| this.edit_voice_prefs(cx, |prefs| prefs.noise_suppression = !prefs.noise_suppression))),
                toggle_row("voice-auto-gain", "voice.autoGainControl", Some("voice.autoGainControlDesc"), prefs.auto_gain, false, (false, false),
                    cx.listener(|this, _, _, cx| this.edit_voice_prefs(cx, |prefs| prefs.auto_gain = !prefs.auto_gain))),
                levels::row(measured),
            ];
            section("voice.audioProcessing", rows).into_any_element()
        });

        vec![
            devices.into_any_element(),
            section("voice.inputMode", mode).pt(px(4.)).into_any_element(),
            div().w_full().pt(px(4.)).child(block.wrap(processing)).into_any_element(),
            self.voice_reset_row(cx),
        ]
    }

    fn voice_device_field(&self, input: bool, prefs: &Prefs, cx: &mut Context<Self>) -> AnyElement {
        let (devices, empty) = match self.settings.as_ref().and_then(|state| state.voice_devices.as_ref()) {
            Some(Fetch::Ready(found)) => (
                if input { found.inputs.clone() } else { found.outputs.clone() },
                if input { "voice.noInputDevice" } else { "voice.noOutputDevice" },
            ),
            Some(Fetch::Failed(_)) => (Vec::new(), "voice.devicePermissionRequired"),
            None | Some(Fetch::Loading) => (Vec::new(), "common.loading"),
        };
        let (current, volume) = if input {
            (&prefs.input_device, prefs.input_volume)
        } else {
            (&prefs.output_device, prefs.output_volume)
        };
        // A device that is no longer connected shows as the default one.
        let selected = (!devices.is_empty()).then(|| {
            let known = devices.iter().any(|(id, _)| id == current);
            if known { SharedString::from(current.clone()) } else { DEFAULT.into() }
        });
        let mut select = Select::new(if input { "voice-settings-input" } else { "voice-settings-output" }, selected)
            .full_width()
            .height(40.)
            .placeholder(trs(empty))
            .disabled(devices.is_empty());
        if !devices.iter().any(|(id, _)| id == DEFAULT) {
            select = select.option(DEFAULT, trs("common.default"));
        }
        for (id, name) in devices {
            select = select.option(id, name);
        }
        let (id, level) = if input { ("voice-input-volume", "voice.inputLevel") } else { ("voice-output-volume", "voice.outputLevel") };
        let view = cx.entity().downgrade();
        div()
            .debug_selector(move || format!("voice-device-{}", if input { "input" } else { "output" }))
            .flex_1()
            .min_w_0()
            .p(px(16.))
            .flex()
            .flex_col()
            .gap(px(12.))
            .child(
                div()
                    .w_full()
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .child(icon(
                        if input { "icons/solar-microphone-bold-duotone.svg" } else { "icons/solar-headphones-round-bold-duotone.svg" },
                        18.,
                        Theme::accent_primary_text(),
                    ))
                    .child(title(if input { "voice.microphone" } else { "voice.speakerHeadphone" }).min_w_0()),
            )
            .child(select.on_change(cx.listener(move |this, value: &SharedString, _, cx| {
                this.voice_select_device(input, value.to_string(), cx);
            })))
            .child(Level::percent(id, level, volume, 200.).view(move |value, _, cx| {
                let _ = view.update(cx, |this, cx| {
                    this.edit_voice_prefs(cx, |prefs| {
                        *(if input { &mut prefs.input_volume } else { &mut prefs.output_volume }) = value.clamp(0., 200.);
                    });
                    if let Some(state) = this.settings.as_ref() {
                        if let Some(test) = state.voice_mic.as_ref() {
                            test.set_gain(mic_gain(&state.voice.prefs));
                        }
                    }
                });
            }))
            .when(volume > 100., |d| d.child(caution("voice.volumeWarning")))
            .into_any_element()
    }

    fn voice_mic_test(&self, width: f32, cx: &mut Context<Self>) -> AnyElement {
        let Some(state) = self.settings.as_ref() else { return div().into_any_element() };
        let denied = matches!(state.voice_devices, Some(Fetch::Failed(_)));
        let level = state.voice_mic.as_ref().map(|test| ((test.level_db() + 60.) / 60. * 100.).clamp(0., 100.));
        let testing = level.is_some();
        let inline = width >= 512.;
        let danger = Theme::danger();
        let (text, glyph, ink) = if testing {
            ("voice.micTestStop", "icons/solar-stop-bold-duotone.svg", danger)
        } else {
            ("voice.micTestStart", "icons/solar-play-bold.svg", Theme::text_on_accent())
        };
        let about = if testing {
            note("voice.micTestActive")
        } else if denied {
            note("voice.micPermissionRequired").text_color(Theme::status_warning())
        } else {
            note("voice.micTestDesc")
        };
        div()
            .debug_selector(|| "voice-mic-card".into())
            .w_full()
            .flex()
            .flex_col()
            .rounded_b(px(15.))
            .bg(alpha(Theme::surface_overlay(), 0.3))
            .child(
                div()
                    .w_full()
                    .flex()
                    .items_center()
                    .gap(px(12.))
                    .px(px(16.))
                    .py(px(12.))
                    .child(div().flex_1().min_w_0().flex().flex_col().gap(px(2.)).child(title("voice.micTest")).child(about))
                    .when(inline, |d| d.child(div().w(relative(0.25)).h(px(16.)).flex_none().child(meter(level.unwrap_or(0.)))))
                    .child(
                        jubbio_ui::focus::tabbable(div().id("voice-mic-test"))
                            .flex_none()
                            .h(px(32.))
                            .px(px(10.))
                            .flex()
                            .items_center()
                            .gap(px(6.))
                            .rounded(px(10.))
                            .text_size(px(12.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(ink)
                            .cursor_pointer()
                            .map(|d| {
                                if testing {
                                    d.bg(alpha(danger, 0.15)).hover(move |s| s.bg(alpha(danger, 0.2)))
                                } else {
                                    d.bg(Theme::accent_primary()).hover(|s| s.bg(Theme::accent_primary_hover()))
                                }
                            })
                            .child(icon(glyph, 14., ink))
                            .child(trs(text))
                            .on_click(cx.listener(|this, _, _, cx| this.voice_toggle_mic_test(cx))),
                    ),
            )
            // Too narrow for the bar inside the row: it moves below while the test runs.
            .children(level.filter(|_| !inline).map(|level| {
                div().w_full().px(px(16.)).pb(px(12.)).child(
                    div()
                        .w_full()
                        .h(px(6.))
                        .rounded_full()
                        .overflow_hidden()
                        .bg(Theme::surface_inset())
                        .child(div().h_full().w(relative(level / 100.)).rounded_full().bg(Theme::accent_primary())),
                )
            }))
            .into_any_element()
    }

    fn voice_mode_option(&self, push_to_talk: bool, checked: bool, cx: &mut Context<Self>) -> AnyElement {
        let (id, glyph, label, about) = if push_to_talk {
            ("voice-mode-ptt", "icons/solar-radio-bold-duotone.svg", "voice.pushToTalk", "voice.pushToTalkDesc")
        } else {
            ("voice-mode-vad", "icons/solar-soundwave-bold-duotone.svg", "voice.voiceActivity", "voice.voiceActivityDesc")
        };
        let ink = if checked { Theme::accent_primary_text() } else { Theme::text_primary() };
        jubbio_ui::focus::tabbable(div().id(id))
            .debug_selector(move || id.to_string())
            .w_full()
            .min_w_0()
            .flex()
            .items_center()
            .gap(px(12.))
            .p(px(12.))
            .rounded(px(14.))
            .border_1()
            .cursor_pointer()
            .map(|d| {
                if checked {
                    d.border_color(Theme::accent_border()).bg(Theme::accent_subtle())
                } else {
                    d.border_color(Theme::border_subtle())
                        .bg(alpha(Theme::surface_overlay(), 0.4))
                        .hover(|s| s.bg(Theme::interactive_hover()))
                }
            })
            .on_click(cx.listener(move |this, _, _, cx| {
                this.settings_stop_voice_mic_test();
                this.edit_voice_prefs(cx, |prefs| prefs.push_to_talk = push_to_talk);
            }))
            .child(icon(glyph, 20., if checked { ink } else { Theme::text_secondary() }))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .gap(px(2.))
                    .child(
                        div()
                            .text_size(px(13.))
                            .line_height(px(19.5))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(ink)
                            .child(trs(label)),
                    )
                    .child(note(about)),
            )
            .child(div().size(px(16.)).flex_none().rounded_full().map(|d| {
                if checked {
                    d.border(px(5.)).border_color(Theme::accent_primary())
                } else {
                    d.border_1().border_color(Theme::border_strong())
                }
            }))
            .into_any_element()
    }

    /// Everything the push-to-talk mode adds under the two modes.
    fn voice_talk_key_rows(&mut self, prefs: &Prefs, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let shortcut = self.voice_shortcut(ShortcutKind::Ptt, cx);
        let view = cx.entity().downgrade();
        let delay = Level {
            hint: Some("voice.releaseDelayDesc"),
            unit: " ms",
            step: 10.,
            presets: DELAYS,
            snap: 15.,
            ..Level::percent("voice-ptt-delay", "voice.releaseDelay", f32::from(prefs.ptt_release_delay), 500.)
        };
        let delay = delay.view(move |value, _, cx| {
            let _ = view.update(cx, |this, cx| this.edit_voice_prefs(cx, |prefs| prefs.ptt_release_delay = value.clamp(0., 500.) as u16));
        });
        let mut rows = vec![
            div()
                .w_full()
                .flex()
                .flex_col()
                .child(shortcut)
                .when(prefs.ptt_key.is_none(), |d| d.child(caution("voice.pttKeyNotAssigned").gap(px(8.)).px(px(16.)).pb(px(12.))))
                .into_any_element(),
            div().w_full().p(px(16.)).child(delay).into_any_element(),
            toggle_row("voice-ptt-sound", "voice.soundEffect", Some("voice.soundEffectDesc"), prefs.ptt_sound, false, (false, !prefs.ptt_sound),
                cx.listener(|this, _, _, cx| this.edit_voice_prefs(cx, |prefs| prefs.ptt_sound = !prefs.ptt_sound))),
        ];
        if prefs.ptt_sound {
            let view = cx.entity().downgrade();
            let volume = Level { step: 5., ..Level::percent("voice-ptt-sound-volume", "voice.soundEffectLevel", prefs.ptt_sound_volume, 100.) };
            rows.push(div().w_full().p(px(16.)).child(volume.view(move |value, _, cx| {
                let _ = view.update(cx, |this, cx| this.edit_voice_prefs(cx, |prefs| prefs.ptt_sound_volume = value.clamp(0., 100.)));
            })).into_any_element());
        }
        rows
    }

    fn voice_reset_row(&self, cx: &mut Context<Self>) -> AnyElement {
        div()
            .w_full()
            .pt(px(4.))
            .child(
                div()
                    .w_full()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .justify_between()
                    .gap(px(12.))
                    .border_t_1()
                    .border_color(Theme::border_subtle())
                    .pt(px(16.))
                    .child(note("voice.resetSettingsDesc").flex_1().flex_basis(px(288.)).min_w_0())
                    .child(
                        jubbio_ui::focus::tabbable(div().id("voice-reset"))
                            .flex_none()
                            .h(px(32.))
                            .px(px(10.))
                            .flex()
                            .items_center()
                            .gap(px(6.))
                            .rounded(px(10.))
                            .border_1()
                            .border_color(Theme::border_default())
                            .text_size(px(12.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(Theme::text_secondary())
                            .cursor_pointer()
                            .hover(|d| d.bg(alpha(Theme::danger(), 0.1)).text_color(Theme::danger()))
                            .on_click(cx.listener(|this, _, _, cx| this.voice_reset_to_defaults(cx)))
                            .child(icon("icons/solar-refresh-bold-duotone.svg", 16., Theme::text_secondary()))
                            .child(trs("voice.resetSettings")),
                    ),
            )
            .into_any_element()
    }
}

fn section(heading: &'static str, rows: Vec<AnyElement>) -> gpui::Div {
    div().w_full().flex().flex_col().gap(px(12.)).child(title(heading)).child(panel(rows))
}
