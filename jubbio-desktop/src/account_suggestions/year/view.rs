use super::*;

fn band() -> gpui::Div {
    div()
        .w_full()
        .min_w_0()
        .flex_none()
        .flex()
        .items_center()
        .when(crate::i18n::rtl(), |d| d.flex_row_reverse())
}

/// One line with CSS `letter-spacing`, which GPUI's text does not have.
fn tracked(text: SharedString, size: f32, weight: FontWeight, color: Rgba, em: f32, window: &mut Window) -> AnyElement {
    // Plain figures, as on the web's banner; `inter` asks for tabular ones.
    let features = gpui::FontFeatures(std::sync::Arc::new(vec![("kern".to_owned(), 1)]));
    let run = gpui::TextRun {
        len: text.len(),
        font: gpui::Font { features, ..inter(weight) },
        color: color.into(),
        background_color: None,
        underline: None,
        strikethrough: None,
    };
    let line = window.text_system().shape_line(text, px(size), &[run], None);
    let mut starts: Vec<usize> = line.runs.iter().flat_map(|run| run.glyphs.iter().map(|glyph| glyph.index)).collect();
    starts.sort_unstable();
    starts.dedup();
    let step = px(size * em);
    let width = line.width + step * starts.len() as f32;
    gpui::canvas(
        |_, _, _| (),
        move |bounds, _, window, _| {
            let baseline = (bounds.size.height - line.ascent - line.descent) / 2. + line.ascent;
            for run in &line.runs {
                for glyph in &run.glyphs {
                    let before = starts.binary_search(&glyph.index).unwrap_or(0) as f32;
                    let at = gpui::point(glyph.position.x + step * before, glyph.position.y + baseline);
                    let _ = window.paint_glyph(bounds.origin + at, run.font_id, glyph.id, px(size), color.into());
                }
            }
        },
    )
    .flex_none()
    .w(width)
    .h(px(size * 1.05))
    .into_any_element()
}

fn button(
    id: &'static str,
    label: &'static str,
    symbol: &'static str,
    ink: Rgba,
    w: f32,
    cx: &mut Context<HomeView>,
    click: impl Fn(&mut HomeView, &mut Window, &mut Context<HomeView>) + 'static,
) -> gpui::Stateful<gpui::Div> {
    div()
        .id(id)
        .debug_selector(move || id.into())
        .flex_none()
        .size(px((w * 0.095).max(24.)))
        .flex()
        .items_center()
        .justify_center()
        .rounded_full()
        .hover(move |s| s.bg(alpha(ink, 0.12)))
        .cursor_pointer()
        .on_click(cx.listener(move |this, _, window, cx| {
            cx.stop_propagation();
            click(this, window, cx);
            cx.notify();
        }))
        .child(icon(symbol, (w * 0.05).max(15.), ink))
        .simple_tooltip(format!("{id}-tip"), tr(label))
}

fn pill(
    id: &'static str,
    title: impl Into<SharedString>,
    bg: Rgba,
    ink: Rgba,
    w: f32,
    cx: &mut Context<HomeView>,
    click: impl Fn(&mut HomeView, &mut Window, &mut Context<HomeView>) + 'static,
) -> gpui::Stateful<gpui::Div> {
    div()
        .id(id)
        .debug_selector(move || id.into())
        .rounded_full()
        .flex()
        .items_center()
        .justify_center()
        .gap(px(7.))
        .px(px(w * 0.04))
        .py(px(w * 0.02))
        .max_w_full()
        .text_size(px((w * 0.033).max(10.)))
        .font(inter(FontWeight::BOLD))
        .text_color(ink)
        .bg(bg)
        .cursor_pointer()
        .hover(|s| s.opacity(0.85))
        .on_click(cx.listener(move |this, _, window, cx| {
            cx.stop_propagation();
            click(this, window, cx);
            cx.notify();
        }))
        .child(title.into())
}

