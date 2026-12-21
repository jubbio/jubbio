use super::*;
use gpui::{CursorStyle, DispatchPhase, MouseDownEvent, MouseMoveEvent, MouseUpEvent};

const HANDLE: &str = "voice-chat-resize";
const SURFACE: &str = "voice-chat-surface";

fn chat_width(requested: f32, viewport: f32) -> f32 {
    requested.max(DEFAULT_CHAT_WIDTH).min(viewport * 0.5)
}

impl HomeView {
    pub(crate) fn voice_chat_panel(&self, header: AnyElement, body: AnyElement, cx: &mut Context<Self>) -> AnyElement {
        let width = chat_width(self.voice.panel.chat_width.unwrap_or(DEFAULT_CHAT_WIDTH), self.viewport_w);
        let dragging = self.voice.panel.chat_drag.is_some();
        // Center the 12px handle on the shared left edge of the card and header.
        let handle = div()
            .id(HANDLE)
            .debug_selector(|| HANDLE.into())
            .group(HANDLE)
            .absolute()
            .left(px(6.0))
            .top(px(12.0))
            .bottom(px(12.0))
            .w(px(12.0))
            .flex()
            .items_center()
            .justify_center()
            .cursor(CursorStyle::ResizeLeftRight)
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, event: &MouseDownEvent, window, cx| {
                    cx.stop_propagation();
                    window.prevent_default();
                    if event.click_count == 2 {
                        this.voice.panel.chat_width = None;
                        this.voice.panel.chat_drag = None;
                    } else if let Some(bounds) = crate::ui::anchor::bounds(SURFACE) {
                        this.voice.panel.chat_drag = Some((f32::from(event.position.x), f32::from(bounds.size.width)));
                    }
                    cx.notify();
                }),
            )
            .child(
                div()
                    .absolute()
                    .left(px(5.0))
                    .w(px(2.0))
                    .h_full()
                    .rounded_full()
                    .when(dragging, |d| d.bg(Theme::accent_primary()))
                    .when(!dragging, |d| {
                        d.group_hover(HANDLE, |s| s.bg(Theme::interactive_active()))
                    }),
            )
            .child(
                div()
                    .w(px(12.0))
                    .h(px(20.0))
                    .rounded(px(3.0))
                    .border_1()
                    .border_color(Theme::border())
                    .bg(Theme::surface_overlay())
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(icon("icons/lucide-grip-vertical.svg", 10.0, Theme::text_secondary())),
            );

        super::floating_chat(header, body)
            .relative()
            .w(px(width))
            .max_w(gpui::relative(0.65))
            .child(crate::ui::anchor::surface_probe(SURFACE))
            .child(handle)
            .when(dragging, |panel| {
                // Capture across the video tiles, text input and buttons, even
                // when a fast drag leaves the 12px hit area between frames.
                let view = cx.weak_entity();
                panel.child(
                    gpui::canvas(
                        |_, _, _| (),
                        move |_, _, window, _| {
                            let moves = view.clone();
                            window.on_mouse_event(move |event: &MouseMoveEvent, phase, _, cx| {
                                if phase == DispatchPhase::Capture {
                                    let _ = moves.update(cx, |this, cx| {
                                        this.resize_voice_chat(f32::from(event.position.x), event.pressed_button, cx);
                                    });
                                }
                            });
                            window.on_mouse_event(move |event: &MouseUpEvent, phase, _, cx| {
                                if phase == DispatchPhase::Capture && event.button == MouseButton::Left {
                                    let _ = view.update(cx, |this, cx| {
                                        this.resize_voice_chat(f32::from(event.position.x), None, cx);
                                    });
                                }
                            });
                        },
                    )
                    .absolute()
                    .inset_0(),
                )
            })
            .into_any_element()
    }

    fn resize_voice_chat(&mut self, x: f32, button: Option<MouseButton>, cx: &mut Context<Self>) {
        let Some((start, width)) = self.voice.panel.chat_drag else {
            return;
        };
        self.voice.panel.chat_width = Some(chat_width(width + start - x, self.viewport_w));
        if button != Some(MouseButton::Left) {
            self.voice.panel.chat_drag = None;
        }
        cx.stop_propagation();
        cx.notify();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::{point, size, AppContext, Entity, Modifiers, TestAppContext, VisualTestContext};

    struct Room(Entity<HomeView>);

    impl Render for Room {
        fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            let chat = self.0.update(cx, |home, cx| {
                home.viewport_w = f32::from(window.viewport_size().width);
                let body = div().size_full().debug_selector(|| "voice-chat-body".into());
                home.voice_chat_panel(div().into_any_element(), body.into_any_element(), cx)
            });
            div().size_full().flex().child(div().flex_1().min_w_0()).child(chat)
        }
    }

    #[gpui::test]
    fn voice_chat_resizes_from_left_and_releases_outside_handle(cx: &mut TestAppContext) {
        cx.update(|cx| {
            jubbio_ui::init(cx);
            crate::input::bind_keys(cx);
        });
        let (_, cx) = cx.add_window_view(|_, cx| Room(cx.new(|cx| HomeView::create(cx, false))));
        cx.simulate_resize(size(px(1280.0), px(800.0)));
        let bounds = |cx: &mut VisualTestContext| {
            cx.update(|window, cx| window.draw(cx).clear());
            let handle = cx.debug_bounds(HANDLE).unwrap();
            assert_eq!(handle.center().x, cx.debug_bounds("voice-chat-body").unwrap().left());
            cx.debug_bounds("floating-voice-chat").unwrap()
        };
        let drag = |cx: &mut VisualTestContext, dx: f32| {
            let from = cx.debug_bounds(HANDLE).unwrap().center();
            let to = from + point(px(dx), px(0.0));
            cx.simulate_mouse_move(from, None, Modifiers::none());
            cx.simulate_mouse_down(from, MouseButton::Left, Modifiers::none());
            cx.update(|window, cx| window.draw(cx).clear());
            cx.simulate_mouse_move(to, Some(MouseButton::Left), Modifiers::none());
            let moving = bounds(cx);
            cx.simulate_mouse_up(to, MouseButton::Left, Modifiers::none());
            cx.simulate_mouse_move(from, None, Modifiers::none());
            assert_eq!(bounds(cx), moving);
            moving
        };
        let initial = bounds(cx);
        assert_eq!(initial.size.width, px(400.0));
        let wider = drag(cx, -110.0);
        assert_eq!(wider.right(), initial.right());
        assert_eq!(wider.size.width, px(510.0));
        assert_eq!(drag(cx, -400.0).size.width, px(640.0));
        assert_eq!(drag(cx, 500.0).size.width, initial.size.width);
        cx.simulate_resize(size(px(480.0), px(800.0)));
        assert_eq!(bounds(cx).size.width, px(240.0));
    }
}
