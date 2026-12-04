//! A project-styled notification displayed in its own desktop window.
use crate::{
    icon,
    theme::{alpha, inter, Theme},
    Avatar, SimpleTooltip,
};
use gpui::{
    div, prelude::*, px, App, Bounds, Context, FontWeight, ImageSource, Pixels, SharedString, Task,
    Window, WindowBackgroundAppearance, WindowBounds, WindowKind, WindowOptions,
};
use std::{rc::Rc, time::Duration};

const WIDTH: f32 = 390.0;
const HEADER_HEIGHT: f32 = 32.0;
const FRAME_PADDING: f32 = 14.0;
const STACK_GAP: f32 = 10.0;
const CARD_PADDING: f32 = 12.0;
const AVATAR_SIZE: f32 = 36.0;
const PREVIEW_GAP: f32 = 8.0;
const PREVIEW_PADDING_X: f32 = 10.0;
const PREVIEW_PADDING_Y: f32 = 6.0;
const PREVIEW_FONT_SIZE: f32 = 13.0;
const PREVIEW_LINE_HEIGHT: f32 = 17.0;
const PREVIEW_MAX_LINES: usize = 2;
const RICH_PREVIEW_MAX_HEIGHT: f32 = 176.0;
const CARD_BASE_HEIGHT: f32 = AVATAR_SIZE + 2.0 * (CARD_PADDING + 1.0);
const PREVIEW_CHROME: f32 = PREVIEW_GAP + 2.0 * PREVIEW_PADDING_Y;
const FRAME_HEIGHT: f32 = HEADER_HEIGHT + 2.0 * FRAME_PADDING;
const MAX_CARD_HEIGHT: f32 = CARD_BASE_HEIGHT + PREVIEW_CHROME + PREVIEW_LINE_HEIGHT * PREVIEW_MAX_LINES as f32;
const DISMISS_SIZE: f32 = 28.0;
const FRAME_RADIUS: f32 = 16.0;
const INSET: f32 = 16.0;
const LIFETIME: Duration = Duration::from_secs(5);
const MAX_CARDS: usize = 3;

#[derive(Clone, IntoElement)]
pub struct DesktopNotification {
    title: SharedString,
    message: SharedString,
    context: SharedString,
    avatar: Option<ImageSource>,
    preview: Option<Rc<dyn Fn(&mut App) -> gpui::AnyElement>>,
}

impl DesktopNotification {
    pub fn new(
        title: impl Into<SharedString>,
        message: impl Into<SharedString>,
        context: impl Into<SharedString>,
    ) -> Self {
        Self {
            title: title.into(),
            message: message.into(),
            context: context.into(),
            avatar: None,
            preview: None,
        }
    }

    pub fn avatar_opt(mut self, avatar: Option<impl Into<ImageSource>>) -> Self {
        self.avatar = avatar.map(Into::into);
        self
    }

    pub fn preview(mut self, render: impl Fn(&mut App) -> gpui::AnyElement + 'static) -> Self {
        self.preview = Some(Rc::new(render));
        self
    }

    fn height(&self, window: &Window) -> f32 {
        if self.preview.is_some() {
            return CARD_BASE_HEIGHT + PREVIEW_GAP + RICH_PREVIEW_MAX_HEIGHT;
        }
        if self.message.is_empty() {
            return CARD_BASE_HEIGHT;
        }
        let width = WIDTH - 2.0 * (FRAME_PADDING + CARD_PADDING + 1.0 + PREVIEW_PADDING_X);
        let lines = crate::tooltip::wrapped_line_count(
            window.text_system(),
            &self.message,
            PREVIEW_FONT_SIZE,
            FontWeight::NORMAL,
            width,
        )
        .clamp(1, PREVIEW_MAX_LINES);
        CARD_BASE_HEIGHT + PREVIEW_CHROME + PREVIEW_LINE_HEIGHT * lines as f32
    }
}