impl HomeView {
    pub(crate) fn year_banner(&self, board_width: f32, window: &mut Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        let owner = self.account_owner();
        let id = self.display_me()?.id;
        let w = (board_width - if board_width > 576. { 40. } else { 24. }).max(1.);
        // The web's `cqw` is the board, not the banner.
        let c = board_width;
        let stacked = c <= 760.;
        let stamp_size = (c * 0.053).clamp(29., 64.);
        let title_size = (c * 0.022).clamp(17., 28.);
        let words = if stacked { stamp_size + 2. + title_size * 1.05 } else { stamp_size };
        let stamp = (c * 0.078).clamp(48., 86.);
        let h = (c * 0.10).clamp(78., 110.).max(words.max(stamp) + 24.);
        let trail = w * 0.57;
        let compact = c <= 520.;
        let rtl = crate::i18n::rtl();
        let green = rgb(0xc3ff4c);
        let dark = rgb(0x11150d);
        let night = rgb(0x0d0c16);
        let badge = div()
            .rounded_full()
            .flex_none()
            .flex()
            .items_center()
            .justify_center()
            .bg(green)
            .group_hover("year-watch", |s| s.bg(rgb(0xffffff)))
            .gap(px(9.))
            .text_size(px(14.))
            .text_color(dark)
            .font(inter(FontWeight::BOLD))
            .when(compact, |d| d.size(px(38.)))
            .line_height(px(15.4))
            .when(!compact, |d| d.px(px(20.)).py(px(14.)))
            .child(icon("icons/solar-play-bold.svg", 16., dark))
            .when(!compact, |d| d.child(tr("profileYear.watch")));
        let hover = self.home_dash.as_ref()?.year_hover;
        let clock = |length| {
            if crate::navigation::animations_enabled() {
                gpui::MotionClock::once(hover.since, length)
            } else {
                gpui::MotionClock::stopped(length)
            }
        };
        Some(
            band()
                .id("year-watch")
                .debug_selector(|| "year-watch".into())
                .relative()
                .overflow_hidden()
                .h(px(h))
                .mb(px(14.))
                .px(px((c * 0.024).clamp(14., 30.)))
                .gap(px((c * 0.016).clamp(10., 22.)))
                .rounded(px(16.))
                .border_1()
                .border_color(gpui::rgba(0xb49aff47))
                .bg(night)
                .group("year-watch")
                .cursor_pointer()
                .child(crate::dashboard::empty::banner_light().rounded(px(15.)))
                .child(
                    // The fade belongs to the box; only the rings in it turn.
                    gpui::paint_fade(
                        div()
                            .absolute()
                            .size(px(trail))
                            .top(px((h - trail) / 2.))
                            .map(|d| {
                                let start = px(w * if compact { 0.52 } else if stacked { 0.33 } else { 0.42 });
                                if rtl { d.right(start) } else { d.left(start) }
                            })
                            .opacity(if compact { 0.74 } else if stacked { 0.85 } else { 1. })
                            .child(
                                gpui::paint_motion(
                                    gpui::img(art::banner_art(id as u32, true))
                                        .absolute()
                                        .left(px(trail * (1. - poster::CALM_ROOM) / 2.))
                                        .top(px(trail * (1. - poster::CALM_ROOM) / 2.))
                                        .size(px(trail * poster::CALM_ROOM)),
                                    clock(1.1),
                                    move |t| gpui::Pose::default().rotate(14. + 30. * motion::contours(hover, t)),
                                )
                                .reach(0.25),
                            ),
                        true,
                        [0., 0.33, 0.7, 1.],
                    ),
                )
                .when(w >= 260., |d| {
                    d.child(div().relative().flex_none().size(px(stamp)).child(
                        // The picture includes the room its tilt needs.
                        gpui::paint_motion(
                            gpui::img(art::stamp())
                                .absolute()
                                .left(px(stamp * -0.125))
                                .top(px(stamp * -0.125))
                                .size(px(stamp * 1.25)),
                            clock(0.5),
                            move |t| {
                                let k = motion::stamp(hover, t);
                                gpui::Pose::default().rotate(20. * k).scale(1. + 0.08 * k, 1. + 0.08 * k)
                            },
                        )
                        .reach(0.2),
                    ))
                })
                .child(
                    div()
                        .min_w_0()
                        .flex_1()
                        .flex()
                        .gap(px(if stacked { 2. } else { title_size * 0.75 }))
                        .when(stacked, |d| d.flex_col().when(rtl, |d| d.items_end()))
                        .when(!stacked, |d| d.items_center().when(rtl, |d| d.flex_row_reverse()))
                        .child(
                            div()
                                .text_color(green)
                                .text_size(px(stamp_size))
                                .line_height(px(stamp_size))
                                .font(inter(FontWeight::BLACK))
                                .child(tracked(YEAR.to_string().into(), stamp_size, FontWeight::BLACK, green, -0.037, window)),
                        )
                        .child(
                            div()
                                .min_w_0()
                                .truncate()
                                .text_color(rgb(0xfffdf8))
                                .text_size(px(title_size))
                                .map(|d| {
                                    let line = title_size * if stacked { 1.05 } else { 1.12 };
                                    // Arabic dots reach below the line, where `truncate` would cut them.
                                    let room = if rtl { title_size * 0.3 } else { 0. };
                                    d.line_height(px(line + room * 2.)).my(px(-room))
                                })
                                .font(inter(FontWeight::BOLD))
                                .map(|d| {
                                    let title = tr("profileYear.title");
                                    // Joined scripts and tight widths keep the plain line.
                                    // The web's 750 weight is a little wider than bold; the spacing makes up for it.
                                    if rtl || compact {
                                        d.child(title)
                                    } else {
                                        let ink = rgb(0xfffdf8);
                                        d.child(tracked(title, title_size, FontWeight::BOLD, ink, -0.028, window))
                                    }
                                }),
                        ),
                )
                .child(badge)
                // The tooltip listens on the banner itself.
                .child(div().id("year-watch-over").absolute().inset_0().on_hover(cx.listener(
                    |this, over: &bool, _, cx| {
                        if let Some(board) = this.home_dash.as_mut() {
                            board.year_hover.turn(*over, Instant::now());
                            cx.notify();
                        }
                    },
                )))
                .simple_tooltip("year-watch-guide", tr("profileYear.guide"))
                .on_click(cx.listener(move |this, _, window, cx| {
                    if owner.is_some() && this.account_owner() == owner {
                        this.open_year_story(window, cx);
                    }
                }))
                .into_any_element(),
        )
    }

