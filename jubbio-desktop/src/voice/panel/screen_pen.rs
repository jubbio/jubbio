//! Input is captured only by the viewer's picture while the pen is active.
//! The local publisher's preview is paint-only, including in fullscreen.
use super::super::pen::{self, Command, Ink, Picture, Point};
use super::*;
use gpui::{point, Bounds, Pixels};
use std::{cell::Cell, rc::Rc};

pub(super) struct Gesture {
    track: String,
    points: Vec<Point>,
    flush: Option<gpui::Task<()>>,
}

fn position(bounds: &Cell<Option<Picture>>, p: gpui::Point<Pixels>) -> Option<Point> {
    bounds.get()?.point(p.x.into(), p.y.into())
}

fn paint(frame: Picture, ink: &Ink, window: &mut Window) {
    let weight = (frame.width.min(frame.height) / 210.).clamp(2., 8.);
    let clip = Bounds::new(
        point(px(frame.x), px(frame.y)),
        gpui::size(px(frame.width), px(frame.height)),
    );
    window.with_content_mask(Some(gpui::ContentMask { bounds: clip }), |window| {
        for (color, width) in [(0x151b22, weight + 2.), (0xb5ff30, weight)] {
            for chunk in ink.iter() {
                let opacity = chunk.opacity();
                if opacity <= 0. {
                    continue;
                }
                if opacity < 1. {
                    window.request_animation_frame();
                }
                let color = alpha(gpui::rgb(color), opacity);
                let mut path = gpui::PathBuilder::stroke(px(width));
                let radius = px(width / 2.);
                for (i, &p) in chunk.points.iter().enumerate() {
                    let (x, y) = frame.pixel(p);
                    let pos = point(px(x), px(y));
                    if i == 0 {
                        path.move_to(pos);
                    } else {
                        path.line_to(pos);
                    }
                    if i == 0 || i + 1 == chunk.points.len() {
                        let area = Bounds::new(
                            point(pos.x - radius, pos.y - radius),
                            gpui::size(px(width), px(width)),
                        );
                        window.paint_quad(gpui::fill(area, color).corner_radii(radius));
                    }
                }
                if chunk.points.len() > 1 {
                    if let Ok(path) = path.build() {
                        window.paint_path(path, color);
                    }
                }
            }
        }
    });
}

impl HomeView {
    pub(super) fn pen_command(&self, command: Command) {
        if let Some(engine) = &self.voice.engine {
            engine.send(engine::Command::Pen(command));
        }
    }

    fn pen_flush(&mut self, end: bool) {
        let Some(gesture) = &mut self.voice.panel.gesture else {
            return;
        };
        gesture.flush = None;
        let segment = if gesture.points.len() > 1 {
            let points = std::mem::take(&mut gesture.points);
            gesture.points.push(*points.last().unwrap());
            Some(Command::Draw {
                track: gesture.track.clone(),
                points,
            })
        } else {
            None
        };
        if end {
            self.voice.panel.gesture = None;
        }
        if let Some(segment) = segment {
            self.pen_command(segment);
        }
    }

    fn pen_move(&mut self, p: Option<Point>, cx: &mut Context<Self>) {
        let Some(gesture) = &mut self.voice.panel.gesture else {
            return;
        };
        if self.voice.snapshot.pen.active.as_ref() != Some(&gesture.track)
            || !self.voice.snapshot.pen.ready
        {
            self.voice.panel.gesture = None;
            return;
        }
        let Some(p) = p else {
            self.pen_flush(false);
            if let Some(g) = &mut self.voice.panel.gesture {
                g.points.clear();
            }
            return;
        };
        if gesture.points.last() == Some(&p) {
            return;
        }
        if gesture.points.len() == pen::MAX_POINTS {
            gesture.points[pen::MAX_POINTS - 1] = p;
        } else {
            gesture.points.push(p);
        }
        if gesture.flush.is_none() {
            gesture.flush = Some(cx.spawn(async move |this, cx| {
                cx.background_executor()
                    .timer(Duration::from_millis(42))
                    .await;
                let _ = this.update(cx, |this, _| this.pen_flush(false));
            }));
        }
    }

