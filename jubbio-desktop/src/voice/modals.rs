//! Voice permission, blocked-user, reconnect and quality dialogs plus the room stats and
//! soundboard panels (React `VoicePermissionModal`, `BlockedUserInVoiceModal`,
//! `VoiceReconnectModal`, `CameraQualityModal` / `ScreenShareQualityModal`, `RoomStatsPanel`,
//! `SoundboardButton`). Every string comes from the shared catalog except the technical
//! `RTT`/`Jitter` acronyms and the `Nexus` lock badge, which React also hard-codes.
use super::{engine, PermissionKind, QualitySetting};
use crate::home::HomeView;
use crate::i18n::tr;
use crate::theme::{alpha, tw, Theme};
use crate::ui::dialog::{dialog_body, dialog_description, dialog_footer, dialog_header, dialog_title, DialogButton};
use crate::ui::{Button, ButtonVariant, Dialog};
use gpui::{div, prelude::*, px, AnyElement, Context, SharedString};

/// React `VARIANT_COLORS` + the per-type icon.
fn permission_style(kind: PermissionKind) -> (&'static str, gpui::Rgba, gpui::Rgba, &'static str) {
    // (icon, background, foreground, React variant label)
    let danger = (alpha(tw::red_500(), 0.2), tw::red_400(), "danger");
    let warning = (alpha(tw::amber_500(), 0.2), tw::amber_400(), "warning");
    let default = (alpha(Theme::accent_primary(), 0.2), Theme::accent_primary(), "default");
    let icon = match kind {
        PermissionKind::Speak
        | PermissionKind::ServerMuted
        | PermissionKind::MicError
        | PermissionKind::NoDevice => "icons/solar-microphone-bold-duotone.svg",
        PermissionKind::Stream | PermissionKind::ServerStreamDisabled | PermissionKind::ScreenError => {
            "icons/solar-monitor-bold-duotone.svg"
        }
        PermissionKind::Video
        | PermissionKind::ServerVideoDisabled
        | PermissionKind::CameraNoDevice
        | PermissionKind::CameraPermissionDenied
        | PermissionKind::CameraError => "icons/solar-videocamera-record-bold-duotone.svg",
        PermissionKind::Vad => "icons/solar-soundwave-bold-duotone.svg",
        PermissionKind::PermissionDenied => "icons/solar-danger-triangle-bold-duotone.svg",
        PermissionKind::Connect | PermissionKind::ChannelFull => "icons/solar-volume-loud-bold-duotone.svg",
        PermissionKind::ScreenPermissionDenied => "icons/solar-monitor-bold-duotone.svg",
    };
    let (bg, fg, variant) = match kind {
        PermissionKind::Connect
        | PermissionKind::Speak
        | PermissionKind::Stream
        | PermissionKind::Video
        | PermissionKind::NoDevice
        | PermissionKind::CameraNoDevice => danger,
        PermissionKind::ChannelFull
        | PermissionKind::ServerMuted
        | PermissionKind::ServerVideoDisabled
        | PermissionKind::ServerStreamDisabled
        | PermissionKind::PermissionDenied
        | PermissionKind::CameraPermissionDenied
        | PermissionKind::ScreenPermissionDenied
        | PermissionKind::Vad => warning,
        _ => default,
    };
    (icon, bg, fg, variant)
}

