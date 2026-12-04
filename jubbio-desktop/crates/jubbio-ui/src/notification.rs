//! `NotificationContainer`, `NotificationItem` and `MessageNotificationToast`
//! (components/ui/NotificationContainer.tsx, NotificationItem.tsx, MessageNotificationToast.tsx).
//!
//! The web reads its notification store here; the kit only lays out the cards. The host keeps the
//! queue, timers and placement, and passes `progress` (0–100) for the timed card.

use crate::style::StyledExt;
use crate::theme::{alpha, radius, text, Theme};
use crate::{icon, Avatar, Button, ButtonSize, ButtonVariant};
use gpui::{
    div, prelude::*, px, AnyElement, App, ClickEvent, ElementId, ImageSource, IntoElement,
    ParentElement, SharedString, Window,
};
use std::rc::Rc;

#[derive(Clone, Copy, PartialEq, Eq, Default)]
pub enum NotificationKind {
    FriendRequest,
    #[default]
    Default,
}

type ClickHandler = Rc<dyn Fn(&ClickEvent, &mut Window, &mut App)>;

/// `NotificationItem`: a raised card with a tinted icon tile, title, optional body and a timed bar.
#[derive(IntoElement)]
pub struct NotificationItem {
    id: ElementId,
    kind: NotificationKind,
    title: SharedString,
    message: Option<SharedString>,
    progress: Option<f32>,
    on_close: Option<ClickHandler>,
}

impl NotificationItem {
    pub fn new(
        id: impl Into<ElementId>,
        kind: NotificationKind,
        title: impl Into<SharedString>,
    ) -> Self {
        Self {
            id: id.into(),
            kind,
            title: title.into(),
            message: None,
            progress: None,
            on_close: None,
        }
    }

    pub fn message(mut self, message: impl Into<SharedString>) -> Self {
        self.message = Some(message.into());
        self
    }

    /// Remaining lifetime as a percentage; `None` hides the bar (the web's `duration: 0`).
    pub fn progress(mut self, progress: f32) -> Self {
        self.progress = Some(progress.clamp(0.0, 100.0));
        self
    }

    pub fn on_close(
        mut self,
        handler: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_close = Some(Rc::new(handler));
        self
    }
}

impl RenderOnce for NotificationItem {
    fn render(self, _window: &mut Window, _cx: &mut App) -> impl IntoElement {
        let (icon_path, icon_bg, icon_color, border, bar) = match self.kind {
            NotificationKind::FriendRequest => (
                "icons/solar-user-plus-bold-duotone.svg",
                Theme::accent_subtle(),
                Theme::accent_primary_text(),
                Theme::accent_border(),
                Theme::accent_primary(),
            ),
            NotificationKind::Default => (
                "icons/solar-bell-bold-duotone.svg",
                alpha(Theme::text_muted(), 0.1),
                Theme::text_tertiary(),
                Theme::border_default(),
                Theme::text_tertiary(),
            ),
        };
        let close = self.on_close.map(|handler| {
            Button::icon_only(
                ElementId::Name(SharedString::from(format!("{}-close", self.id))),
                "icons/lucide-x.svg",
            )
            .size(ButtonSize::Icon)
            .variant(ButtonVariant::Ghost)
            .on_click(move |event, window, cx| handler(event, window, cx))
        });
        let card = div()
            .relative()
            .w_full()
            .radius(radius::XL)
            .border_1()
            .border_color(border)
            .bg(alpha(Theme::surface_raised(), 0.95))
            .shadow_lg()
            .child(
                div()
                    .p(px(16.0))
                    .flex()
                    .items_start()
                    .gap(px(12.0))
                    .child(
                        div()
                            .flex_none()
                            .size(px(40.0))
                            .radius(radius::XL)
                            .border_1()
                            .border_color(Theme::border_subtle())
                            .bg(icon_bg)
                            .flex()
                            .items_center()
                            .justify_center()
                            .child(icon(icon_path, 20.0, icon_color)),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .flex_col()
                            .gap(px(2.0))
                            .child(
                                div()
                                    .text_px(text::SM)
                                    .semibold()
                                    .text_color(Theme::text_primary())
                                    .child(self.title),
                            )
                            .children(self.message.map(|message| {
                                div()
                                    .text_px(text::XS)
                                    .text_color(Theme::text_tertiary())
                                    .child(message)
                            })),
                    )
                    .children(close),
            )
            .children(self.progress.map(|progress| {
                div()
                    .absolute()
                    .bottom_0()
                    .left_0()
                    .right_0()
                    .h(px(4.0))
                    .bg(alpha(Theme::surface_overlay(), 0.5))
                    .child(
                        div()
                            .h_full()
                            .w(gpui::relative(progress / 100.0))
                            .bg(bar),
                    )
            }));
        card
    }
}

