//! Modal Escape handling, independent of whichever widget currently owns focus.
use super::Act;
use gpui::{canvas, prelude::*, px, App, Subscription, WeakEntity, Window};
use std::{cell::RefCell, rc::Rc};

type Handler = Rc<dyn Fn(&mut Window, &mut App)>;

#[derive(Default)]
struct EscapeState {
    handler: RefCell<Option<Handler>>,
    subscription: Option<Subscription>,
}

/// Register during prepaint, when window-owned element state is available. This state is
/// retained only while the layout is drawn; dropping it also drops the interceptor.
/// A later panel in the same view replaces the handler, matching its visual stacking order.
pub(super) fn listener<T: 'static>(view: WeakEntity<T>, action: Act<T>) -> impl IntoElement {
    let handler: Handler = Rc::new(move |window, cx| {
        if let Some(view) = view.upgrade() {
            view.update(cx, |this, cx| action(this, window, cx));
        }
    });
    canvas(
        move |_, window, cx| {
            let state = window.use_keyed_state("setting-panel-escape", cx, |_, _| EscapeState::default());
            let _ = state.read(cx).handler.replace(Some(handler.clone()));
            if state.read(cx).subscription.is_none() {
                let weak = state.downgrade();
                let owner_window = window.window_handle();
                let subscription = cx.intercept_keystrokes(move |event, window, cx| {
                    if event.keystroke.key != "escape" || window.window_handle() != owner_window {
                        return;
                    }
                    let Some(state) = weak.upgrade() else { return };
                    let Some(handler) = state.read(cx).handler.borrow().clone() else {
                        return;
                    };
                    cx.stop_propagation();
                    handler(window, cx);
                });
                state.update(cx, |state, _| state.subscription = Some(subscription));
            }
        },
        |_, _, _, _| {},
    )
    .absolute()
    .size(px(0.0))
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::{div, point, Context, FocusHandle, Modifiers, Render, TestAppContext};

    struct EscapeFixture {
        focus: FocusHandle,
        modal: bool,
        dismissed: usize,
        escaped_to_background: usize,
        background_clicks: usize,
    }

    impl Render for EscapeFixture {
        fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            div().id("escape-qa-root").size_full().track_focus(&self.focus)
                .on_click(cx.listener(|this, _, _, _| this.background_clicks += 1))
                .on_key_down(cx.listener(|this, event: &gpui::KeyDownEvent, _, _| {
                    if event.keystroke.key == "escape" {
                        this.escaped_to_background += 1;
                    }
                }))
                .when(self.modal, |root| {
                    let view = cx.weak_entity();
                    root.child(listener(view.clone(), Rc::new(|this, _, cx| {
                        this.modal = false;
                        this.dismissed += 1;
                        cx.notify();
                    })))
                    .child(crate::Dialog::new("escape-qa-dialog").dismiss_on_click().show_close(false)
                        .on_dismiss(move |_, app| {
                            let _ = view.update(app, |this, cx| {
                                this.modal = false;
                                this.dismissed += 1;
                                cx.notify();
                            });
                        })
                        .child(div().h(px(80.0))))
                })
        }
    }

    #[gpui::test]
    fn escape_dismisses_settings_before_reaching_the_focused_background(cx: &mut TestAppContext) {
        let (view, cx) = cx.add_window_view(|window, cx| {
            let focus = cx.focus_handle();
            focus.focus(window);
            EscapeFixture { focus, modal: true, dismissed: 0, escaped_to_background: 0, background_clicks: 0 }
        });
        cx.update(|window, app| window.draw(app).clear());
        cx.simulate_keystrokes("escape");
        cx.update(|window, app| {
            let root = view.read(app);
            assert_eq!((root.dismissed, root.escaped_to_background), (1, 0));
            assert!(root.focus.is_focused(window));
            window.draw(app).clear();
        });
        cx.simulate_keystrokes("escape");
        cx.update(|_, app| {
            let root = view.read(app);
            assert_eq!((root.dismissed, root.escaped_to_background), (1, 1));
        });
    }

    #[gpui::test]
    fn dialog_backdrop_click_does_not_reach_background(cx: &mut TestAppContext) {
        let (view, cx) = cx.add_window_view(|_, cx| EscapeFixture {
            focus: cx.focus_handle(), modal: true, dismissed: 0, escaped_to_background: 0, background_clicks: 0,
        });
        cx.update(|window, app| window.draw(app).clear());
        cx.simulate_click(point(px(12.0), px(12.0)), Modifiers::none());
        cx.update(|_, app| {
            let root = view.read(app);
            assert_eq!((root.dismissed, root.background_clicks), (1, 0));
        });
    }
}