impl HomeView {
    /// React `VoicePermissionModal`.
    pub(crate) fn voice_permission_modal(&mut self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let kind = self.voice.permission?;
        let (icon, bg, fg, _) = permission_style(kind);
        let (title, subtitle, description) = kind.keys();
        let (subtitle, description) = if cfg!(target_os = "macos") {
            match kind {
                PermissionKind::CameraPermissionDenied => (
                    "voicePermission.screenPermissionSubtitle",
                    "voicePermission.macCameraPermissionDesc",
                ),
                PermissionKind::ScreenPermissionDenied => (
                    subtitle,
                    "voicePermission.macScreenPermissionDesc",
                ),
                _ => (subtitle, description),
            }
        } else {
            (subtitle, description)
        };
        let title = tr(title);
        let subtitle = tr(subtitle);
        let description = tr(description);
        let weak = cx.entity().downgrade();
        let close = weak.clone();
        let dismiss = weak.clone();
        // React `accountRestricted`: the account's own restriction explains the refusal
        let action = match kind {
            PermissionKind::Connect | PermissionKind::ChannelFull => "voice.join",
            PermissionKind::Video
            | PermissionKind::ServerVideoDisabled
            | PermissionKind::CameraNoDevice
            | PermissionKind::CameraPermissionDenied
            | PermissionKind::CameraError => "voice.camera",
            PermissionKind::Stream
            | PermissionKind::ServerStreamDisabled
            | PermissionKind::ScreenPermissionDenied
            | PermissionKind::ScreenError => "voice.stream",
            _ => "voice.speak",
        };
        // a refused join concerns the server on screen, not the one of a running session
        let viewed = self
            .server
            .as_ref()
            .and_then(|state| self.data().and_then(|data| data.guilds.get(state.guild)))
            .map(|guild| guild.id.clone());
        let scope = match kind {
            PermissionKind::Connect => viewed,
            _ => self.voice.guild_id.clone(),
        };
        let restricted = !self.voice_moderation_allowed(action, scope.as_deref());
        let retry = kind.retry();
        // `px-5 pb-4`, `text-[13px] leading-relaxed`
        let mut body = div()
            .px(px(20.0))
            .pb(px(16.0))
            .child(div().text_size(px(13.0)).line_height(px(21.0)).text_color(Theme::text_tertiary()).child(description));
        if restricted {
            body = body.child(
                div()
                    .mt(px(12.0))
                    .rounded(px(6.0))
                    .bg(alpha(Theme::status_warning(), 0.1))
                    .p(px(12.0))
                    .child(div().text_size(px(13.0)).line_height(px(21.0)).text_color(Theme::text_secondary()).child(tr("moderation.voicePermissionRestriction")))
                    .child(
                        div()
                            .id("voice-permission-details")
                            .mt(px(6.0))
                            .text_size(px(13.0))
                            .font(crate::theme::inter(gpui::FontWeight::MEDIUM))
                            .text_color(tw::orange_400())
                            .cursor_pointer()
                            .child(tr("moderation.viewDetails"))
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.voice.permission = None;
                                this.open_moderation_dialog(cx);
                            })),
                    ),
            );
        }
        let footer = dialog_footer().px(px(20.0));
        let footer = if retry {
            footer
                .child(div().flex_1().child(
                    Button::new("voice-permission-listener", tr("voicePermission.continueAsListener"))
                        .variant(ButtonVariant::Ghost)
                        .full_width()
                        .on_click(move |_, _, cx| {
                            let _ = close.update(cx, |this, cx| {
                                this.voice.permission = None;
                                cx.notify();
                            });
                        }),
                ))
                .child(div().flex_1().child(
                    Button::new("voice-permission-retry", tr("voicePermission.retry"))
                        .full_width()
                        .on_click(cx.listener(|this, _, _, cx| this.retry_voice_permission(cx))),
                ))
        } else {
            footer.child(div().flex_1().child(
                Button::new("voice-permission-ok", tr("voicePermission.ok"))
                    .full_width()
                    .on_click(move |_, _, cx| {
                        let _ = weak.update(cx, |this, cx| {
                            this.voice.permission = None;
                            cx.notify();
                        });
                    }),
            ))
        };
        Some(
            Dialog::new("voice-permission")
                .plain()
                .max_width(448.0)
                .on_dismiss(move |_, cx| {
                    let _ = dismiss.update(cx, |this, cx| {
                        this.voice.permission = None;
                        cx.notify();
                    });
                })
                .child(
                    // `px-5 pt-5 pb-4`
                    div().px(px(20.0)).pt(px(20.0)).pb(px(16.0)).child(
                        div()
                            .flex()
                            .items_start()
                            .gap(px(12.0))
                            .child(
                                div()
                                    .size(px(40.0))
                                    .flex_none()
                                    .rounded(px(8.0))
                                    .bg(bg)
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .child(crate::ui::icon(
                                        icon,
                                        20.0,
                                        if matches!(kind, PermissionKind::ServerMuted | PermissionKind::NoDevice) { alpha(fg, 0.5) } else { fg },
                                    )),
                            )
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .child(dialog_title(title, 16.0))
                                    .child(dialog_description(subtitle, 14.0).mt(px(2.0))),
                            ),
                    ),
                )
                .child(body)
                .child(footer)
                .into_any_element(),
        )
    }

    fn retry_voice_permission(&mut self, cx: &mut Context<Self>) {
        let Some(kind) = self.voice.permission.take() else { return };
        match kind {
            PermissionKind::MicError | PermissionKind::PermissionDenied => {
                if self.voice.self_mute {
                    self.toggle_self_mute(cx);
                } else if let Some(engine) = &self.voice.engine {
                    // Capture may have failed while the UI still shows an
                    // unmuted microphone. Retry must reach the audio worker.
                    engine.send(engine::Command::Audio {
                        muted: false,
                        deaf: self.voice.self_deaf,
                    });
                }
            }
            PermissionKind::NoDevice => {
                if let Some(engine) = &self.voice.engine {
                    engine.send(engine::Command::Sources);
                }
                self.voice.picker.get_or_insert(false);
                if let Some(engine) = &self.voice.engine {
                    engine.send(engine::Command::Sources);
                }
            }
            PermissionKind::CameraNoDevice
            | PermissionKind::CameraError
            | PermissionKind::CameraPermissionDenied => {
                self.open_camera_picker(cx);
            }
            PermissionKind::ScreenError | PermissionKind::ScreenPermissionDenied => {
                self.voice.picker = Some(true);
                self.voice.picker_tab = super::ui::PickerTab::Screens;
                self.voice.picker_selected = None;
                if let Some(engine) = &self.voice.engine {
                    engine.send(engine::Command::Sources);
                }
                self.load_voice_thumbnails(cx);
            }
            _ => {}
        }
        cx.notify();
    }

    /// React `BlockedUserInVoiceModal`.
    pub(crate) fn voice_blocked_modal(&mut self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let names = self.voice.blocked.clone()?;
        let weak = cx.entity().downgrade();
        let leave = weak.clone();
        let shown: Vec<SharedString> = names.iter().take(3).map(|name| SharedString::from(name.clone())).collect();
        let remaining = names.len().saturating_sub(3);
        let description = if names.len() == 1 {
            crate::i18n::format("blockedUserVoice.descSingle", &[("name", &names[0])])
        } else if remaining > 0 {
            let joined = shown.iter().map(SharedString::as_ref).collect::<Vec<_>>().join(", ");
            crate::i18n::format(
                "blockedUserVoice.descMultipleMore",
                &[("names", &joined), ("count", &remaining.to_string())],
            )
        } else {
            let joined = shown.iter().map(SharedString::as_ref).collect::<Vec<_>>().join(", ");
            crate::i18n::format("blockedUserVoice.descMultiple", &[("names", &joined)])
        };
        Some(
            Dialog::new("voice-blocked-users")
                .plain()
                .max_width(384.0)
                .on_dismiss(move |_, cx| {
                    let _ = weak.update(cx, |this, cx| this.dismiss_blocked_in_voice(false, cx));
                })
                .child(
                    dialog_header().child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(12.0))
                            .child(
                                div()
                                    .size(px(40.0))
                                    .flex_none()
                                    .rounded(px(12.0))
                                    .bg(alpha(tw::red_500(), 0.15))
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .child(crate::ui::icon("icons/solar-forbidden-bold-duotone.svg", 20.0, tw::red_400())),
                            )
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .child(dialog_title(tr("blockedUserVoice.title"), 16.0))
                                    .child(dialog_description(tr("blockedUserVoice.subtitle"), 13.0)),
                            ),
                    ),
                )
                .child(
                    dialog_body()
                        .child(
                            div()
                                .text_size(px(13.0))
                                .line_height(px(20.0))
                                .text_color(Theme::text_tertiary())
                                .child(description),
                        )
                        .child(
                            div()
                                .mt(px(14.0))
                                .flex()
                                .items_center()
                                .gap(px(10.0))
                                .cursor_pointer()
                                .child(
                                    crate::ui::Checkbox::new("voice-blocked-remember", self.voice.blocked_remember)
                                        .on_change(cx.listener(|this, checked: &bool, _, cx| {
                                            this.voice.blocked_remember = *checked;
                                            cx.notify();
                                        })),
                                )
                                .child(
                                    div()
                                        .text_size(px(13.0))
                                        .text_color(Theme::text_secondary())
                                        .child(tr("blockedUserVoice.dontShowAgain")),
                                ),
                        ),
                )
                .child(
                    dialog_footer()
                        .flex()
                        .gap(px(12.0))
                        .child(
                            DialogButton::new("voice-blocked-leave", tr("blockedUserVoice.leave"))
                                .outline()
                                .on_click(move |_, _, cx| {
                                    let _ = leave.update(cx, |this, cx| {
                                        this.voice.blocked = None;
                                        this.leave_voice(cx);
                                    });
                                }),
                        )
                        .child(
                            DialogButton::new("voice-blocked-continue", tr("blockedUserVoice.continue"))
                                .primary()
                                .on_click(cx.listener(|this, _, _, cx| {
                                    let remember = this.voice.blocked_remember;
                                    this.dismiss_blocked_in_voice(remember, cx);
                                })),
                        ),
                )
                .into_any_element(),
        )
    }

    /// React `VoiceReconnectModal`.
    pub(crate) fn voice_reconnect_modal(&mut self, cx: &mut Context<Self>) -> Option<AnyElement> {
        if !self.voice.reconnect {
            return None;
        }
        let weak = cx.entity().downgrade();
        let dismiss = weak.clone();
        // Device/transport failures are not failures to renew a voice token.
        let description = self.voice.snapshot.error.map(tr)
            .unwrap_or_else(|| tr("voiceReconnect.description"));
        Some(
            Dialog::new("voice-reconnect")
                .plain()
                .max_width(384.0)
                .on_dismiss(move |_, cx| {
                    let _ = dismiss.update(cx, |this, cx| {
                        this.voice.reconnect = false;
                        this.leave_voice(cx);
                    });
                })
                .child(
                    dialog_header().child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(12.0))
                            .child(
                                div()
                                    .size(px(40.0))
                                    .flex_none()
                                    .rounded(px(12.0))
                                    .bg(alpha(tw::red_500(), 0.15))
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .child(crate::ui::icon("icons/solar-danger-triangle-bold-duotone.svg", 20.0, tw::red_400())),
                            )
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .child(dialog_title(tr("voiceReconnect.title"), 16.0))
                                    .child(dialog_description(tr("voiceReconnect.subtitle"), 13.0)),
                            ),
                    ),
                )
                .child(
                    dialog_body().child(
                        div()
                            .text_size(px(13.0))
                            .line_height(px(20.0))
                            .text_color(Theme::text_tertiary())
                            .child(description),
                    ),
                )
                .child(
                    dialog_footer()
                        .flex()
                        .gap(px(12.0))
                        .child(
                            DialogButton::new("voice-reconnect-disconnect", tr("voiceReconnect.disconnect"))
                                .outline()
                                .on_click(move |_, _, cx| {
                                    let _ = weak.update(cx, |this, cx| {
                                        this.voice.reconnect = false;
                                        this.leave_voice(cx);
                                    });
                                }),
                        )
                        .child(
                            DialogButton::new("voice-reconnect-retry", tr("voiceReconnect.reconnect"))
                                .primary()
                                .on_click(cx.listener(|this, _, _, cx| this.reconnect_voice(cx))),
                        ),
                )
                .into_any_element(),
        )
    }

    /// The server policy's ceiling for the quality dialogs and the capture: `(max height, max fps, max bitrate in kbps)`
    /// (web `useScreenSharePolicy`; the camera has its own height and rate limits).
    pub(crate) fn voice_policy_caps(&self, screen: bool) -> (i64, i64, i64) {
        let policy = self.voice.policy.as_ref();
        let (mut max_height, mut max_fps, max_kbps) = match policy {
            Some(policy) => match &policy.data {
                Some(data) => (data.max_height, data.max_fps, data.max_bitrate_kbps),
                None => (policy.max_height, policy.max_fps, policy.max_bitrate_kbps),
            },
            None => (720, 30, 3000),
        };
        if !screen {
            if let Some(camera) = policy.and_then(|policy| policy.camera.as_ref()) {
                max_height = camera.max_height;
                max_fps = camera.max_fps;
            }
        }
        (max_height, max_fps, max_kbps)
    }

    /// React `CameraQualityModal` / `ScreenShareQualityModal` over the shared `QualityPicker` parts: the readout (big
    /// resolution, frame rate, bandwidth bar), the preset list with its Nexus-locked rows, the preset's description or
    /// the custom resolution / frame-rate pickers, and the full-width apply key.
    pub(crate) fn voice_quality_modal(&mut self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let screen = self.voice.quality?;
        let (max_height, max_fps, max_kbps) = self.voice_policy_caps(screen);
        let presets = QualitySetting::presets(screen);
        let names = if screen { &SCREEN_PRESETS[..] } else { &CAMERA_PRESETS[..] };
        let draft = self.voice.quality_draft;
        let custom = self.voice.quality_custom;
        let selected_preset = self.voice.quality_preset.min(presets.len() - 1);

        // The readout shows what will really be applied.
        let (resolution_label, shown_fps, shown_kbps, ceiling) = if screen {
            let height = i64::from(draft.height).min(max_height);
            let fps = i64::from(draft.fps).min(max_fps);
            let kbps = if custom { calculate_bitrate(height, fps) } else { i64::from(presets[selected_preset].bitrate) }.min(max_kbps);
            (if height >= 2160 { "4K".to_owned() } else { format!("{height}p") }, fps, kbps, max_kbps.max(3000))
        } else {
            let height = i64::from(draft.height).min(max_height);
            let fps = i64::from(draft.fps).min(max_fps);
            let kbps = if custom {
                (height as f64 * fps as f64 * 0.06).round() as i64
            } else {
                i64::from(presets[selected_preset].bitrate)
            }.min(max_kbps);
            (format!("{height}p"), fps, kbps, max_kbps.max(3000))
        };

        let mut rows = div().flex().flex_col().flex_none().gap(px(2.0)).rounded(px(12.0)).bg(alpha(Theme::surface_base(), 0.8)).p(px(4.0));
        for (index, preset) in presets.iter().copied().enumerate() {
            let locked = i64::from(preset.height) > max_height || i64::from(preset.fps) > max_fps;
            rows = rows.child(
                quality_row(
                    format!("voice-quality-preset-{index}"),
                    crate::i18n::tr(names[index].0).to_owned(),
                    format!("{}p · {} FPS", preset.height, preset.fps),
                    !custom && selected_preset == index,
                    locked,
                )
                .on_click(cx.listener(move |this, _, _, cx| {
                    if locked {
                        return;
                    }
                    this.voice.quality_draft = preset;
                    this.voice.quality_preset = index;
                    this.voice.quality_custom = false;
                    cx.notify();
                })),
            );
        }
        rows = rows.child(
            quality_row(
                "voice-quality-custom".to_owned(),
                crate::i18n::tr("server.custom").to_string(),
                String::new(),
                custom,
                false,
            )
            .on_click(cx.listener(|this, _, _, cx| {
                this.voice.quality_custom = true;
                cx.notify();
            })),
        );

        let mut body = div()
            .id("voice-quality-options")
            .max_h(px((self.voice.panel.viewport.1 - 200.).clamp(260., 570.)))
            .overflow_y_scroll()
            .flex()
            .flex_col()
            .min_h_0()
            .gap(px(16.0))
            .px(px(20.0))
            .pb(px(20.0))
            .child(quality_readout(resolution_label, shown_fps, shown_kbps, ceiling))
            .child(rows);
        if !custom {
            body = body.child(
                div().text_size(px(12.0)).line_height(px(16.0)).text_color(Theme::text_muted()).child(SharedString::from(crate::i18n::tr(names[selected_preset].1))),
            );
        } else {
            let (height_labels, height_values): (&[&'static str], &[i64]) = if screen {
                (&["480p", "720p", "1080p", "2K", "4K"], &[480, 720, 1080, 1440, 2160])
            } else {
                (&["360p", "480p", "720p", "1080p"], &[360, 480, 720, 1080])
            };
            let (fps_labels, fps_values): (&[&'static str], &[i64]) = if screen {
                (&["5", "15", "24", "30", "60"], &[5, 15, 24, 30, 60])
            } else {
                (&["15", "24", "30"], &[15, 24, 30])
            };
            body = body.child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(16.0))
                    .child(segmented(
                        "voice-quality-height",
                        crate::i18n::tr("voice.stats.resolution").to_string(),
                        height_labels,
                        height_values,
                        i64::from(draft.height),
                        max_height,
                        cx,
                        |this, value| this.voice.quality_draft.height = value as u32,
                    ))
                    .child(segmented(
                        "voice-quality-fps",
                        crate::i18n::tr("voice.frameRate").to_string(),
                        fps_labels,
                        fps_values,
                        i64::from(draft.fps),
                        max_fps,
                        cx,
                        |this, value| this.voice.quality_draft.fps = value as u32,
                    )),
            );
        }

        let (title, description) = if screen {
            (
                crate::i18n::tr("voice.streamQuality.title"),
                crate::i18n::tr("voice.streamQuality.desc"),
            )
        } else {
            (
                crate::i18n::tr("voice.cameraQuality.title"),
                crate::i18n::tr("voice.cameraQuality.desc"),
            )
        };
        let weak = cx.entity().downgrade();
        Some(
            Dialog::new("voice-quality")
                .plain()
                .max_width(448.0)
                .priority(215)
                .on_dismiss(move |_, cx| {
                    let _ = weak.update(cx, |this, cx| this.close_voice_quality(cx));
                })
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(4.0))
                        .px(px(20.0))
                        .pt(px(20.0))
                        .pb(px(16.0))
                        .child(dialog_title(title, 18.0))
                        .child(dialog_description(description, 14.0)),
                )
                .child(body)
                .child(
                    div()
                        .flex()
                        .px(px(20.0))
                        .py(px(16.0))
                        .border_t_1()
                        .border_color(Theme::border_subtle())
                        .bg(alpha(Theme::surface_base(), 0.5))
                        .child(
                            DialogButton::new("voice-quality-apply", crate::i18n::tr("messageExpiry.apply"))
                                .primary()
                                .on_click(cx.listener(|this, _, _, cx| this.apply_voice_quality(cx))),
                        ),
                )
                .into_any_element(),
        )
    }

    /// React `RoomStatsPanel` popover: the connection quality header with its close key, the four sparkline cards
    /// (RTT, loss, download, upload), the bitrate / transport rows, the video streams and the diagnosis box. It lives in
    /// a popover under the room-stats pill and closes on a click outside, like the other popovers.
    pub(crate) fn voice_stats_panel(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        use gpui::{point, Corner, PathBuilder};
        let pill = crate::ui::anchor::bounds("voice-room-stats")?;
        let stats = self.voice.snapshot.stats.clone().unwrap_or_default();
        let known = self.voice.snapshot.stats.is_some();
        let history = &self.voice.stats_history;
        let identity = self.me_id().unwrap_or_default();
        let quality = self.voice.snapshot.quality.get(&identity).copied().unwrap_or_default();
        let (label, color, bars) = stats_quality(quality);
        let bars_row = |color: gpui::Rgba| {
            let mut row = div().flex().items_end().gap(px(2.0)).h(px(14.0));
            for level in 1..=4 {
                row = row.child(
                    div().w(px(3.0)).h(px(level as f32 * 3.5)).bg(color).when(level > bars, |bar| bar.opacity(0.25)),
                );
            }
            row
        };
        let muted = Theme::text_tertiary();
        let fmt_kbps = |kbps: f32| if kbps >= 1000.0 { format!("{:.1} Mbps", kbps / 1000.0) } else { format!("{} kbps", kbps.round() as i64) };
        let dash = || "—".to_owned();

        let spark = |data: Vec<f32>, line: gpui::Rgba| {
            gpui::canvas(
                |_, _, _| (),
                move |bounds, _, window, _| {
                    if data.len() < 2 {
                        return;
                    }
                    let max = data.iter().copied().fold(1.0_f32, f32::max);
                    let (w, h) = (f32::from(bounds.size.width), f32::from(bounds.size.height));
                    let mut path = PathBuilder::stroke(px(1.5));
                    for (i, value) in data.iter().enumerate() {
                        let x = i as f32 / (STATS_HISTORY - 1) as f32 * w;
                        let y = h - (value / max) * (h * 26.0 / 28.0);
                        let at = point(bounds.origin.x + px(x), bounds.origin.y + px(y));
                        if i == 0 { path.move_to(at) } else { path.line_to(at) }
                    }
                    if let Ok(path) = path.build() {
                        window.paint_path(path, line);
                    }
                },
            )
            .w_full()
            .h(px(28.0))
        };
        let card = |key: String, value: String, data: Vec<f32>, line: gpui::Rgba| {
            div()
                .flex_1()
                .min_w_0()
                .rounded(px(12.0))
                .border_1().border_color(alpha(line, 0.16))
                .bg(alpha(line, 0.055))
                .p(px(10.0))
                .child(div().text_size(px(11.0)).line_height(px(16.0)).font(crate::theme::inter(gpui::FontWeight::MEDIUM)).text_color(muted).child(SharedString::from(key)))
                .child(div().text_size(px(14.0)).line_height(px(20.0)).font(crate::theme::tabular(crate::theme::inter(gpui::FontWeight::BOLD))).text_color(Theme::text_primary()).child(SharedString::from(value)))
                .child(spark(data, line))
        };
        let row = |key: String, value: String| {
            div()
                .flex()
                .items_center()
                .justify_between()
                .gap(px(12.0))
                .text_size(px(12.0))
                .line_height(px(16.0))
                .child(div().text_color(muted).child(SharedString::from(key)))
                .child(div().min_w_0().truncate().font(crate::theme::tabular(crate::theme::inter(gpui::FontWeight::SEMIBOLD))).text_color(Theme::text_primary()).child(SharedString::from(value)))
        };
        let heading = |text: String, color: gpui::Rgba| {
            div().text_size(px(11.0)).line_height(px(16.0)).font(crate::theme::inter(gpui::FontWeight::SEMIBOLD)).text_color(color).child(SharedString::from(text.to_uppercase()))
        };

        let header = div()
            .flex()
            .items_center()
            .justify_between()
            .child(
                div().flex().items_center().gap(px(10.0))
                    .child(div().text_size(px(15.0)).font(crate::theme::inter(gpui::FontWeight::SEMIBOLD)).child(tr("voice.stats.connection")))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(6.0)).px(px(9.0)).py(px(3.0)).rounded_full().bg(alpha(color, 0.11))
                            .text_size(px(12.0))
                            .line_height(px(18.0))
                            .font(crate::theme::inter(gpui::FontWeight::BOLD))
                            .text_color(color)
                            .child(bars_row(color))
                            .child(label),
                    ),
            )
            .child(
                div()
                    .id("voice-stats-close")
                    .size(px(32.0))
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded_full()
                    .cursor_pointer()
                    .hover(|style| style.bg(Theme::border_subtle()))
                    .child(crate::ui::icon("icons/lucide-x.svg", 20.0, Theme::text_secondary()))
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.voice.stats_open = false;
                        cx.notify();
                    })),
            );

        let worst_loss = stats.loss_pct;
        let cards = div()
            .flex()
            .flex_col()
            .gap(px(8.0))
            .child(
                div()
                    .flex()
                    .gap(px(8.0))
                    .child(card(
                        "RTT".into(),
                        stats.rtt_ms.map(|rtt| format!("{rtt} ms")).unwrap_or_else(dash),
                        history.rtt.clone(),
                        Theme::accent_primary(),
                    ))
                    .child(card(
                        crate::i18n::tr("voice.stats.packetLoss").to_owned(),
                        format!("{worst_loss:.1}%"),
                        history.loss.clone(),
                        if worst_loss > 2.0 { Theme::status_warning() } else { tw::green_400() },
                    )),
            )
            .child(
                div()
                    .flex()
                    .gap(px(8.0))
                    .child(card(
                        crate::i18n::tr("voice.stats.download").to_owned(),
                        fmt_kbps(stats.inbound_kbps),
                        history.down.clone(),
                        gpui::rgb(0x4ade80),
                    ))
                    .child(card(
                        crate::i18n::tr("voice.stats.upload").to_owned(),
                        fmt_kbps(stats.outbound_kbps),
                        history.up.clone(),
                        Theme::accent_primary(),
                    )),
            );

        let rows = div()
            .flex()
            .flex_col()
            .gap(px(8.0)).p(px(12.0)).rounded(px(12.0)).bg(Theme::surface_inset())
            .child(row(tr("voice.stats.microphoneBitrate").to_string(), stats.mic_kbps.map(|kbps| format!("{kbps:.1} kbps")).unwrap_or_else(dash)))
            .children(stats.mic_limit_kbps.map(|value| row(tr("voice.stats.channelBitrate").to_string(), format!("{value} kbps"))))
            .children(stats.desktop_kbps.map(|value| row(tr("voice.streamAudio").to_string(), fmt_kbps(value))))
            .child(div().w_full().h(px(1.0)).bg(Theme::border_subtle()))
            .child(row(
                crate::i18n::tr("voice.stats.transport").to_owned(),
                if stats.transport.is_empty() { dash() } else { stats.transport.clone() },
            ))
            .child(row("Jitter (ses)".into(), format!("{:.1} ms", stats.jitter_ms)))
            .child(row(
                crate::i18n::tr("voice.stats.availUp").to_owned(),
                stats.avail_out_kbps.map(fmt_kbps).unwrap_or_else(dash),
            ))
            .child(row(
                crate::i18n::tr("voice.stats.availDown").to_owned(),
                stats.avail_in_kbps.map(fmt_kbps).unwrap_or_else(dash),
            ));

        let mut video_block = None;
        if !stats.videos.is_empty() {
            let mut list = div().flex().flex_col().gap(px(8.0));
            for video in &stats.videos {
                let mut tags = div().flex().flex_wrap().gap_x(px(12.0)).gap_y(px(2.0)).text_size(px(12.0)).line_height(px(16.0)).text_color(Theme::text_secondary());
                tags = tags
                    .child(SharedString::from(video.codec.clone()))
                    .child(SharedString::from(format!("{} {:.1}%", crate::i18n::tr("voice.stats.packetLoss"), video.loss_pct)))
                    .child(SharedString::from(format!("jitter {:.1} ms", video.jitter_ms)));
                if !video.implementation.is_empty() {
                    tags = tags.child(SharedString::from(video.implementation.clone()));
                }
                if let Some(ms) = video.processing_ms {
                    tags = tags.child(SharedString::from(format!("{} {:.1} ms", if video.inbound { "decode" } else { "encode" }, ms)));
                }
                #[cfg(windows)]
                if let Some(gpu) = video.gpu {
                    tags = tags.child(SharedString::from(format!(
                        "{} {} / {}",
                        crate::i18n::tr("voice.stats.videoTarget"),
                        fmt_kbps(gpu.target_kbps as f32),
                        fmt_kbps(gpu.ceiling_kbps as f32),
                    )));
                    if gpu.recent_drops > 0 {
                        tags = tags.child(SharedString::from(format!("drop {} / {:.1}s", gpu.recent_drops, gpu.seconds)));
                    }
                }
                if video.frames_dropped > 0 {
                    tags = tags.child(SharedString::from(format!("drop {}", video.frames_dropped)));
                }
                if video.freezes > 0 {
                    tags = tags.child(SharedString::from(format!("freeze {}", video.freezes)));
                }
                if let Some(limit) = &video.limitation {
                    tags = tags.child(
                        div().font(crate::theme::inter(gpui::FontWeight::SEMIBOLD)).text_color(tw::orange_400()).child(SharedString::from(format!("{} · {limit}", tr("voice.stats.diagnosis")))),
                    );
                }
                list = list.child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(8.0))
                        .rounded(px(12.0))
                        .border_1().border_color(Theme::border_subtle())
                        .bg(Theme::surface_inset())
                        .p(px(12.0))
                        .text_size(px(12.0))
                        .line_height(px(16.0))
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .justify_between()
                                .font(crate::theme::inter(gpui::FontWeight::SEMIBOLD))
                                .text_color(Theme::text_primary())
                                .child(
                                    div()
                                        .flex()
                                        .items_center()
                                        .gap(px(6.0))
                                        .child(crate::ui::icon(
                                            if video.inbound { "icons/lucide-arrow-down.svg" } else { "icons/lucide-arrow-up.svg" },
                                            14.0,
                                            if video.inbound { tw::green_400() } else { gpui::rgb(0xfacc15) },
                                        ))
                                        .child(SharedString::from(format!("{} · {} fps", video.resolution, video.fps))),
                                )
                                .child(div().px(px(8.0)).py(px(3.0)).rounded_full().bg(Theme::accent_subtle()).text_color(Theme::accent_primary()).child(SharedString::from(fmt_kbps(video.kbps)))),
                        )
                        .child(tags),
                );
            }
            video_block = Some(
                div()
                    .child(div().mb(px(8.0)).child(heading(crate::i18n::tr("voice.stats.videoStreams").to_owned(), Theme::text_tertiary())))
                    .child(list),
            );
        }

        // `hints` of the web panel, in the same order and wording
        let mut hints: Vec<&'static str> = Vec::new();
        if known {
            if stats.rtt_ms.is_some_and(|rtt| rtt > 150) {
                hints.push(crate::i18n::tr("voice.stats.hintRtt"));
            }
            if worst_loss > 2.0 {
                hints.push(crate::i18n::tr("voice.stats.hintLoss"));
            }
            if stats.jitter_ms > 30.0 {
                hints.push(crate::i18n::tr("voice.stats.hintJitter"));
            }
            if stats.transport.starts_with("TCP") || stats.transport.contains("relay") {
                hints.push(crate::i18n::tr("voice.stats.hintRelay"));
            }
            if stats.videos.iter().any(|v| v.limitation.as_deref() == Some("bitrate")) {
                hints.push(crate::i18n::tr("voice.stats.hintVideoBudget"));
            }
            if stats.videos.iter().any(|v| v.limitation.as_deref() == Some("bandwidth")) {
                hints.push(crate::i18n::tr("voice.stats.hintNetworkRate"));
            }
            if stats.videos.iter().any(|v| v.limitation.as_deref() == Some("cpu")) {
                hints.push(crate::i18n::tr("voice.stats.hintCpu"));
            }
            if stats.videos.iter().any(|v| v.inbound && v.frames_dropped > 30) {
                hints.push(crate::i18n::tr("voice.stats.hintDecode"));
            }
        }
        let hint_block = (!hints.is_empty()).then(|| {
            let mut block = div()
                .flex()
                .flex_col()
                .gap(px(6.0))
                .rounded(px(12.0))
                .border_1()
                .border_color(alpha(tw::orange_400(), 0.2))
                .bg(alpha(Theme::status_warning(), 0.075))
                .p(px(12.0))
                .child(heading(crate::i18n::tr("voice.stats.diagnosis").to_owned(), Theme::status_warning()));
            for hint in hints {
                block = block.child(
                    div().text_size(px(12.0)).line_height(px(16.0)).text_color(Theme::text_secondary()).child(SharedString::from(format!("• {hint}"))),
                );
            }
            block
        });

        let max_height = (self.voice.panel.viewport.1 * 0.82).clamp(190.0, 690.0);
        let weak = cx.entity().downgrade();
        Some(
            crate::ui::popover(point(pill.right(), pill.bottom() + px(8.0)))
                .anchor(Corner::TopRight)
                .width(px(368.0_f32.min((self.voice.panel.viewport.0 - 24.0).max(280.0))))
                .bare()
                .priority(200)
                .on_dismiss(move |window, cx| {
                    // the pill itself toggles the panel: a press on it must not close and re-open it
                    if crate::ui::anchor::bounds("voice-room-stats").is_some_and(|b| b.contains(&window.mouse_position())) {
                        return;
                    }
                    let _ = weak.update(cx, |this, cx| {
                        this.voice.stats_open = false;
                        cx.notify();
                    });
                })
                .child(
                    div()
                        .id("voice-stats-scroll")
                        .w_full()
                        .max_h(px(max_height))
                        .overflow_y_scroll()
                        .rounded(px(16.0))
                        .border_1()
                        .border_color(Theme::border_subtle())
                        .bg(Theme::surface_overlay())
                        .shadow_2xl()
                        .p(px(16.0))
                        .flex()
                        .flex_col()
                        .gap(px(16.0))
                        .text_color(Theme::text_primary())
                        .child(header)
                        .children(video_block)
                        .child(cards)
                        .child(rows)
                        .children(hint_block)
                        .into_any_element(),
                )
                .into_any_element(),
        )
    }

    /// React soundboard catalog, permission-gated add/delete and local playback controls.
    pub(crate) fn voice_soundboard_panel(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let muted = self.voice.sound_muted;
        let volume = self.voice.sound_volume;
        let can_manage = self.can_manage_voice_sounds();
        let mut grid = div()
            .id("soundboard-grid")
            .flex()
            .flex_wrap()
            .gap(px(8.0))
            .max_h(px(240.0))
            .overflow_y_scroll();
        if self.voice.sounds.is_empty() && !self.voice.sounds_loaded {
            grid = grid.child(
                div()
                    .w_full()
                    .py(px(16.0))
                    .text_center()
                    .text_size(px(12.0))
                    .text_color(Theme::text_tertiary())
                    .child(tr("common.loading")),
            );
        }
        if self.voice.sound_load_error {
            grid = grid.child(crate::ui::Btn::new("soundboard-retry", tr("common.retry")).kind(crate::ui::BtnKind::Secondary)
                .on_click(cx.listener(|this, _, _, cx| this.load_voice_sounds(cx))));
        } else if self.voice.sounds_loaded && self.voice.sounds.is_empty() {
            grid = grid.child(div().w_full().py(px(24.0)).text_center().text_size(px(14.0)).text_color(Theme::text_secondary())
                .child(crate::i18n::tr(if can_manage { "soundboard.emptyManage" } else { "soundboard.empty" })));
        }
        for sound in self.voice.sounds.iter().filter(|sound| sound.available).cloned() {
            let id = sound.id.clone();
            let words = if sound.name.is_empty() { sound.emoji.clone() } else { sound.name.clone() };
            let delete_id = sound.id.clone();
            let deleting = self.voice.sound_deleting.contains(&sound.id);
            let image = (!sound.image_url.is_empty())
                .then(|| self.images.get(&sound.image_url, 28, cx))
                .flatten();
            let tile = match image {
                Some(image) => crate::media::picture(image, format!("sound-{}", sound.id))
                    .size(px(28.0))
                    .rounded(px(6.0))
                    .into_any_element(),
                None => div()
                    .text_size(px(20.0))
                    .child(SharedString::from(if sound.emoji.is_empty() {
                        "\u{1f50a}".to_owned()
                    } else {
                        sound.emoji.clone()
                    }))
                    .into_any_element(),
            };
            grid = grid.child(
                div()
                    .id(SharedString::from(format!("soundboard-{}", sound.id)))
                    .relative()
                    .w(px(84.0))
                    .h(px(64.0))
                    .flex()
                    .flex_col()
                    .items_center()
                    .justify_center()
                    .gap(px(4.0))
                    .rounded(px(8.0))
                    .bg(Theme::surface_inset())
                    .cursor_pointer()
                    .hover(|style| style.bg(Theme::accent_subtle()))
                    .child(tile)
                    .child(
                        div()
                            .max_w_full()
                            .truncate()
                            .text_size(px(11.0))
                            .text_color(Theme::text_secondary())
                            .child(SharedString::from(words)),
                    )
                    .when(can_manage && !deleting, |tile| tile.child(div().id(SharedString::from(format!("soundboard-delete-{}", sound.id)))
                        .absolute().right(px(-2.0)).top(px(-2.0)).size(px(20.0)).rounded_full().bg(Theme::danger())
                        .flex().items_center().justify_center().cursor_pointer()
                        .child(crate::ui::icon("icons/lucide-x.svg", 12.0, crate::theme::tw::white()))
                        .on_click(cx.listener(move |this, _, _, cx| { cx.stop_propagation(); this.voice_sound_delete(&delete_id, cx); }))))
                    .when(deleting, |tile| tile.opacity(0.4))
                    .on_click(cx.listener(move |this, _, _, cx| this.play_voice_sound(&id, cx))),
            );
        }
        let percent = (volume * 100.0).round();
        div()
            .flex()
            .flex_col()
            .gap(px(10.0))
            .rounded(px(12.0))
            .border_1()
            .border_color(Theme::border_subtle())
            .bg(Theme::surface_base())
            .p(px(12.0))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.0))
                    .child(
                        div()
                            .text_size(px(13.0))
                            .font(crate::theme::inter(gpui::FontWeight::SEMIBOLD))
                            .text_color(Theme::text_secondary())
                            .child(tr("fuel.perks.soundboard")),
                    )
                    .child(div().flex_1())
                    .when(can_manage, |header| header.child(crate::ui::Btn::new("soundboard-add", crate::i18n::tr("soundboard.add"))
                        .kind(crate::ui::BtnKind::Secondary).height(28.0).on_click(cx.listener(|this, _, _, cx| this.voice_sound_add(cx)))))
                    .child(
                        div()
                            .id("soundboard-mute")
                            .cursor_pointer()
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.voice.sound_muted = !this.voice.sound_muted;
                                if this.voice.sound_muted { super::soundboard::stop_all(); }
                                this.save_soundboard_preferences();
                                cx.notify();
                            }))
                            .child(crate::ui::icon(
                                if muted {
                                    "icons/solar-volume-cross-bold-duotone.svg"
                                } else {
                                    "icons/solar-volume-loud-bold-duotone.svg"
                                },
                                16.0,
                                if muted { Theme::danger() } else { Theme::text_secondary() },
                            )),
                    )
                    .child(
                        div()
                            .text_size(px(11.0))
                            .text_color(Theme::text_muted())
                            .child(SharedString::from(format!("{percent:.0}%"))),
                    ),
            )
            .child(grid)
            .child(
                crate::ui::Slider::new("soundboard-volume", volume * 100.0)
                    .range(0.0, 100.0)
                    .step(5.0)
                    .on_change(cx.listener(|this, value: &f32, _, cx| {
                        this.voice.sound_volume = (value / 100.0).clamp(0.0, 1.0);
                        this.save_soundboard_preferences();
                        cx.notify();
                    })),
            )
            .into_any_element()
    }
}


