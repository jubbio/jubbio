//! A branch beneath a channel, shared by forum subscriptions and joined message threads.
use crate::theme::{alpha, tw, Theme};
use gpui::{
    div, prelude::*, px, AnyElement, App, ClickEvent, FontWeight, MouseButton, MouseDownEvent, SharedString, Window,
};

pub(super) fn thread_row(
    id: &str,
    name: String,
    is_active: bool,
    unread: bool,
    last: bool,
    topic_badge: Option<AnyElement>,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    on_context: impl Fn(&MouseDownEvent, &mut Window, &mut App) + 'static,
) -> AnyElement {
    let branch = alpha(tw::white(), 0.1);
    div()
        .id(SharedString::from(format!("forum-thread-{id}")))
        .flex()
        .items_center()
        .h(px(30.0))
        .gap(px(2.0))
        .on_mouse_down(MouseButton::Right, on_context)
        .child(
            div()
                .relative()
                .w(px(20.0))
                .h_full()
                .flex_none()
                .child(
                    div()
                        .absolute()
                        .left(px(9.0))
                        .top_0()
                        .w(px(1.5))
                        .h(px(if last { 16.0 } else { 30.0 }))
                        .bg(branch),
                )
                .child(
                    div()
                        .absolute()
                        .left(px(9.0))
                        .top(px(15.0))
                        .w(px(10.0))
                        .h(px(1.5))
                        .bg(branch),
                ),
        )
        .child(
            div()
                .id("open")
                .debug_selector(|| format!("sidebar-thread-{id}"))
                .flex_1()
                .min_w_0()
                .rounded(px(6.0))
                .px(px(8.0))
                .py(px(4.0))
                .truncate()
                .text_xs()
                .cursor_pointer()
                .font_weight(if is_active || unread {
                    FontWeight::SEMIBOLD
                } else {
                    FontWeight::MEDIUM
                })
                .text_color(if is_active || unread {
                    Theme::text_primary()
                } else {
                    Theme::text_muted()
                })
                .when(is_active, |el| el.bg(Theme::interactive_active()))
                .when(!is_active, |el| el.hover(|s| s.bg(alpha(Theme::surface_inset(), 0.4))))
                .child(name)
                .on_click(on_click),
        )
        .children(topic_badge)
        .into_any_element()
}
