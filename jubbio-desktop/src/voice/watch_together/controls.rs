use super::*;
use crate::{
    i18n::tr,
    theme::{alpha, tw, Theme},
    ui::{icon, tooltip::SimpleTooltip},
    user_settings_voice::{accent_slider, SliderLook},
    voice::apps::App,
};
use gpui::{div, px, relative, AnyElement, FontWeight, MouseButton, Transformation};

fn pill() -> gpui::Div {
    div()
        .h(px(40.))
        .flex()
        .items_center()
        .p(px(3.))
        .rounded_full()
        .border_1()
        .border_color(Theme::border_subtle())
        .bg(Theme::surface_raised())
}

fn button(id: &'static str, glyph: &'static str, label: &'static str, active: bool) -> gpui::Stateful<gpui::Div> {
    let toggle = id == "watch-toggle";
    let danger = id == "watch-stop";
    let close = id == "watch-hide";
    let size = match id {
        "watch-toggle" | "watch-expand" => 16.,
        "watch-change" | "watch-stop" | "watch-project" => 18.,
        _ => 20.,
    };
    let ink = if toggle {
        Theme::text_on_accent()
    } else if danger {
        Theme::danger()
    } else if active {
        Theme::accent_primary_text()
    } else {
        Theme::text_secondary()
    };
    div()
        .id(id)
        .debug_selector(|| id.into())
        .flex_none()
        .size(px(if close { 40. } else { 32. }))
        .rounded_full()
        .cursor_pointer()
        .flex()
        .items_center()
        .justify_center()
        .when(close, |d| {
            d.border_1()
                .border_color(Theme::border_subtle())
                .bg(Theme::surface_raised())
        })
        .when(active, |d| d.bg(Theme::accent_subtle()))
        .when(toggle, |d| d.bg(Theme::accent_primary()))
        .hover(move |s| {
            s.bg(if toggle {
                Theme::accent_primary_hover()
            } else if danger {
                alpha(Theme::danger(), 0.16)
            } else {
                Theme::surface_overlay()
            })
        })
        .child(icon(glyph, size, ink).when(id == "watch-back", |i| {
            i.with_transformation(Transformation::scale(gpui::size(-1., 1.)))
        }))
        .simple_tooltip(format!("{id}-tip"), label)
}