/// Same order as QualitySetting::SCREEN. Resolution names are language-independent.
pub(super) const SCREEN_PRESETS: [(&str, &str); 6] = [
    ("voice.quality.textDoc", "voice.quality.textDocDesc"),
    ("voice.quality.balanced", "voice.quality.balancedScreenDesc"),
    ("voice.quality.highQuality", "voice.quality.highScreenDesc"),
    ("voice.quality.gameMode", "voice.quality.gameModeDesc"),
    ("2K · QHD", "2560 × 1440 · 60 FPS"),
    ("4K · UHD", "3840 × 2160 · 60 FPS"),
];

/// `cameraQualityPresets`, in the order of `QualitySetting::CAMERA`.
pub(super) const CAMERA_PRESETS: [(&str, &str); 4] = [
    ("voice.quality.low", "voice.quality.lowDesc"),
    ("voice.quality.balanced", "voice.quality.balancedCameraDesc"),
    ("voice.quality.high", "voice.quality.highCameraDesc"),
    ("voice.quality.fullHd", "voice.quality.fullHdDesc"),
];

/// `calculateBitrate` of the screen-share dialog: a base rate per resolution, halved up to 15 fps, ×1.5 above 30.
pub(super) fn calculate_bitrate(resolution: i64, fps: i64) -> i64 {
    let gaming = super::QualitySetting::SCREEN[3];
    if resolution == i64::from(gaming.height) && fps == i64::from(gaming.fps) {
        return i64::from(gaming.bitrate);
    }
    let base = match resolution {
        480 => 1000,
        720 => 2500,
        1080 => 5000,
        1440 => 8000,
        2160 => 16000,
        _ => 3000,
    };
    let multiplier = if fps <= 15 { 0.5 } else if fps <= 30 { 1.0 } else { 1.5 };
    ((base as f64 * multiplier).round() as i64).min(20_000)
}