impl RenderOnce for DesktopNotification {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let initial = self
            .title
            .chars()
            .next()
            .map_or_else(|| "J".into(), |letter| letter.to_uppercase().to_string());
        let preview = self.preview.map(|render| render(cx));
        let plain = preview.is_none() && !self.message.is_empty();
        div()
            .w_full()
            .flex()
            .flex_col()
            .min_w_0()
            .gap(px(PREVIEW_GAP))
            .child(
                div()
                    .w_full()
                    .flex()
                    .items_center()
                    .gap(px(10.0))
                    .child(
                        Avatar::new()
                            .size(AVATAR_SIZE)
                            .radius(10.0)
                            .image_opt(self.avatar)
                            .fallback(initial)
                            .fallback_background(Theme::surface_overlay()),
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
                                    .text_size(px(14.0))
                                    .line_height(px(18.0))
                                    .font(inter(FontWeight::SEMIBOLD))
                                    .truncate()
                                    .child(self.title),
                            )
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap(px(6.0))
                                    .text_size(px(11.0))
                                    .line_height(px(15.0))
                                    .font(inter(FontWeight::MEDIUM))
                                    .text_color(Theme::text_tertiary())
                                    .child(
                                        div()
                                            .size(px(5.0))
                                            .flex_none()
                                            .rounded_full()
                                            .bg(Theme::accent_primary()),
                                    )
                                    .child(div().min_w_0().truncate().child(self.context)),
                            ),
                    ),
            )
            .when_some(preview, |card, preview| {
                card.child(div().id("desktop-notification-preview").w_full().min_w_0()
                    .max_h(px(RICH_PREVIEW_MAX_HEIGHT)).overflow_x_hidden().overflow_y_scroll()
                    .text_color(Theme::text_secondary()).child(preview))
            })
            .when(plain, |card| {
                card.child(
                    div()
                        .debug_selector(|| "desktop-notification-message".into())
                        .w_full()
                        .min_w_0()
                        .px(px(PREVIEW_PADDING_X))
                        .py(px(PREVIEW_PADDING_Y))
                        .overflow_hidden()
                        .child(
                            div()
                                .debug_selector(|| "desktop-notification-message-text".into())
                                .w_full()
                                .max_h(px(PREVIEW_LINE_HEIGHT * PREVIEW_MAX_LINES as f32))
                                .overflow_hidden()
                                .font(inter(FontWeight::NORMAL))
                                .text_size(px(PREVIEW_FONT_SIZE))
                                .line_height(px(PREVIEW_LINE_HEIGHT))
                                .text_color(Theme::text_secondary())
                                .whitespace_normal()
                                .line_clamp(PREVIEW_MAX_LINES)
                                .child(self.message),
                        ),
                )
            })
    }
}

struct NotificationEntry {
    id: usize,
    card: DesktopNotification,
    height: f32,
    on_open: Option<Rc<dyn Fn(&mut App)>>,
    _timer: Task<()>,
}

pub struct DesktopNotificationPopup {
    entries: Vec<NotificationEntry>,
    next_id: usize,
    dismiss_label: SharedString,
}

impl DesktopNotificationPopup {
    fn height(&self) -> f32 {
        FRAME_HEIGHT + self.entries.iter().map(|entry| entry.height + STACK_GAP).sum::<f32>()
    }

    pub fn close(cx: &mut App) {
        if let Some(window) = cx.windows().iter().find_map(|window| window.downcast::<Self>()) {
            let _ = window.update(cx, |_, window, _| window.remove_window());
        }
    }