/// `NotificationContainer`: the fixed top-right stack. Wrap each item so it keeps pointer input.
#[derive(IntoElement, Default)]
pub struct NotificationContainer {
    children: Vec<AnyElement>,
}

impl NotificationContainer {
    pub fn new() -> Self {
        Self::default()
    }
}

impl ParentElement for NotificationContainer {
    fn extend(&mut self, elements: impl IntoIterator<Item = AnyElement>) {
        self.children.extend(elements);
    }
}

impl RenderOnce for NotificationContainer {
    fn render(self, _window: &mut Window, _cx: &mut App) -> impl IntoElement {
        div()
            .absolute()
            .top(px(16.0))
            .right(px(16.0))
            .w(px(384.0))
            .flex()
            .flex_col()
            .gap(px(12.0))
            .children(self.children.into_iter().map(|item| {
                div().w_full().child(item)
            }))
    }
}

/// `MessageNotificationToast`: avatar, server line, sender and message preview.
#[derive(IntoElement)]
pub struct MessageNotificationToast {
    display_name: SharedString,
    username: SharedString,
    content: SharedString,
    preview: Option<gpui::AnyElement>,
    server_name: Option<SharedString>,
    avatar: Option<ImageSource>,
}

impl MessageNotificationToast {
    pub fn new(
        display_name: impl Into<SharedString>,
        username: impl Into<SharedString>,
        content: impl Into<SharedString>,
    ) -> Self {
        Self {
            display_name: display_name.into(),
            username: username.into(),
            content: content.into(),
            preview: None,
            server_name: None,
            avatar: None,
        }
    }

    pub fn server_name(mut self, server: impl Into<SharedString>) -> Self {
        self.server_name = Some(server.into());
        self
    }

    pub fn preview(mut self, content: gpui::AnyElement) -> Self {
        self.preview = Some(content);
        self
    }

    pub fn avatar(mut self, avatar: impl Into<ImageSource>) -> Self {
        self.avatar = Some(avatar.into());
        self
    }

    pub fn avatar_opt(mut self, avatar: Option<impl Into<ImageSource>>) -> Self {
        self.avatar = avatar.map(Into::into);
        self
    }
}

impl RenderOnce for MessageNotificationToast {
    fn render(self, _window: &mut Window, _cx: &mut App) -> impl IntoElement {
        let name = if self.display_name.is_empty() {
            self.username.clone()
        } else {
            self.display_name.clone()
        };
        let initial = name
            .chars()
            .next()
            .map(|first| first.to_uppercase().to_string())
            .unwrap_or_else(|| "U".into());
        div()
            .w_full()
            .flex()
            .items_start()
            .gap(px(12.0))
            .child(
                div()
                    .flex_none()
                    .rounded_full()
                    .border_1()
                    .border_color(Theme::border_default())
                    .child(
                        Avatar::new()
                            .size(36.0)
                            .image_opt(self.avatar)
                            .fallback(SharedString::from(initial)),
                    ),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .gap(px(2.0))
                    .children(self.server_name.map(|server| {
                        div()
                            .flex()
                            .items_center()
                            .gap(px(4.0))
                            .text_px(11.0)
                            .medium()
                            .text_color(Theme::text_muted())
                            .child(icon(
                                "icons/solar-hashtag-bold-duotone.svg",
                                12.0,
                                Theme::text_muted(),
                            ))
                            .child(div().min_w_0().truncate().child(server))
                    }))
                    .child(
                        div()
                            .text_px(13.0)
                            .medium()
                            .text_color(Theme::text_primary())
                            .truncate()
                            .child(name),
                    )
                    .child(if let Some(preview) = self.preview {
                        div().id("notification-message-preview").w_full().min_w_0().max_h(px(176.0))
                            .overflow_x_hidden().overflow_y_scroll()
                            .text_color(Theme::text_secondary()).child(preview).into_any_element()
                    } else {
                        div().text_px(12.0).text_color(Theme::text_tertiary()).truncate().child(self.content).into_any_element()
                    }),
            )
    }
}

/// `PageProgressBar`: the 4px accent line at the top while a route is loading.
#[derive(IntoElement)]
pub struct PageProgressBar {
    progress: f32,
    visible: bool,
}

impl PageProgressBar {
    pub fn new(progress: f32) -> Self {
        Self {
            progress: progress.clamp(0.0, 100.0),
            visible: true,
        }
    }

    pub fn visible(mut self, visible: bool) -> Self {
        self.visible = visible;
        self
    }
}

impl RenderOnce for PageProgressBar {
    fn render(self, _window: &mut Window, _cx: &mut App) -> impl IntoElement {
        if !self.visible {
            return div().into_any_element();
        }
        div()
            .absolute()
            .top_0()
            .left_0()
            .right_0()
            .h(px(4.0))
            .child(
                div()
                    .h_full()
                    .w(gpui::relative(self.progress / 100.0))
                    .bg(Theme::accent_primary()),
            )
            .into_any_element()
    }
}