/// `formatBitrate` of `QualityPicker`.
fn format_bitrate(kbps: i64) -> String {
    if kbps >= 1000 {
        if kbps % 1000 == 0 { format!("{} Mbps", kbps / 1000) } else { format!("{:.1} Mbps", kbps as f64 / 1000.0) }
    } else {
        format!("{kbps} kbps")
    }
}

/// `QualityReadout`: the selected quality as a big resolution, the frame rate and a bandwidth bar.
fn quality_readout(resolution: String, fps: i64, kbps: i64, ceiling: i64) -> gpui::Div {
    let fill = ((kbps as f64 / ceiling.max(1) as f64) * 100.0).round().clamp(4.0, 100.0) as f32;
    div()
        .child(
            div()
                .flex()
                .items_baseline()
                .gap(px(8.0))
                .child(
                    div()
                        .text_size(px(32.0))
                        .line_height(px(32.0))
                        .font(crate::theme::tabular(crate::theme::inter(gpui::FontWeight::SEMIBOLD)))
                        .text_color(Theme::text_primary())
                        .child(SharedString::from(resolution)),
                )
                .child(
                    div()
                        .text_size(px(14.0))
                        .font(crate::theme::tabular(crate::theme::inter(gpui::FontWeight::NORMAL)))
                        .text_color(Theme::text_tertiary())
                        .child(SharedString::from(format!("{fps} FPS"))),
                ),
        )
        .child(
            div()
                .mt(px(12.0))
                .h(px(4.0))
                .rounded_full()
                .bg(Theme::surface_overlay())
                .overflow_hidden()
                .child(div().h_full().rounded_full().bg(Theme::accent_primary()).w(gpui::relative(fill / 100.0))),
        )
        .child(
            div()
                .mt(px(8.0))
                .flex()
                .gap(px(4.0))
                .text_size(px(12.0))
                .line_height(px(16.0))
                .text_color(Theme::text_muted())
                .child(crate::i18n::tr("voice.stats.estimatedBandwidth"))
                .child(div().font(crate::theme::tabular(crate::theme::inter(gpui::FontWeight::NORMAL))).text_color(Theme::text_secondary()).child(SharedString::from(format_bitrate(kbps)))),
        )
}