    /// Shows a desktop notification without activating the application or creating a taskbar entry.
    pub fn show(
        card: DesktopNotification,
        dismiss_label: impl Into<SharedString>,
        on_open: Option<Rc<dyn Fn(&mut App)>>,
        cx: &mut App,
    ) {
        let dismiss_label = dismiss_label.into();
        if let Some(window) = cx.windows().iter().find_map(|window| window.downcast::<Self>()) {
            if window
                .update(cx, |popup, window, cx| {
                    popup.dismiss_label = dismiss_label.clone();
                    popup.push(card.clone(), on_open.clone(), window, cx);
                })
                .is_ok()
            {
                return;
            }
        }

        let display = cx.primary_display();
        let bounds = display.as_ref().map(|display| {
            let screen = display.bounds();
            let height = FRAME_HEIGHT + STACK_GAP + if card.preview.is_some() {
                CARD_BASE_HEIGHT + PREVIEW_GAP + RICH_PREVIEW_MAX_HEIGHT
            } else {
                MAX_CARD_HEIGHT
            };
            WindowBounds::Windowed(Bounds::new(
                gpui::point(screen.right() - px(WIDTH + INSET), screen.bottom() - px(height + INSET)),
                gpui::size(px(WIDTH), px(height)),
            ))
        });
        let opened = cx.open_window(
            WindowOptions {
                window_bounds: bounds,
                titlebar: None,
                display_id: display.as_ref().map(|display| display.id()),
                focus: false,
                show: !cfg!(windows),
                kind: WindowKind::PopUp,
                is_movable: false,
                is_resizable: false,
                is_minimizable: false,
                // Windows clips this popup with a native region. Avoid its transparent-gradient backdrop.
                window_background: if cfg!(windows) {
                    WindowBackgroundAppearance::Opaque
                } else {
                    WindowBackgroundAppearance::Transparent
                },
                ..Default::default()
            },
            move |window, cx| {
                window.set_window_title("Jubbio Desktop Notification");
                cx.new(|cx| {
                    let mut popup = Self {
                        entries: Vec::new(),
                        next_id: 0,
                        dismiss_label,
                    };
                    popup.push(card, on_open, window, cx);
                    popup
                })
            },
        );
        match opened {
            Ok(window) => {
                #[cfg(windows)]
                let _ = window.update(cx, |popup, window, _| {
                    position_windows_popup(window, popup.height(), true)
                });
                #[cfg(not(windows))]
                let _ = window;
            }
            Err(error) => eprintln!("desktop notification window could not be opened: {error}"),
        }
    }

    fn push(
        &mut self,
        card: DesktopNotification,
        on_open: Option<Rc<dyn Fn(&mut App)>>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let previous_height = self.height();
        let height = card.height(window);
        let id = self.next_id;
        self.next_id += 1;
        let timer = cx.spawn_in(window, async move |view, cx| {
            cx.background_executor().timer(LIFETIME).await;
            let _ = view.update_in(cx, |popup, window, cx| {
                popup.remove(id, window, cx);
            });
        });
        self.entries.insert(
            0,
            NotificationEntry {
                id,
                card,
                height,
                on_open,
                _timer: timer,
            },
        );
        self.entries.truncate(MAX_CARDS);
        self.refresh(previous_height, window, cx);
    }

    fn remove(&mut self, id: usize, window: &mut Window, cx: &mut Context<Self>) -> Option<Rc<dyn Fn(&mut App)>> {
        let index = self.entries.iter().position(|entry| entry.id == id)?;
        let previous_height = self.height();
        let entry = self.entries.remove(index);
        self.refresh(previous_height, window, cx);
        entry.on_open
    }

    fn refresh(&self, previous_height: f32, window: &mut Window, cx: &mut Context<Self>) {
        if self.entries.is_empty() {
            window.remove_window();
        } else {
            let height = self.height();
            if previous_height != height {
                #[cfg(windows)]
                if previous_height != FRAME_HEIGHT {
                    let window = window.window_handle();
                    cx.defer(move |cx| {
                        let _ = window.update(cx, |_, window, _| position_windows_popup(window, height, false));
                    });
                }
                #[cfg(not(windows))]
                window.resize(gpui::size(px(WIDTH), px(height)));
            }
            cx.notify();
        }
    }
}