impl HomeView {
    fn watch_timeline(
        &self,
        session: &WatchSnapshot,
        width: f32,
        manager: String,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let state = &self.voice.watch_together;
        let duration = state.duration;
        let now = state.position();
        let displayed = state
            .scrub
            .filter(|_| session.can_control && duration > 0)
            .unwrap_or(now);
        let narrow = width < 400.;
        let mut line = pill()
            .min_w_0()
            .gap(px(if narrow { 4. } else { 8. }))
            .when(width >= 740., |d| d.flex_1().max_w(px(640.)))
            .when(width < 740., |d| d.w_full());
        if session.can_control {
            let jump = |id, label, delta| {
                button(id, "icons/solar-rewind-forward-bold-duotone.svg", label, false)
                    .on_click(cx.listener(move |this, _, _, cx| this.watch_control(Control::Jump(delta), cx)))
            };
            let play = button(
                "watch-toggle",
                if session.playing {
                    "icons/solar-pause-bold-duotone.svg"
                } else {
                    "icons/solar-play-bold.svg"
                },
                tr(if session.playing {
                    "watchSources.pause"
                } else {
                    "watchTogether.play"
                }),
                false,
            )
            .on_click(cx.listener(|this, _, _, cx| this.watch_control(Control::Toggle, cx)));
            line = line.child(
                div()
                    .flex()
                    .flex_none()
                    .items_center()
                    .gap(px(if narrow { 1. } else { 4. }))
                    .child(jump("watch-back", tr("watchTogether.backTen"), -10))
                    .child(play)
                    .child(jump("watch-forward", tr("watchTogether.forwardTen"), 10)),
            );
        } else {
            line = line.child(
                div()
                    .id("watch-manager")
                    .ml(px(8.))
                    .min_w_0()
                    .max_w(relative(0.40))
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .text_size(px(12.))
                    .text_color(Theme::text_secondary())
                    .child(icon(
                        if session.playing {
                            "icons/solar-play-bold.svg"
                        } else {
                            "icons/solar-pause-bold-duotone.svg"
                        },
                        16.,
                        Theme::accent_primary_text(),
                    ))
                    .when(width > 508., |d| d.child(div().truncate().child(manager.clone())))
                    .simple_tooltip("watch-manager-tip", manager),
            );
        }
        let track = if session.can_control && duration > 0 {
            let look = SliderLook {
                height: 32.,
                track: 4.,
                track_color: alpha(Theme::text_primary(), 0.15),
                thumb: 12.,
                thumb_color: Theme::accent_primary(),
            };
            let slider = accent_slider(
                "watch-position",
                displayed as f32,
                (0., duration as f32),
                1.,
                look,
                cx.listener(|this, value: &f32, _, cx| {
                    this.voice.watch_together.scrub = Some(*value as i64);
                    cx.notify();
                }),
            );
            div()
                .id("watch-seek")
                .debug_selector(|| "watch-seek".into())
                .flex_1()
                .min_w_0()
                .h(px(32.))
                .flex()
                .items_center()
                .child(slider)
                .simple_tooltip("watch-seek-tip", tr("watchTogether.position"))
                .on_mouse_up(MouseButton::Left, cx.listener(|this, _, _, cx| this.commit_scrub(cx)))
                .on_mouse_up_out(MouseButton::Left, cx.listener(|this, _, _, cx| this.commit_scrub(cx)))
                .into_any_element()
        } else {
            let fraction = if duration > 0 {
                (displayed as f32 / duration as f32).clamp(0., 1.)
            } else {
                0.
            };
            div()
                .debug_selector(|| "watch-progress".into())
                .flex_1()
                .min_w_0()
                .h(px(4.))
                .rounded_full()
                .bg(alpha(Theme::text_primary(), 0.15))
                .child(
                    div()
                        .w(relative(fraction))
                        .h_full()
                        .rounded_full()
                        .bg(Theme::accent_primary()),
                )
                .into_any_element()
        };
        let cc = state.captions;
        line.child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .items_center()
                .gap(px(if narrow { 5. } else { 8. }))
                .font(crate::theme::tabular(crate::theme::inter(FontWeight::MEDIUM)))
                .text_size(px(if narrow { 11. } else { 12. }))
                .child(
                    div()
                        .flex_none()
                        .text_color(Theme::text_primary())
                        .child(playback::clock(displayed)),
                )
                .child(track)
                .when(width >= 324., |d| {
                    d.child(
                        div()
                            .flex_none()
                            .text_color(Theme::text_secondary())
                            .child(if duration > 0 {
                                playback::clock(duration)
                            } else {
                                "--:--".to_string()
                            }),
                    )
                }),
        )
        .child(
            button(
                "watch-cc",
                "icons/lucide-captions.svg",
                tr(if cc {
                    "watchTogether.captionsOff"
                } else {
                    "watchTogether.captionsOn"
                }),
                cc,
            )
            .on_click(cx.listener(|this, _, _, cx| {
                let watch = &mut this.voice.watch_together;
                watch.captions = !watch.captions;
                cx.notify();
            })),
        )
        .into_any_element()
    }

    fn commit_scrub(&mut self, cx: &mut Context<Self>) {
        if let Some(pos) = self.voice.watch_together.scrub.take() {
            self.watch_control(Control::Scrub(pos), cx);
            cx.notify();
        }
    }

    fn watch_actions(&self, session: &WatchSnapshot, width: f32, cx: &mut Context<Self>) -> AnyElement {
        let expanded = self.voice.watch_together.expanded;
        let mut group = pill();
        if session.can_control {
            group = group
                .child(
                    button(
                        "watch-change",
                        "icons/solar-clapperboard-play-bold-duotone.svg",
                        tr("watchTogether.changeVideo"),
                        false,
                    )
                    .when(width >= 1024., |d| {
                        d.w_auto()
                            .gap(px(6.))
                            .px(px(10.))
                            .text_size(px(13.))
                            .text_color(Theme::text_secondary())
                            .child(div().max_w(px(128.)).truncate().child(tr("watchTogether.changeVideo")))
                    })
                    .on_click(cx.listener(|this, _, window, cx| this.change_watch(window, cx))),
                )
                .child(
                    button(
                        "watch-stop",
                        "icons/solar-stop-bold-duotone.svg",
                        tr("watchTogether.stopForAll"),
                        false,
                    )
                    .on_click(cx.listener(|this, _, _, cx| this.watch_control(Control::Stop, cx))),
                )
                .child(div().mx(px(4.)).h(px(16.)).w(px(1.)).bg(Theme::border_strong()));
        }
        if self.watch_can_project() {
            let projected = self.watch_projected();
            group = group.child(
                button(
                    "watch-project",
                    if projected {
                        "icons/lucide-picture-in-picture-2.svg"
                    } else {
                        "icons/lucide-monitor-play.svg"
                    },
                    tr(if projected {
                        "watchTogether.toPanel"
                    } else {
                        "watchTogether.toScreen"
                    }),
                    projected,
                )
                .on_click(cx.listener(|this, _, _, cx| this.switch_watch_projection(cx))),
            );
        }
        if !self.watch_projected() {
            group = group.child(
                button(
                    "watch-expand",
                    if expanded {
                        "icons/lucide-minimize-2.svg"
                    } else {
                        "icons/lucide-maximize-2.svg"
                    },
                    tr(if expanded { "dm.shrink" } else { "dm.expand" }),
                    false,
                )
                .on_click(cx.listener(|this, _, _, cx| {
                    this.voice.watch_together.expanded = !this.voice.watch_together.expanded;
                    cx.notify();
                })),
            );
        }
        div()
            .flex()
            .flex_none()
            .gap(px(if width < 320. { 4. } else { 8. }))
            .items_center()
            .child(group)
            .child(
                button(
                    "watch-hide",
                    "icons/lucide-x.svg",
                    tr("watchTogether.closeForMe"),
                    false,
                )
                .on_click(cx.listener(|this, _, _, cx| this.leave_watch(cx))),
            )
            .into_any_element()
    }

    pub(super) fn watch_player(&mut self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let state = &self.voice.watch_together;
        let (session, _) = state.current.as_ref()?;
        let id = session.video_id.as_deref()?;
        let key = state.player?;
        let expanded = state.expanded;
        let manager = crate::i18n::format(
            "watchTogether.managedBy",
            &[(
                "name",
                session
                    .by_name
                    .as_deref()
                    .filter(|v| !v.is_empty())
                    .unwrap_or(tr("watchTogether.someoneElse")),
            )],
        );
        let (room_w, room_h) = self.app_area();
        let projected = self.watch_projected();
        let width = if projected {
            (room_w - 32.).clamp(1., 416.)
        } else if expanded {
            room_w
        } else {
            (room_w - 32.).clamp(1., 448.)
        };
        let small = width < 740.;
        let timeline = self.watch_timeline(session, width, manager.clone(), cx);
        let actions = self.watch_actions(session, width, cx);
        let preview = cfg!(debug_assertions) && self.voice.guild_id.as_deref() == Some("preview");
        let show_native = !projected
            && !preview
            && self.native_surface_clear()
            && self.voice.picker.is_none()
            && self.voice.blocked.is_none()
            && self.voice.quality.is_none()
            && self.voice.stream_stats.is_none();
        let desired = serde_json::json!({
            "id": id, "pos": state.position(), "playing": session.playing,
            "epoch": state.revision, "captions": state.captions,
            "controls": session.can_control, "error": tr("watchSources.failed"), "title": tr("watchTogether.title"),
        });
        if !preview {
            let mut slot = PLAYER.lock().unwrap_or_else(|lock| lock.into_inner());
            if let Some(view) = slot.as_mut().filter(|p| p.key == key) {
                view.desired = desired;
            } else {
                *slot = Some(Player {
                    key,
                    desired,
                    progress: None,
                });
            }
        }
        let people = self.voice_app_people(App::Seyir, true, width, Some(manager), cx);
        let mut controls = div()
            .debug_selector(|| "seyir-control-bar".into())
            .w_full()
            .min_w_0()
            .flex_none()
            .flex();
        controls = if small {
            controls
                .flex_col()
                .gap(px(8.))
                .p(px(8.))
                .child(
                    div()
                        .w_full()
                        .flex()
                        .items_center()
                        .justify_between()
                        .gap(px(4.))
                        .child(people)
                        .child(actions),
                )
                .child(timeline)
        } else {
            controls
                .gap(px(12.))
                .px(px(16.))
                .py(px(12.))
                .items_center()
                .justify_between()
                .child(people)
                .child(timeline)
                .child(actions)
        };
        if projected {
            return Some(
                div()
                    .id("watch-project-controls")
                    .absolute()
                    .top(px(48.))
                    .right(px(16.))
                    .w(px(width))
                    .rounded(px(16.))
                    .border_1()
                    .border_color(Theme::border_subtle())
                    .shadow_lg()
                    .bg(Theme::surface_base())
                    .occlude()
                    .child(jubbio_ui::occluder::rounded_probe(16.))
                    .child(controls)
                    .into_any_element(),
            );
        }
        let source = format!("chat-watch:{key}");
        let mut video = div()
            .relative()
            .min_h_0()
            .w_full()
            .bg(tw::black())
            .when(expanded, |d| d.flex_1())
            .when(!expanded, |d| {
                // Leave room for the 88 px dock, 64 px top inset, 104 px
                // two-row control bar and 16 px clearance below the player.
                d.h(px((width * 9. / 16.).min((room_h - 272.).max(0.))))
            });
        if show_native {
            video = video.child(
                gpui::canvas(
                    |_, _, _| (),
                    move |area, _, window, cx| {
                        crate::video::place_watch_media(window, cx, &source, area);
                    },
                )
                .absolute()
                .inset_0(),
            );
        }
        if preview {
            video = video.flex().items_center().justify_center().child(icon(
                "icons/simple-youtube.svg",
                68.,
                gpui::rgb(0xff1824),
            ));
        }
        Some(
            div()
                .id("watch-player")
                .debug_selector(|| "watch-player".into())
                .absolute()
                .flex()
                .flex_col()
                .overflow_hidden()
                .bg(Theme::surface_base())
                .occlude()
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .on_click(|_, _, cx| cx.stop_propagation())
                .when(expanded, |d| d.inset_0().pb(px(88.)))
                .when(!expanded, |d| {
                    d.right(px(16.))
                        .top(px(64.))
                        .w(px(width))
                        .max_h(px((room_h - 168.).max(104.)))
                        .rounded(px(16.))
                        .border_1()
                        .border_color(Theme::border_subtle())
                        .shadow_xl()
                })
                .child(crate::video::watch_media_overlay())
                .child(controls)
                .child(video)
                .into_any_element(),
        )
    }
}