/// `PresetRow`: radio dot, title, then the detail (or the Nexus pill when the server policy locks the preset).
fn quality_row(
    id: String,
    label: String,
    detail: String,
    selected: bool,
    locked: bool,
) -> gpui::Stateful<gpui::Div> {
    div()
        .id(SharedString::from(id))
        .flex()
        .items_center()
        .gap(px(12.0))
        .px(px(12.0))
        .py(px(10.0))
        .rounded(px(8.0))
        .when(locked, |row| row.opacity(0.55))
        .when(selected && !locked, |row| row.cursor_pointer().bg(Theme::surface_overlay()))
        .when(!selected && !locked, |row| row.cursor_pointer().hover(|style| style.bg(alpha(Theme::surface_overlay(), 0.6))))
        .child(
            div()
                .size(px(16.0))
                .flex_none()
                .rounded_full()
                .border_1()
                .border_color(if selected { Theme::accent_primary() } else { Theme::border_strong() })
                .flex()
                .items_center()
                .justify_center()
                .when(selected, |dot| dot.child(div().size(px(8.0)).rounded_full().bg(Theme::accent_primary()))),
        )
        .child(
            div()
                .flex_1()
                .min_w_0()
                .truncate()
                .text_size(px(13.0))
                .font(crate::theme::inter(gpui::FontWeight::MEDIUM))
                .text_color(if selected { Theme::text_primary() } else { Theme::text_secondary() })
                .child(SharedString::from(label)),
        )
        .child(if locked {
            div()
                .flex()
                .items_center()
                .gap(px(4.0))
                .rounded_full()
                .bg(Theme::surface_overlay())
                .px(px(8.0))
                .py(px(2.0))
                .text_size(px(11.0))
                .font(crate::theme::inter(gpui::FontWeight::MEDIUM))
                .text_color(Theme::text_secondary())
                .child(crate::ui::icon("icons/solar-lock-keyhole-minimalistic-bold.svg", 12.0, Theme::text_secondary()))
                .child(crate::i18n::tr("header.nexus"))
                .into_any_element()
        } else {
            div()
                .text_size(px(12.0))
                .text_color(Theme::text_muted())
                .child(SharedString::from(detail))
                .into_any_element()
        })
}