    pub(super) fn screen_pen_layer(
        &self,
        tile: &Tile,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let frame = tile.frame.as_ref()?;
        let view = &self.voice.snapshot.pen;
        let track = if tile.mine {
            if view.incoming.is_empty() {
                return None;
            }
            String::new()
        } else {
            if !self.has_nexus() || self.stores.blocked_users.contains_key(&tile.user_id) {
                return None;
            }
            let track = view.available.get(&tile.user_id)?;
            let video = self.voice.snapshot.videos.get(track)?;
            if !video.screen || video.identity != tile.user_id || !Arc::ptr_eq(frame, &video.image)
            {
                return None;
            }
            track.clone()
        };
        let active = !tile.mine && view.active.as_ref() == Some(&track);
        let ready = active && view.ready;
        let mut layer = div().absolute().inset_0();
        if tile.mine || active {
            let ink = if tile.mine {
                view.incoming.clone()
            } else {
                view.outgoing.clone()
            };
            let size = frame.size(0);
            let picture = Rc::new(Cell::new(None));
            let measure = picture.clone();
            layer = layer.child(
                gpui::canvas(
                    move |bounds, _, _| {
                        let frame = Picture::fit(
                            bounds.origin.x.into(),
                            bounds.origin.y.into(),
                            bounds.size.width.into(),
                            bounds.size.height.into(),
                            size.width.0 as f32,
                            size.height.0 as f32,
                        );
                        measure.set(frame);
                        frame
                    },
                    move |_, frame, window, _| {
                        if let Some(frame) = frame {
                            paint(frame, &ink, window);
                        }
                    },
                )
                .absolute()
                .inset_0(),
            );
            if active {
                let down = picture.clone();
                let up = picture.clone();
                let id = track.clone();
                layer = layer.child(
                    div()
                        .id(SharedString::from(format!("screen-ink-{id}")))
                        .absolute()
                        .inset_0()
                        .occlude()
                        .cursor(gpui::CursorStyle::Crosshair)
                        .on_mouse_down(MouseButton::Right, |_, _, cx| cx.stop_propagation())
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(move |this, e: &gpui::MouseDownEvent, _, cx| {
                                cx.stop_propagation();
                                if !ready {
                                    return;
                                }
                                let Some(p) = position(&down, e.position) else {
                                    return;
                                };
                                this.voice.panel.gesture = Some(Gesture {
                                    track: id.clone(),
                                    points: vec![p],
                                    flush: None,
                                });
                                this.pen_command(Command::Draw {
                                    track: id.clone(),
                                    points: vec![p],
                                });
                            }),
                        )
                        .on_mouse_move(cx.listener(move |this, e: &gpui::MouseMoveEvent, _, cx| {
                            cx.stop_propagation();
                            if e.pressed_button == Some(MouseButton::Left) {
                                this.pen_move(position(&picture, e.position), cx);
                            } else {
                                this.pen_flush(true);
                            }
                        }))
                        .on_mouse_up(
                            MouseButton::Left,
                            cx.listener(move |this, e: &gpui::MouseUpEvent, _, cx| {
                                cx.stop_propagation();
                                this.pen_move(position(&up, e.position), cx);
                                this.pen_flush(true);
                            }),
                        )
                        .on_mouse_up_out(
                            MouseButton::Left,
                            cx.listener(|this, _, _, _| this.pen_flush(true)),
                        )
                        .on_hover(cx.listener(|this, hovered: &bool, _, _| {
                            if !*hovered {
                                this.pen_flush(true);
                            }
                        }))
                        .on_click(|_, _, cx| cx.stop_propagation()),
                );
            }
        }
        if !tile.mine {
            let user = tile.user_id.clone();
            let title = tr(if active {
                "screenPen.stop"
            } else {
                "screenPen.start"
            });
            let icon_path = if active {
                "icons/lucide-x.svg"
            } else {
                crate::ui::action_icons::EDIT
            };
            layer = layer.child(
                div()
                    .id(SharedString::from(format!("screen-pen-{track}")))
                    .absolute()
                    .right(px(12.))
                    .top(gpui::relative(0.5))
                    .mt(px(-18.))
                    .size(px(36.))
                    .rounded_full()
                    .occlude()
                    .flex()
                    .items_center()
                    .justify_center()
                    .cursor_pointer()
                    .bg(if ready {
                        gpui::rgb(0xb5ff30)
                    } else {
                        alpha(tw::black(), 0.74)
                    })
                    .border_1()
                    .border_color(alpha(tw::white(), 0.25))
                    .child(icon(
                        icon_path,
                        18.,
                        if ready { tw::black() } else { tw::white() },
                    ))
                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .on_click(cx.listener(move |this, _, _, cx| {
                        cx.stop_propagation();
                        this.voice.panel.gesture = None;
                        if active {
                            this.pen_command(Command::Stop);
                        } else if this.has_nexus() {
                            this.pen_command(Command::Begin {
                                publisher: user.clone(),
                                track: track.clone(),
                            });
                        }
                    }))
                    .simple_tooltip(
                        SharedString::from(format!("screen-pen-tip-{}", tile.key)),
                        title,
                    ),
            );
        }
        Some(layer.into_any_element())
    }
}