impl Render for DesktopNotificationPopup {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let width = px(WIDTH).min(window.viewport_size().width);
        let height = px(self.height()).min(window.viewport_size().height);
        let inner_width = width - px(FRAME_PADDING * 2.0);
        div()
            .w(width)
            .h(height)
            .flex()
            .flex_col()
            .gap(px(STACK_GAP))
            .overflow_hidden()
            .rounded(px(FRAME_RADIUS))
            .bg(Theme::surface_base())
            .border_1()
            .border_color(Theme::border_default())
            .relative()
            .p(px(FRAME_PADDING - 1.0))
            .font(inter(FontWeight::NORMAL))
            .text_color(Theme::text_primary())
            .child(
                div()
                    .flex()
                    .w(inner_width)
                    .min_w_0()
                    .items_center()
                    .justify_between()
                    .h(px(HEADER_HEIGHT))
                    .flex_none()
                    .px(px(CARD_PADDING + 1.0))
                    .child(crate::brand::compact_jubbio_wordmark())
                    .child(
                        div()
                            .id("desktop-notifications-dismiss-all")
                            .debug_selector(|| "desktop-notifications-dismiss-all".into())
                            .size(px(DISMISS_SIZE))
                            .flex_none()
                            .rounded(px(8.0))
                            .flex()
                            .items_center()
                            .justify_center()
                            .cursor_pointer()
                            .hover(|style| style.bg(Theme::interactive_hover()))
                            .on_click(|_, window, _| window.remove_window())
                            .child(icon("icons/lucide-x.svg", 14.0, Theme::text_tertiary()))
                            .simple_tooltip("desktop-notifications-dismiss-all", self.dismiss_label.clone()),
                    ),
            )
            .children(self.entries.iter().map(|entry| entry.render(inner_width, cx)))
            .children(crate::tooltip::layer(window))
    }
}

