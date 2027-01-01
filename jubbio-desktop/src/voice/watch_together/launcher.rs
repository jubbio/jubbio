use super::*;
use crate::{
    i18n::tr,
    theme::Theme,
    ui::{icon, tooltip::SimpleTooltip, Btn, BtnKind},
    voice::apps::App,
};
use gpui::{div, img, px, relative, rgb, AnyElement, FontWeight, ObjectFit};

impl HomeView {
    pub(in crate::voice) fn watch_room_surface(&mut self, cx: &mut Context<Self>) -> Option<AnyElement> {
        if !self.voice_watch_available() || !self.watch_participating() {
            return None;
        }
        if self.voice.watch_together.input.is_none() {
            return self.watch_player(cx);
        }
        let form = self.watch_launcher(cx)?;
        Some(self.voice_app_surface(App::Seyir, true, form, cx))
    }

    fn watch_launcher(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let state = &self.voice.watch_together;
        let input = state.input.clone()?;
        let can_start = self.watch_can_start();
        let text = input.read(cx).text();
        let invalid = !text.trim().is_empty() && parse_youtube(text).is_none();
        let valid = !text.trim().is_empty() && !invalid;
        let sending = state.busy;
        let owner = state
            .current
            .as_ref()
            .and_then(|(s, _)| s.by_name.as_deref())
            .filter(|name| !name.is_empty())
            .unwrap_or(tr("watchTogether.someoneElse"));
        let managed = crate::i18n::format("watchTogether.managedBy", &[("name", owner)]);
        let (w, h) = self.app_area();
        let header = if h < 440. { 54. } else { 64. };
        let h = (h - 88.).max(1.);
        let wide = w > 780.;
        let compact = h <= 440.;
        let gap = if wide { (w * 0.08).clamp(36., 160.) } else { 28. };
        let column = ((w * 0.85 - gap) / 2.12).max(1.);
        let art_size = if wide {
            (column * 1.12).min(h * 0.62).min(540.)
        } else {
            (w * 0.43).min(h * 0.28).min(216.)
        };
        let show_art = wide || h >= 630.;
        let title_size = if compact {
            30.
        } else if wide {
            (w * 0.041).clamp(32., 52.)
        } else {
            (w * 0.075).clamp(29., 42.)
        };
        let disabled = state.wayland || !can_start || !valid;
        let hint = state.error.clone().unwrap_or_else(|| {
            tr(if state.wayland {
                "watchSources.wayland"
            } else if invalid {
                "watchSources.invalid"
            } else {
                "watchTogether.controls"
            })
            .to_string()
        });
        let label = tr(if state.current.is_some() {
            "watchTogether.changeVideo"
        } else {
            "watchTogether.startWatching"
        });
        let clear = input.clone();
        let field = div()
            .id("seyir-youtube")
            .debug_selector(|| "seyir-youtube".into())
            .w_full()
            .min_w_0()
            .h(px(48.))
            .flex_none()
            .flex()
            .items_center()
            .px(px(16.))
            .gap(px(12.))
            .rounded(px(12.))
            .border_1()
            .border_color(if invalid {
                Theme::danger()
            } else {
                Theme::border_strong()
            })
            .bg(Theme::surface_raised())
            .cursor_text()
            .hover(|s| s.border_color(Theme::text_secondary()))
            .child(
                div()
                    .relative()
                    .size(px(24.))
                    .flex_none()
                    .child(
                        div()
                            .absolute()
                            .left(px(6.))
                            .top(px(6.))
                            .size(px(12.))
                            .bg(rgb(0xffffff)),
                    )
                    .child(icon("icons/simple-youtube.svg", 24., rgb(0xff1824))),
            )
            .child(div().flex_1().min_w_0().child(input.clone()))
            .when(!text.is_empty() && !sending, |d| {
                d.child(
                    div()
                        .id("seyir-clear")
                        .size(px(24.))
                        .rounded_full()
                        .flex()
                        .items_center()
                        .justify_center()
                        .cursor_pointer()
                        .hover(|s| s.bg(Theme::surface_overlay()))
                        .child(icon("icons/lucide-x.svg", 16., Theme::text_tertiary()))
                        .simple_tooltip("seyir-clear-tip", tr("common.clear"))
                        .on_click(cx.listener(move |this, _, window, cx| {
                            this.voice.watch_together.error = None;
                            clear.update(cx, |field, cx| {
                                field.clear(cx);
                                field.focus(window);
                            });
                            cx.notify();
                        })),
                )
            })
            .on_mouse_down(gpui::MouseButton::Left, move |_, window, cx| {
                input.read(cx).focus(window)
            });
        let submit = Btn::new("watch-start", label)
            .icon("icons/solar-play-bold.svg")
            .height(48.)
            .disabled(disabled || sending)
            .loading(sending)
            .disabled_reason(if !can_start {
                managed
            } else {
                tr(if invalid {
                    "watchSources.invalid"
                } else {
                    "watchTogether.linkRequired"
                })
                .to_string()
            })
            .on_click(cx.listener(|this, _, _, cx| this.watch_start(cx)));
        let form = div()
            .w_full()
            .max_w(px(440.))
            .min_w_0()
            .flex()
            .flex_col()
            .gap(px(if compact {
                12.
            } else if wide {
                16.
            } else {
                14.
            }))
            .child(
                div()
                    .text_size(px(title_size))
                    .line_height(px(title_size * 1.10))
                    .font_weight(FontWeight::BOLD)
                    .text_color(Theme::text_primary())
                    .child(tr("watchTogether.prompt")),
            )
            .when(!can_start && !state.wayland, |d| {
                d.child(
                    div()
                        .text_size(px(14.))
                        .text_color(Theme::text_secondary())
                        .child(crate::i18n::format("watchTogether.busy", &[("name", owner)])),
                )
            })
            .when(can_start && !state.wayland, |d| d.child(field).child(submit))
            .when(can_start || state.wayland, |d| {
                d.child(
                    div()
                        .debug_selector(|| "seyir-hint".into())
                        .text_size(px(13.))
                        .line_height(px(19.))
                        .text_center()
                        .text_color(if invalid || state.error.is_some() {
                            Theme::danger()
                        } else {
                            Theme::text_secondary()
                        })
                        .child(hint),
                )
            })
            .when(
                state.current.as_ref().is_some_and(|(s, _)| s.can_control) && !state.wayland,
                |d| {
                    d.child(
                        Btn::new("watch-dialog-stop", tr("watchTogether.stopForAll"))
                            .kind(BtnKind::Secondary)
                            .icon("icons/solar-stop-bold-duotone.svg")
                            .disabled(sending)
                            .on_click(cx.listener(|this, _, _, cx| this.watch_control(Control::Stop, cx))),
                    )
                },
            );
        let art = show_art.then(|| {
            img(crate::account_suggestions::Year::launcher_contours())
                .size(px(art_size))
                .flex_none()
                .object_fit(ObjectFit::Contain)
        });
        let mut content = div()
            .w_full()
            .min_h(relative(1.))
            .flex_none()
            .flex()
            .items_center()
            .justify_center()
            .gap(px(gap))
            .pt(px((if compact { 68. } else { 76_f32.max(h * 0.05) }) - header))
            .pb(px(if compact {
                18.
            } else if wide {
                52_f32.max(h * 0.05)
            } else {
                32.
            }))
            .px(relative(if wide { 0.075 } else { 0.06 }));
        content = if wide {
            content
                .child(div().w(px(column)).flex().justify_center().child(form))
                .child(div().w(px(column * 1.12)).flex().justify_center().children(art))
        } else {
            content.flex_col().children(art).child(form)
        };
        Some(
            div()
                .id("seyir-launcher")
                .debug_selector(|| "seyir-launcher".into())
                .size_full()
                .flex()
                .flex_col()
                .overflow_y_scroll()
                .child(content)
                .into_any_element(),
        )
    }

    #[cfg(debug_assertions)]
    pub(in crate::voice) fn preview_seyir(&mut self, mode: &str, window: &mut gpui::Window, cx: &mut Context<Self>) {
        let state = &mut self.voice.watch_together;
        state.participating = true;
        state.expanded = !mode.contains("mini");
        if mode.contains("player") {
            state.current = Some((
                WatchSnapshot {
                    active: true,
                    video_id: Some("sample12345".into()),
                    by: Some("preview-0".into()),
                    by_name: Some("Deniz".into()),
                    nonce: Some(1),
                    playing: false,
                    pos: 97,
                    can_control: !mode.contains("viewer"),
                },
                Instant::now(),
            ));
            state.duration = 433;
            state.player = Some(crate::navigation::next_request_epoch());
        } else {
            self.watch_input(window, cx);
            if mode.contains("invalid") {
                if let Some(input) = &self.voice.watch_together.input {
                    input.update(cx, |input, cx| input.set_text("https://example.invalid/video", cx));
                }
            }
        }
    }
}