    pub(crate) fn year_dialog(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        let active = window.is_window_active();
        let viewport = window.viewport_size();
        let vw = f32::from(viewport.width);
        let vh = f32::from(viewport.height);
        let w = vw
            .min(vh * if vw >= 600. && vh >= 600. { 0.54 } else { 0.5625 })
            .min(510.)
            .max(1.);
        let h = (w * 16. / 9.).min(906.);
        let (name, avatar) = self.data().map(|d| {
            (
                d.me.display_name
                    .as_deref()
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .unwrap_or(&d.me.username)
                    .to_owned(),
                d.me.avatar_url.clone(),
            )
        })?;
        let Some(story) = self.current_year_mut() else {
            self.close_year_story(window, cx);
            return None;
        };
        let count = story.scenes.len();
        let focused = active && story.focus.contains_focused(window, cx);
        let now = Instant::now();
        let index = story.timeline.index;
        // A scene's time starts once it is on screen.
        let ready = story.scene().is_some_and(|scene| story.drawings(scene).is_some());
        let mut playing = story.timeline.tick(now, focused && ready, count);
        if story.timeline.index != index {
            story.info = false;
        }
        story.animate(now, focused);
        playing &= story.shown.is_some();
        // The progress and the drawings move on their own. The next render is due with the next scene.
        let left = story.timeline.played().1;
        story.wake = playing.then(|| {
            cx.spawn(async move |this, cx| {
                cx.background_executor().timer(left).await;
                let _ = this.update(cx, |_, cx| cx.notify());
            })
        });
        let scene = story.scene();
        let picture = scene
            .filter(|s| frame::has_portrait(*s))
            .and_then(|_| self.images.get_playing(avatar.as_deref()?, 256, false, cx));
        let scale = w * window.scale_factor() / 100.;
        self.prepare_year_art(&name, picture.as_ref(), h / w * 100., scale, cx);
        let story = self.current_year_mut()?;
        let tones = frame::tones(scene.unwrap_or(Scene::Cover));
        let (paper, ink, pop) = (rgb(tones.paper), rgb(tones.ink), rgb(tones.pop));
        let light = scene.and_then(|s| story.drawings(s)).map(|art| art.light.clone());
        let rtl = crate::i18n::rtl();
        let index = story.timeline.index;
        let last = scene == Some(Scene::Final);
        let progress = gpui::MotionClock {
            at: story.timeline.played().0.as_secs_f32(),
            taken: now,
            running: playing,
            length: Some(Timeline::LENGTH),
        };
        let since = |at: Instant, length: f32| {
            (story.animate && now.saturating_duration_since(at).as_secs_f32() < length)
                .then(|| gpui::MotionClock::once(at, length))
        };
        let opening = since(story.opened, 0.2);
        // `transition: background-color .3s`, as the old paper fading over the new one.
        let old_paper = story
            .shown
            .and_then(|(_, at)| since(at, 0.3))
            .zip(story.paper)
            .map(|(clock, paper)| (clock, rgb(paper)));
        let leaving = |t: f32| gpui::Pose::default().opacity(1. - motion::ease(motion::EASE, (t / 0.3).min(1.)));
        let paused = story.timeline.paused;
        let mut progress_bar = band().gap(px(w * 0.01)).mb(px(w * 0.026)).h(px((w * 0.007).max(2.)));
        for n in 0..count {
            let current = n == index && !last;
            let fill = || div().rounded_full().size_full().bg(ink);
            progress_bar = progress_bar.child(
                div()
                    .flex_1()
                    .h_full()
                    .rounded_full()
                    .bg(alpha(ink, 0.24))
                    .when(n < index || last, |d| d.child(fill()))
                    .when(current, |d| {
                        d.child(
                            gpui::paint_motion(fill(), progress, |t| {
                                gpui::Pose::default().scale((t / Timeline::LENGTH).clamp(0., 1.), 1.)
                            })
                            .origin(if rtl { 1. } else { 0. }, 0.5),
                        )
                    }),
            );
        }
        let head = band()
            .gap(px(6.))
            .child(
                div()
                    .text_size(px(w * 0.05))
                    .font(inter(FontWeight::EXTRA_BOLD))
                    .child("Jubbio"),
            )
            .child(icon("icons/solar-stars-bold-duotone.svg", w * 0.056, pop))
            .child(
                div()
                    .flex_1()
                    .font(inter(FontWeight::SEMIBOLD))
                    .text_size(px((w * 0.028).max(10.)))
                    .opacity(0.8)
                    .when(rtl, |d| d.text_right())
                    .child(YEAR.to_string()),
            )
            .when(scene.is_some() && !last, |d| {
                d.child(button(
                    "year-pause",
                    if paused {
                        "dashboard.focus.resume"
                    } else {
                        "dashboard.focus.pause"
                    },
                    if paused {
                        "icons/solar-play-bold.svg"
                    } else {
                        "icons/solar-pause-bold-duotone.svg"
                    },
                    ink,
                    w,
                    cx,
                    |this, _, _| {
                        if let Some(story) = this.current_year_mut() {
                            story.timeline.pause(Instant::now());
                        }
                    },
                ))
            })
            .child(button(
                "year-close",
                "common.close",
                "icons/lucide-x.svg",
                ink,
                w,
                cx,
                Self::close_year_story,
            ));
        let mut card = div()
            .id("year-story")
            .debug_selector(|| "year-story".into())
            .w(px(w))
            .h(px(h))
            .relative()
            .overflow_hidden()
            .when(vw > 540., |d| d.rounded(px(22.)))
            .bg(paper)
            .text_color(ink)
            .font(inter(FontWeight::MEDIUM))
            .text_size(px((w * 0.04).max(11.)))
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .when_some(old_paper, |d, (clock, paper)| {
                d.child(gpui::paint_motion(
                    div().absolute().inset_0().when(vw > 540., |d| d.rounded(px(22.))).bg(paper),
                    clock,
                    leaving,
                ))
            })
            .when_some(light.clone(), |d, light| {
                d.child(
                    gpui::img(light)
                        .absolute()
                        .top_0()
                        .left_0()
                        .size_full()
                        .when(vw > 540., |d| d.rounded(px(22.)))
                        .object_fit(gpui::ObjectFit::Fill),
                )
            });
        let inset = px(w * 0.048);
        let head = div()
            .absolute()
            .top(px(w * 0.038))
            .left(inset)
            .right(inset)
            .when(scene.is_some(), |d| d.child(progress_bar))
            .child(head);
        // The artwork runs up behind the header and fades there.
        let veil = |paper: Rgba, from: f32, height: f32, top: f32, bottom: f32| {
            div()
                .absolute()
                .left_0()
                .w_full()
                .top(px(w * from))
                .h(px(w * height))
                .bg(gpui::linear_gradient(
                    180.,
                    gpui::linear_color_stop(alpha(paper, top), 0.),
                    gpui::linear_color_stop(alpha(paper, bottom), 1.),
                ))
        };

        if let (Some(data), Some(scene)) = (story.result, scene) {
            let center = vw * 0.5;
            let frame = story.shown.map(|_| {
                let layer = |layer| {
                    frame::render(story, scene, data, w, name.clone(), picture.clone(), px(center), layer)
                };
                let round = move |d: gpui::Div| d.when(vw > 540., |d| d.rounded(px(22.)));
                // The card's ground once more, as large as the card.
                let cover = frame::cover(story, scene).map(|(clock, pose)| {
                    let ground = div()
                        .absolute()
                        .left_0()
                        .top(px(w * -0.18))
                        .w(px(w))
                        .h(px(h))
                        .child(round(div().absolute().inset_0()).bg(paper))
                        .when_some(old_paper, |d, (clock, paper)| {
                            d.child(gpui::paint_motion(round(div().absolute().inset_0()).bg(paper), clock, leaving))
                        })
                        .when_some(light, |d, light| {
                            d.child(
                                gpui::img(light)
                                    .absolute()
                                    .top_0()
                                    .left_0()
                                    .size_full()
                                    .when(vw > 540., |d| d.rounded(px(22.)))
                                    .object_fit(gpui::ObjectFit::Fill),
                            )
                        });
                    gpui::paint_motion(ground, clock, pose)
                });
                div()
                    .size_full()
                    .when(frame::art_part(scene).is_some(), |d| {
                        d.child(div().absolute().inset_0().child(layer(frame::Layer::Art))).children(cover)
                    })
                    .child(div().absolute().inset_0().child(layer(frame::Layer::Words)))
            });
            let stage = div()
                .id("year-stage")
                .debug_selector(move || format!("year-scene-{scene:?}"))
                .absolute()
                .left_0()
                .w_full()
                .top(px(w * 0.18))
                .bottom(px(w * if data.partial() { 0.26 } else { 0.21 }))
                .cursor_pointer()
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|this, e: &gpui::MouseDownEvent, _, cx| {
                        if let Some(story) = this.current_year_mut() {
                            story.timeline.press(e.position.x.into(), Instant::now());
                            cx.notify();
                        }
                    }),
                )
                .on_mouse_up(
                    MouseButton::Left,
                    cx.listener(move |this, e: &gpui::MouseUpEvent, _, cx| {
                        this.release_story(e.position.x.into(), center, false, cx);
                    }),
                )
                .on_mouse_up_out(
                    MouseButton::Left,
                    cx.listener(move |this, e: &gpui::MouseUpEvent, _, cx| {
                        this.release_story(e.position.x.into(), center, true, cx);
                    }),
                )
                .children(frame);
            card = card
                .child(stage)
                .child(veil(paper, 0., 0.1311, 1., 0.76).when(vw > 540., |d| d.rounded_t(px(22.))))
                .child(veil(paper, 0.1311, 0.0989, 0.76, 0.))
                .when_some(old_paper, |d, (clock, paper)| {
                    d.child(gpui::paint_motion(
                        veil(paper, 0., 0.1311, 1., 0.76).when(vw > 540., |d| d.rounded_t(px(22.))),
                        clock,
                        leaving,
                    ))
                    .child(gpui::paint_motion(veil(paper, 0.1311, 0.0989, 0.76, 0.), clock, leaving))
                });
            let mut footer = div()
                .absolute()
                .bottom(px(w * 0.042))
                .left(inset)
                .right(inset)
                .flex()
                .flex_col()
                .items_center();
            if data.partial() {
                footer = footer.child(
                    pill(
                        "year-partial",
                        format!("{} · {}", tr("profileYear.partial"), tr("common.retry")),
                        alpha(ink, 0.08),
                        ink,
                        w,
                        cx,
                        Self::open_year_story,
                    )
                    .mb(px(4.)),
                );
            }
            let prev_icon = "icons/lucide-arrow-left.svg";
            let next_icon = "icons/lucide-arrow-right.svg";
            let mut controls = band().justify_between().child(
                button(
                    "year-prev",
                    "common.previous",
                    if rtl { next_icon } else { prev_icon },
                    ink,
                    w,
                    cx,
                    |this, _, _| {
                        if let Some(story) = this.current_year_mut() {
                            story.step(-1);
                        }
                    },
                )
                .border_1()
                .border_color(alpha(ink, 0.25))
                .when(index == 0, |d| d.opacity(0.28).cursor_default()),
            );
            if last {
                controls = controls
                    .child(
                        pill(
                            "year-replay",
                            tr("profile.effects.replay"),
                            pop,
                            paper,
                            w,
                            cx,
                            |this, _, _| {
                                if let Some(story) = this.current_year_mut() {
                                    story.timeline = Timeline::new(story.animate);
                                    story.shown = None;
                                    story.paper = Some(frame::tones(Scene::Final).paper);
                                    story.info = false;
                                }
                            },
                        )
                        // The icon leads the text.
                        .when(!rtl, |d| d.flex_row_reverse())
                        .px(px(w * 0.06))
                        .text_size(px((w * 0.037).max(10.)))
                        .child(icon("icons/solar-restart-bold-duotone.svg", 19., paper)),
                    )
                    .child(
                        button(
                            "year-info",
                            "profileYear.guide",
                            "icons/lucide-info.svg",
                            ink,
                            w,
                            cx,
                            |this, _, _| {
                                if let Some(story) = this.current_year_mut() {
                                    story.info = !story.info;
                                }
                            },
                        )
                        .border_1()
                        .border_color(alpha(ink, 0.25)),
                    );
            } else {
                controls = controls
                    .child(
                        div()
                            .text_size(px((w * 0.03).max(10.)))
                            .font(inter(FontWeight::SEMIBOLD))
                            .child(format!("{:02}   /   {count:02}", index + 1)),
                    )
                    .child(
                        button(
                            "year-next",
                            "common.next",
                            if rtl { prev_icon } else { next_icon },
                            ink,
                            w,
                            cx,
                            |this, _, _| {
                                if let Some(story) = this.current_year_mut() {
                                    story.step(1);
                                }
                            },
                        )
                        .border_1()
                        .border_color(alpha(ink, 0.25)),
                    );
            }
            card = card.child(footer.child(controls)).child(head);
            if last && story.info {
                card = card.child(
                    div()
                        .debug_selector(|| "year-guide".into())
                        .absolute()
                        .bottom(px(w * 0.16))
                        .left(px(w * 0.04))
                        .w(px(w * 0.92))
                        .rounded(px(14.))
                        .p(px(14.))
                        .bg(rgb(0x28233b))
                        .text_size(px((w * 0.035).max(11.)))
                        .line_height(px((w * 0.05).max(16.)))
                        .text_color(ink)
                        .whitespace_normal()
                        .child(tr("profileYear.guide")),
                );
            }
        } else {
            let failed = story.result.is_some();
            let star = icon("icons/solar-stars-bold-duotone.svg", w * 0.22, rgb(0xbcff38));
            let star = if story.animate && !failed {
                let turn = gpui::PaintAnimation::Spin(Duration::from_secs(6));
                gpui::paint_animation("year-loading-turn", star, turn).into_any_element()
            } else {
                star.into_any_element()
            };
            card = card.child(
                div()
                    .absolute()
                    .inset_0()
                    .debug_selector(move || {
                        if failed {
                            "year-failed".into()
                        } else {
                            "year-loading".into()
                        }
                    })
                    .flex()
                    .flex_col()
                    .items_center()
                    .justify_center()
                    .gap(px(w * 0.05))
                    .p(px(w * 0.08))
                    .text_center()
                    .when(!failed, |d| d.child(star))
                    .child(tr(if failed { "profileShare.error" } else { "common.loading" }))
                    .when(failed, |d| {
                        d.child(pill(
                            "year-retry",
                            tr("common.retry"),
                            pop,
                            paper,
                            w,
                            cx,
                            Self::open_year_story,
                        ))
                    }),
            )
            .child(head);
        }
        jubbio_ui::focus::register_trap(&story.focus);
        Some(
            gpui::deferred(
                div()
                    .id("year-layer")
                    .absolute()
                    .inset_0()
                    .size_full()
                    .occlude()
                    .flex()
                    .items_center()
                    .justify_center()
                    .child({
                        let shade = div().absolute().inset_0().bg(gpui::rgba(0x000000d9));
                        match opening {
                            Some(clock) => gpui::paint_motion(shade, clock, |t| motion::reveal(t, 0., 0.2, false))
                                .into_any_element(),
                            None => shade.into_any_element(),
                        }
                    })
                    .track_focus(&story.focus)
                    .on_key_down(cx.listener(Self::year_key))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|this, _, window, cx| {
                            cx.stop_propagation();
                            this.close_year_story(window, cx);
                        }),
                    )
                    .child(match opening {
                        Some(clock) => gpui::paint_motion(card, clock, motion::open).into_any_element(),
                        None => card.into_any_element(),
                    }),
            )
            .with_priority(220)
            .into_any_element(),
        )
    }

    /// Draws the current scene and the one after it on a background thread. A scene is drawn again
    /// once the account's picture has arrived.
    fn prepare_year_art(
        &mut self,
        name: &str,
        picture: Option<&Arc<gpui::RenderImage>>,
        height: f32,
        scale: f32,
        cx: &mut Context<Self>,
    ) {
        let Some(story) = self.current_year_mut() else { return };
        let (Some(data), request) = (story.result, story.request) else { return };
        let ahead: Vec<Scene> = story.scenes.iter().skip(story.timeline.index).take(2).copied().collect();
        let mut orders = Vec::new();
        for scene in ahead {
            let pictured = picture.is_some() && frame::has_portrait(scene);
            let known = |s: Scene, p: bool| s == scene && p == pictured;
            if story.art.iter().any(|(s, p, _)| known(*s, *p)) || story.drawing.iter().any(|(s, p)| known(*s, *p)) {
                continue;
            }
            story.drawing.push((scene, pictured));
            let portrait = picture.filter(|_| pictured).and_then(|image| {
                let size = image.size(0);
                Some(poster::Portrait {
                    width: size.width.into(),
                    height: size.height.into(),
                    pixels: image.as_bytes(0)?.to_vec(),
                })
            });
            orders.push((
                pictured,
                art::Order {
                    scene,
                    seed: story.seed,
                    months: data.calendar.map(|c| c.monthly).unwrap_or_default(),
                    words: frame::words(data, name),
                    portrait,
                    height,
                    signature: frame::signature(&data),
                    scale,
                },
            ));
        }
        for (pictured, order) in orders {
            let scene = order.scene;
            let work = cx.background_spawn(async move { Arc::new(art::draw(order)) });
            cx.spawn(async move |this, cx| {
                let art = work.await;
                let _ = this.update(cx, |this, cx| {
                    if let Some(story) = this.current_year_mut().filter(|story| story.request == request) {
                        story.drawing.retain(|key| *key != (scene, pictured));
                        story.art.push((scene, pictured, art));
                        cx.notify();
                    }
                });
            })
            .detach();
        }
    }

    fn release_story(&mut self, x: f32, center: f32, outside: bool, cx: &mut Context<Self>) {
        let Some(story) = self.current_year_mut() else { return };
        let step = story
            .timeline
            .release(x, center, Instant::now(), crate::i18n::rtl(), outside);
        if step != 0 {
            story.step(step);
        }
        cx.notify();
    }
}