/// `Segmented`: a labelled row of options; the ones above the server policy are dimmed with a lock.
fn segmented(
    id: &'static str,
    label: String,
    labels: &[&'static str],
    values: &[i64],
    selected: i64,
    cap: i64,
    cx: &mut Context<HomeView>,
    apply: impl Fn(&mut HomeView, i64) + 'static,
) -> gpui::Div {
    let apply: std::rc::Rc<dyn Fn(&mut HomeView, i64)> = std::rc::Rc::new(apply);
    let mut group = div().flex().gap(px(2.0)).rounded(px(12.0)).bg(alpha(Theme::surface_base(), 0.8)).p(px(4.0));
    for (index, value) in values.iter().copied().enumerate() {
        let locked = value > cap;
        let is_selected = value == selected;
        let apply = apply.clone();
        group = group.child(
            div()
                .id(SharedString::from(format!("{id}-{value}")))
                .flex_1()
                .py(px(8.0))
                .flex()
                .items_center()
                .justify_center()
                .gap(px(4.0))
                .rounded(px(8.0))
                .text_size(px(13.0))
                .font(crate::theme::inter(gpui::FontWeight::MEDIUM))
                .when(locked, |item| item.opacity(0.5).text_color(Theme::text_muted()))
                .when(!locked && is_selected, |item| item.bg(Theme::surface_overlay()).text_color(Theme::text_primary()))
                .when(!locked && !is_selected, |item| item.text_color(Theme::text_muted()).hover(|style| style.text_color(Theme::text_secondary())))
                .when(!locked, |item| item.cursor_pointer().on_click(cx.listener(move |this, _, _, cx| {
                    apply(this, value);
                    cx.notify();
                })))
                .when(locked, |item| item.child(crate::ui::icon("icons/solar-lock-keyhole-minimalistic-bold.svg", 12.0, Theme::text_muted())))
                .child(labels[index]),
        );
    }
    div()
        .child(
            div()
                .mb(px(8.0))
                .text_size(px(12.0))
                .font(crate::theme::inter(gpui::FontWeight::MEDIUM))
                .text_color(Theme::text_muted())
                .child(SharedString::from(label)),
        )
        .child(group)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_permission_modal_string_exists_in_the_catalog() {
        for kind in PermissionKind::ALL {
            for key in [kind.keys().0, kind.keys().1, kind.keys().2] {
                assert_ne!(crate::i18n::tr(key), key, "missing catalog key {key}");
            }
        }
        for key in [
            "voicePermission.continueAsListener",
            "voicePermission.retry",
            "voicePermission.ok",
            "blockedUserVoice.title",
            "blockedUserVoice.leave",
            "blockedUserVoice.continue",
            "voiceReconnect.title",
            "voiceReconnect.disconnect",
            "voiceReconnect.reconnect",
            "voice.cameraQuality.title",
            "voice.streamQuality.title",
            "voice.customSettings",
            "common.save",
            "fuel.perks.soundboard",
        ] {
            assert_ne!(crate::i18n::tr(key), key, "missing catalog key {key}");
        }
    }
}

/// Samples the stats popover keeps per graph (the web's `HISTORY`).
pub(crate) const STATS_HISTORY: usize = 40;

/// The sparkline data of the stats popover: one value per sample while it is open.
#[derive(Default, Clone)]
pub struct StatsHistory {
    pub seq: u64,
    pub rtt: Vec<f32>,
    pub loss: Vec<f32>,
    pub down: Vec<f32>,
    pub up: Vec<f32>,
}

impl StatsHistory {
    pub fn push(&mut self, stats: &engine::Stats) {
        fn add(list: &mut Vec<f32>, value: f32) {
            list.push(value);
            if list.len() > STATS_HISTORY {
                list.remove(0);
            }
        }
        self.seq = stats.seq;
        if let Some(rtt) = stats.rtt_ms {
            add(&mut self.rtt, rtt as f32);
        }
        add(&mut self.loss, stats.loss_pct);
        add(&mut self.down, stats.inbound_kbps);
        add(&mut self.up, stats.outbound_kbps);
    }
}

/// The popover's quality label and colour (the web's `qualityMeta`, literal Turkish there too).
fn stats_quality(quality: engine::Quality) -> (&'static str, gpui::Rgba, usize) {
    use engine::Quality;
    match quality {
        Quality::Excellent => ("Mükemmel", tw::green_400(), 4),
        Quality::Good => ("İyi", tw::lime_400(), 3),
        Quality::Poor => ("Zayıf", tw::orange_400(), 2),
        Quality::Lost => ("Kayıp", tw::red_500(), 1),
        Quality::Unknown => ("Ölçülüyor", alpha(tw::white(), 0.5), 0),
    }
}