impl NotificationEntry {
    fn render(&self, width: Pixels, cx: &mut Context<DesktopNotificationPopup>) -> impl IntoElement {
        let id = self.id;
        let clickable = self.on_open.is_some();
        let rich = self.card.preview.is_some();
        let expected_height = self.height;
        div()
            .id(("desktop-notification", id))
            .w(width)
            .when(!rich, |card| card.h(px(expected_height)))
            .flex_none()
            .relative()
            .overflow_hidden()
            .rounded(px(12.0))
            .border_1()
            .border_color(Theme::border_default())
            .bg(Theme::surface_raised())
            .child(
                div()
                    .debug_selector(move || format!("desktop-notification-open-{id}"))
                    .w_full()
                    .when(!rich, |hit| hit.h_full())
                    .p(px(CARD_PADDING))
                    .child(self.card.clone()),
            )
            // Keep the popup's navigation action in front of the message's chat-only controls.
            .when(clickable, |card| {
                card.child(
                    div().id("desktop-notification-open").absolute().inset_0().block_mouse_except_scroll()
                            .cursor_pointer()
                            .hover(|style| style.bg(alpha(Theme::surface_overlay(), 0.14)))
                            .on_click(cx.listener(move |this, _, window, cx| {
                                if let Some(action) = this.remove(id, window, cx) {
                                    cx.defer(move |cx| action(cx));
                                }
                            })),
                )
            })
            .when(rich, |card| card.child(gpui::canvas(
                move |bounds, window, cx| {
                    let height = f32::from(bounds.size.height) + 2.0;
                    if (height - expected_height).abs() <= 0.5 {
                        return;
                    }
                    let Some(handle) = window.window_handle().downcast::<DesktopNotificationPopup>() else { return };
                    cx.defer(move |cx| {
                        let _ = handle.update(cx, |popup, window, cx| {
                            let previous_height = popup.height();
                            if let Some(entry) = popup.entries.iter_mut().find(|entry| entry.id == id) {
                                if (entry.height - height).abs() > 0.5 {
                                    entry.height = height;
                                    popup.refresh(previous_height, window, cx);
                                }
                            }
                        });
                    });
                },
                |_, _, _, _| {},
            ).absolute().inset_0()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;

    fn popup_window(cx: &mut gpui::TestAppContext) -> Option<gpui::AnyWindowHandle> {
        cx.update(|app| {
            app.windows()
                .into_iter()
                .find(|window| window.downcast::<DesktopNotificationPopup>().is_some())
        })
    }

    #[gpui::test]
    fn opening_the_desktop_card_runs_its_action_and_closes_it(cx: &mut gpui::TestAppContext) {
        let clicked = Rc::new(Cell::new(false));
        cx.update(|app| {
            crate::init(app);
            let clicked = clicked.clone();
            DesktopNotificationPopup::show(
                DesktopNotification::new("Ada", "A new message", "Direct message"),
                "Close",
                Some(Rc::new(move |_| clicked.set(true))),
                app,
            );
        });
        let window = popup_window(cx).unwrap();
        let mut visual = gpui::VisualTestContext::from_window(window, cx);
        let card = visual.debug_bounds("desktop-notification-open-0").unwrap();
        visual.simulate_click(card.center(), gpui::Modifiers::none());
        assert!(clicked.get());
        assert!(popup_window(cx).is_none());
    }

    #[gpui::test]
    fn long_preview_fits_the_card_and_header_can_close_the_window(cx: &mut gpui::TestAppContext) {
        let opened = Rc::new(Cell::new(false));
        cx.update(|app| {
            crate::init(app);
            let opened = opened.clone();
            DesktopNotificationPopup::show(
                DesktopNotification::new("Ada", "AnUnbrokenWord".repeat(20), "#design"),
                "Close",
                Some(Rc::new(move |_| opened.set(true))),
                app,
            );
        });
        let mut visual = gpui::VisualTestContext::from_window(popup_window(cx).unwrap(), cx);
        let close_all = visual.debug_bounds("desktop-notifications-dismiss-all").unwrap();
        let card = visual.debug_bounds("desktop-notification-open-0").unwrap();
        let preview = visual.debug_bounds("desktop-notification-message").unwrap();
        let message = visual.debug_bounds("desktop-notification-message-text").unwrap();
        assert!(close_all.bottom() < card.top());
        assert!(preview.left() > card.left() && preview.right() < card.right());
        assert!(preview.bottom() < card.bottom());
        assert!(message.left() > preview.left() && message.right() < preview.right());
        assert!(message.bottom() < preview.bottom());
        assert!(message.size.height <= px(34.0));
        assert!((card.bottom() - preview.bottom() - px(CARD_PADDING)).abs() <= px(1.0));

        visual.simulate_click(close_all.center(), gpui::Modifiers::none());
        assert!(!opened.get());
        assert!(popup_window(cx).is_none());
    }

    #[gpui::test]
    fn one_line_preview_only_uses_the_height_it_needs(cx: &mut gpui::TestAppContext) {
        cx.update(|app| {
            crate::init(app);
            DesktopNotificationPopup::show(DesktopNotification::new("Ada", "Merhaba!", "DM"), "Close", None, app);
        });
        let mut visual = gpui::VisualTestContext::from_window(popup_window(cx).unwrap(), cx);
        let card = visual.debug_bounds("desktop-notification-open-0").unwrap();
        let preview = visual.debug_bounds("desktop-notification-message").unwrap();
        let message = visual.debug_bounds("desktop-notification-message-text").unwrap();

        assert_eq!(message.size.height, px(PREVIEW_LINE_HEIGHT));
        assert!((card.bottom() - preview.bottom() - px(CARD_PADDING)).abs() <= px(1.0));
        assert_eq!(
            card.size.height,
            px(CARD_BASE_HEIGHT + PREVIEW_CHROME + PREVIEW_LINE_HEIGHT - 2.0),
        );
    }

    #[gpui::test]
    fn rich_preview_sizes_the_card_and_clicks_open_the_conversation(cx: &mut gpui::TestAppContext) {
        let opened = Rc::new(Cell::new(false));
        let body_clicked = Rc::new(Cell::new(false));
        cx.update(|app| {
            crate::init(app);
            let body_clicked = body_clicked.clone();
            let card = DesktopNotification::new("Ada", "", "DM").preview(move |_| {
                let body_clicked = body_clicked.clone();
                div().id("preview-control").debug_selector(|| "rich-notification-preview".into())
                    .h(px(80.0)).on_click(move |_, _, cx| {
                        body_clicked.set(true);
                        cx.stop_propagation();
                    }).into_any_element()
            });
            let opened = opened.clone();
            DesktopNotificationPopup::show(card, "Close", Some(Rc::new(move |_| opened.set(true))), app);
        });
        let mut visual = gpui::VisualTestContext::from_window(popup_window(cx).unwrap(), cx);
        visual.run_until_parked();
        let preview = visual.debug_bounds("rich-notification-preview").unwrap();
        let card = visual.debug_bounds("desktop-notification-open-0").unwrap();
        assert_eq!(preview.size.height, px(80.0));
        assert!((card.bottom() - preview.bottom() - px(CARD_PADDING)).abs() <= px(1.0));
        visual.simulate_click(preview.center(), gpui::Modifiers::none());
        assert!(opened.get());
        assert!(!body_clicked.get());
        assert!(popup_window(cx).is_none());
    }

    #[gpui::test]
    fn desktop_cards_share_a_window_and_expire_independently(cx: &mut gpui::TestAppContext) {
        let show = |cx: &mut gpui::TestAppContext, title| {
            cx.update(|app| {
                DesktopNotificationPopup::show(
                    DesktopNotification::new(title, "A new message", "Direct message"),
                    "Close",
                    None,
                    app,
                )
            });
            cx.run_until_parked();
        };
        cx.update(crate::init);
        show(cx, "Ada");
        let window = popup_window(cx).unwrap();
        cx.executor().advance_clock(Duration::from_secs(4));
        show(cx, "Grace");
        assert!(popup_window(cx) == Some(window));
        let entries = |cx: &mut gpui::TestAppContext| {
            cx.update(|app| {
                window
                    .downcast::<DesktopNotificationPopup>()
                    .unwrap()
                    .update(app, |popup, _, _| {
                        popup.entries.iter().map(|entry| entry.id).collect::<Vec<_>>()
                    })
                    .unwrap()
            })
        };
        assert_eq!(entries(cx), [1, 0]);
        cx.executor().advance_clock(Duration::from_secs(2));
        cx.run_until_parked();
        assert!(popup_window(cx) == Some(window));
        assert_eq!(entries(cx), [1]);
        cx.executor().advance_clock(Duration::from_secs(3));
        cx.run_until_parked();
        assert!(popup_window(cx).is_none());
    }
}

#[cfg(windows)]
fn position_windows_popup(window: &Window, logical_height: f32, reveal: bool) {
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    use windows_sys::Win32::Graphics::Dwm::{
        DwmSetWindowAttribute, DWMWA_BORDER_COLOR, DWMWA_TRANSITIONS_FORCEDISABLED, DWMWA_WINDOW_CORNER_PREFERENCE,
        DWMWCP_DONOTROUND,
    };
    use windows_sys::Win32::Graphics::Gdi::{
        ClientToScreen, CreateRoundRectRgn, DeleteObject, GetMonitorInfoW, MonitorFromPoint, SetWindowRgn, MONITORINFO,
        MONITOR_DEFAULTTOPRIMARY,
    };
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        GetClientRect, GetWindowLongPtrW, GetWindowRect, SetWindowLongPtrW, SetWindowPos, ShowWindow, GWL_EXSTYLE,
        HWND_TOPMOST, SWP_NOACTIVATE, SWP_NOMOVE, SW_SHOWNOACTIVATE, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW,
    };

    let Ok(handle) = HasWindowHandle::window_handle(window) else {
        return;
    };
    let RawWindowHandle::Win32(handle) = handle.as_raw() else {
        return;
    };
    let hwnd = handle.hwnd.get() as windows_sys::Win32::Foundation::HWND;
    unsafe {
        if reveal {
            let styles = GetWindowLongPtrW(hwnd, GWL_EXSTYLE);
            SetWindowLongPtrW(
                hwnd,
                GWL_EXSTYLE,
                styles | (WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW) as isize,
            );
            // The transparent GPUI surface draws the popup's only border and corner radius.
            const DWMWA_COLOR_NONE: u32 = 0xFFFF_FFFE;
            DwmSetWindowAttribute(
                hwnd,
                DWMWA_BORDER_COLOR as u32,
                std::ptr::from_ref(&DWMWA_COLOR_NONE).cast(),
                std::mem::size_of::<u32>() as u32,
            );
            DwmSetWindowAttribute(
                hwnd,
                DWMWA_WINDOW_CORNER_PREFERENCE as u32,
                std::ptr::from_ref(&DWMWCP_DONOTROUND).cast(),
                std::mem::size_of_val(&DWMWCP_DONOTROUND) as u32,
            );
            let disable_transitions: i32 = 1;
            DwmSetWindowAttribute(
                hwnd,
                DWMWA_TRANSITIONS_FORCEDISABLED as u32,
                std::ptr::from_ref(&disable_transitions).cast(),
                std::mem::size_of_val(&disable_transitions) as u32,
            );
        }
        let monitor = MonitorFromPoint(
            windows_sys::Win32::Foundation::POINT::default(),
            MONITOR_DEFAULTTOPRIMARY,
        );
        let mut info = MONITORINFO {
            cbSize: std::mem::size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        let scale = window.scale_factor();
        let mut outer = windows_sys::Win32::Foundation::RECT::default();
        let mut client = windows_sys::Win32::Foundation::RECT::default();
        // GPUI's Windows frame consumes part of the outer size, even on a popup.
        let (frame_width, frame_height) =
            if GetWindowRect(hwnd, &mut outer) != 0 && GetClientRect(hwnd, &mut client) != 0 {
                (
                    (outer.right - outer.left) - (client.right - client.left),
                    (outer.bottom - outer.top) - (client.bottom - client.top),
                )
            } else {
                (0, 0)
            };
        let width = (WIDTH * scale).round() as i32 + frame_width;
        let height = (logical_height * scale).round() as i32 + frame_height;
        let (x, y, flags) = if GetMonitorInfoW(monitor, &mut info) != 0 {
            let inset = (INSET * scale).round() as i32;
            (
                info.rcWork.right - width - inset,
                info.rcWork.bottom - height - inset,
                0,
            )
        } else {
            (0, 0, SWP_NOMOVE)
        };
        SetWindowPos(hwnd, HWND_TOPMOST, x, y, width, height, flags | SWP_NOACTIVATE);

        // Exclude the native frame from composition and hit-testing. Leave GPUI room
        // to antialias at its slightly larger radius inside the native clip.
        let mut origin = windows_sys::Win32::Foundation::POINT::default();
        if GetWindowRect(hwnd, &mut outer) != 0
            && GetClientRect(hwnd, &mut client) != 0
            && ClientToScreen(hwnd, &mut origin) != 0
        {
            let left = origin.x - outer.left;
            let top = origin.y - outer.top;
            let diameter = ((FRAME_RADIUS - 2.0) * 2.0 * scale).round() as i32;
            let region = CreateRoundRectRgn(
                left,
                top,
                left + (client.right - client.left),
                top + (client.bottom - client.top),
                diameter,
                diameter,
            );
            if !region.is_null() && SetWindowRgn(hwnd, region, i32::from(!reveal)) == 0 {
                // Windows owns the region after a successful call.
                DeleteObject(region);
            }
        }
        if reveal {
            // GPUI already laid out the first frame. Put it in the resized swap chain
            // before making the rounded window visible to the desktop compositor.
            window.present();
            ShowWindow(hwnd, SW_SHOWNOACTIVATE);
        }
    }
}
