//! Custom title bar (`jubbio-native/ui/title_bar.slint`; Electron DragBar + Windows titleBarOverlay).
//!
//! * auth screens: 32px, "Jubbio" at the left, window buttons at the right
//! * app screen (`in_app`): 40px `AppHeader`: brand + back / forward on the left, page icon and title
//!   in the centre, inbox button and window buttons at the right
//!
//! Back / forward history and the inbox are not ported in the GPUI client yet, so those buttons are
//! drawn like Slint draws them with nothing to do (back / forward disabled, inbox without a badge).
use crate::home::HomeView;
use crate::theme::{alpha, tw, Theme};
use crate::ui::{icon, SimpleTooltip};
use gpui::{
    div, prelude::*, px, AnyElement, Context, ElementId, FontWeight, MouseButton, SharedString, Window,
    WindowControlArea,
};

/// Feedback / bug report form opened from the title bar.
const FEEDBACK_URL: &str = "https://forms.gle/zJJBPQGbuuWNYRFQ9";

#[derive(Clone, Copy, PartialEq, Eq)]
#[cfg_attr(target_os = "macos", allow(dead_code))]
enum Control {
    Minimize,
    Maximize,
    Close,
}

/// Window button colours: the title bar surface behind tertiary-text symbols (theme tokens, not the Slint slate literals).
#[cfg_attr(target_os = "macos", allow(dead_code))]
fn overlay_background() -> gpui::Rgba {
    Theme::surface_base()
}

#[cfg_attr(target_os = "macos", allow(dead_code))]
fn overlay_symbol() -> gpui::Rgba {
    Theme::text_tertiary()
}

#[cfg_attr(target_os = "macos", allow(dead_code))]
fn win_button(kind: Control, maximized: bool, height: f32, _cx: &mut Context<HomeView>) -> impl IntoElement {
    let (id, hover_bg) = match kind {
        Control::Minimize => ("win-min", Theme::interactive_active()),
        Control::Maximize => ("win-max", Theme::interactive_active()),
        Control::Close => ("win-close", tw::red_600()),
    };
    let glyph = match kind {
        Control::Minimize => div().w(px(10.0)).h(px(1.0)).bg(overlay_symbol()).into_any_element(),
        Control::Maximize if !maximized => div()
            .size(px(10.0))
            .border_1()
            .border_color(overlay_symbol())
            .into_any_element(),
        // Two overlapping squares.
        Control::Maximize => div()
            .relative()
            .size(px(10.0))
            .child(
                div()
                    .absolute()
                    .left(px(2.0))
                    .top(px(0.0))
                    .size(px(8.0))
                    .border_1()
                    .border_color(overlay_symbol()),
            )
            .child(
                div()
                    .absolute()
                    .left(px(0.0))
                    .top(px(2.0))
                    .size(px(8.0))
                    .border_1()
                    .border_color(overlay_symbol())
                    .bg(overlay_background()),
            )
            .into_any_element(),
        // The cross turns white on the red hover (the svg takes the button's text colour).
        Control::Close => div()
            .relative()
            .size(px(10.0))
            .child(
                div()
                    .absolute()
                    .size_full()
                    .group_hover("win-close-group", |s| s.opacity(0.0))
                    .child(icon("icons/lucide-x.svg", 10.0, overlay_symbol())),
            )
            .child(
                div()
                    .absolute()
                    .size_full()
                    .opacity(0.0)
                    .group_hover("win-close-group", |s| s.opacity(1.0))
                    .child(icon("icons/lucide-x.svg", 10.0, tw::white())),
            )
            .into_any_element(),
    };
    let button = div()
        .id(id)
        .occlude()
        // The system tells the three keys apart by this: Windows 11 shows its snap layouts when the pointer rests on the
        // maximize key, and handles the press itself.
        .window_control_area(match kind {
            Control::Minimize => WindowControlArea::Min,
            Control::Maximize => WindowControlArea::Max,
            Control::Close => WindowControlArea::Close,
        })
        .group("win-close-group")
        .w(px(46.0))
        .h(px(height))
        .flex_none()
        .flex()
        .items_center()
        .justify_center()
        .cursor_pointer()
        .text_color(overlay_symbol())
        .hover(move |s| s.bg(hover_bg))
        .child(glyph);
    // Windows dispatches these controls through the native caption hit areas above.
    #[cfg(not(windows))]
    let button = button
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .on_click(_cx.listener(move |_, _, window, cx| match kind {
            Control::Minimize => window.minimize_window(),
            Control::Maximize => window.zoom_window(),
            Control::Close => {
                crate::os::window_state::save(window);
                if crate::os::tray::available() && !crate::os::window_state::quitting() {
                    window.minimize_window();
                } else {
                    window.remove_window();
                    cx.quit();
                }
            }
        }));
    button
}

/// An icon that turns to `hover` while its group is hovered (the svg takes no hover style itself).
pub(crate) fn hover_icon(
    path: &'static str,
    size: f32,
    idle: gpui::Rgba,
    hover: gpui::Rgba,
    group: &'static str,
) -> impl IntoElement {
    div()
        .relative()
        .size(px(size))
        .flex_none()
        .child(
            div()
                .absolute()
                .size_full()
                .group_hover(group, |s| s.opacity(0.0))
                .child(icon(path, size, idle)),
        )
        .child(
            div()
                .absolute()
                .size_full()
                .opacity(0.0)
                .group_hover(group, |s| s.opacity(1.0))
                .child(icon(path, size, hover)),
        )
}

/// Small navigation button (back, forward): 24px, 16px icon, white on hover.
fn nav_button(
    id: &'static str,
    path: &'static str,
    enabled: bool,
    forward: bool,
    cx: &mut Context<HomeView>,
) -> impl IntoElement {
    let k = 1.0_f32;
    crate::ui::Button::frame(id)
        .occlude()
        .group(id)
        .size(px(24.0))
        .flex_none()
        .flex()
        .items_center()
        .justify_center()
        .rounded(px(6.0))
        .when(enabled, |b| {
            b.cursor_pointer()
        })
        .child(if enabled {
            hover_icon(path, 16.0 * k, Theme::text_muted(), Theme::text_primary(), id).into_any_element()
        } else {
            icon(path, 16.0, alpha(Theme::text_muted(), 0.45)).into_any_element()
        })
        .when(enabled, |b| {
            b.on_click(cx.listener(move |this, _, _, cx| this.nav_step(forward, cx)))
        })
}

impl HomeView {
    /// (icon, title) of the page header: friends, a conversation (home) or a server.
    fn page_header(&self) -> (&'static str, SharedString) {
        use crate::navigation::Route;
        let (icon, title) = match self.active_route() {
            Route::Guild(id, _) => (
                "icons/solar-hashtag-bold-duotone.svg",
                self.data()
                    .and_then(|data| data.guilds.iter().find(|guild| guild.id == id))
                    .map(|guild| guild.name.clone())
                    .unwrap_or_default(),
            ),
            Route::GuildOrientation(_, guide) => (
                if guide { "icons/solar-book-bookmark-bold-duotone.svg" } else { "icons/solar-compass-bold-duotone.svg" },
                crate::i18n::tr(if guide { "orientation.guide" } else { "orientation.title" }).to_owned(),
            ),
            Route::Home | Route::Dm(_) => (
                "icons/solar-home-2-bold.svg",
                crate::i18n::tr("app.errorBoundary.homePage").to_owned(),
            ),
            Route::Tasks => (
                "icons/solar-checklist-minimalistic-bold-duotone.svg",
                crate::i18n::tr("nav.tasks").to_owned(),
            ),
            Route::Feed => (
                "icons/solar-clapperboard-play-bold-duotone.svg",
                crate::i18n::tr("nav.feed").to_owned(),
            ),
            Route::Discover => (
                "icons/solar-compass-bold-duotone.svg",
                crate::i18n::tr("nav.discover").to_owned(),
            ),
            Route::Store | Route::StoreApp(_) => (
                "icons/solar-shop-bold-duotone.svg",
                crate::i18n::tr("nav.store").to_owned(),
            ),
            Route::Nexus => ("icons/lucide-gem.svg", "Nexus".to_owned()),
            Route::Friends => (
                "icons/solar-users-group-rounded-bold.svg",
                crate::i18n::tr("nav.friends").to_owned(),
            ),
        };
        (icon, title.into())
    }

    /// (picture url, name) of the server on screen: the page header shows its picture instead of an icon.
    fn page_header_guild(&self) -> Option<(Option<String>, String)> {
        let crate::navigation::Route::Guild(id, _) = self.active_route() else { return None };
        self.data()?.guilds.iter().find(|guild| guild.id == id).map(|guild| (guild.avatar_url.clone(), guild.name.clone()))
    }
    /// Only the window buttons, in the top-right corner over everything: while a settings panel is open the rest of the
    /// title bar goes under the panel.
    #[cfg_attr(target_os = "macos", allow(unused_variables))]
    pub fn window_controls_overlay(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let controls = div().absolute().top_0().right_0().h(px(40.0)).flex().items_center();
        #[cfg(not(target_os = "macos"))]
        let controls = {
            let maximized = window.is_maximized();
            controls
                .child(win_button(Control::Minimize, maximized, 40.0, cx))
                .child(win_button(Control::Maximize, maximized, 40.0, cx))
                .child(win_button(Control::Close, maximized, 40.0, cx))
        };
        gpui::deferred(controls).with_priority(600).into_any_element()
    }

    #[cfg_attr(target_os = "macos", allow(unused_variables))]
    pub fn title_bar(&mut self, in_app: bool, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        // only the Windows/Linux caption buttons use it; macOS keeps its native traffic lights
        #[cfg(not(target_os = "macos"))]
        let maximized = window.is_maximized();
        let height = if in_app { 40.0 } else { 32.0 };

        let controls = div()
            .flex_none()
            .flex()
            .items_center()
            .h_full();
        #[cfg(not(target_os = "macos"))]
        let controls = controls
            .child(win_button(Control::Minimize, maximized, height, cx))
            .child(win_button(Control::Maximize, maximized, height, cx))
            .child(win_button(Control::Close, maximized, height, cx));

        // macOS keeps its native traffic lights on the left.
        let leading = if cfg!(target_os = "macos") { 78.0 } else { 12.0 };

        let bar = div()
            .id("title-bar")
            .debug_selector(|| "app-title-bar".into())
            .window_control_area(WindowControlArea::Drag)
            .w_full()
            .h(px(height))
            .flex_none()
            .flex()
            .items_center()
            .justify_between()
            .bg(if in_app {
                Theme::surface_base()
            } else {
                Theme::surface_base()
            });

        if !in_app {
            return bar
                .child(
                    div()
                        .pl(px(leading))
                        .text_size(px(14.0))
                        .font(crate::theme::inter(FontWeight::SEMIBOLD))
                        .text_color(alpha(tw::white(), 0.6))
                        .child("Jubbio"),
                )
                .child(controls)
                .into_any_element();
        }

        let (page_icon, page_title) = self.page_header();
        let page_face = self
            .page_header_guild()
            .map(|(url, name)| self.avatar_shaped(url.as_deref(), &name, 20.0, 10.0, Some(6.0), cx));
        let interactive = !self.startup_shell();
        let (can_back, can_forward) = (interactive && self.can_go(false), interactive && self.can_go(true));
        bar.pl(px(leading))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(2.0))
                    .child(
                        div()
                            .text_size(px(14.0))
                            .font(crate::theme::inter(FontWeight::SEMIBOLD))
                            .text_color(alpha(Theme::text_primary(), 0.7))
                            .child("Jubbio"),
                    )
                    .child(div().w(px(6.0)))
                    .child(nav_button(
                        "nav-back",
                        "icons/lucide-arrow-left.svg",
                        can_back,
                        false,
                        cx,
                    ))
                    .child(nav_button(
                        "nav-forward",
                        "icons/lucide-arrow-right.svg",
                        can_forward,
                        true,
                        cx,
                    )),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .items_center()
                    .justify_center()
                    .gap(px(8.0))
                    .child(match page_face {
                        Some(face) => div().flex_none().child(face).into_any_element(),
                        None => icon(page_icon, 16.0, Theme::text_tertiary()).into_any_element(),
                    })
                    .child(
                        div()
                            .truncate()
                            .text_size(px(14.0))
                            .font(crate::theme::inter(FontWeight::SEMIBOLD))
                            .text_color(Theme::text_tertiary())
                            .child(page_title),
                    ),
            )
            .child(
                div()
                    .flex_none()
                    .flex()
                    .items_center()
                    .h_full()
                    .children(self.updater_header_button(cx))
                    .children(self.moderation_header_button(cx))
                    .child(
                        div()
                            .id(ElementId::Name("feedback-button".into()))
                            .size(px(28.0))
                            .flex_none()
                            .rounded(px(6.0))
                            .flex()
                            .items_center()
                            .justify_center()
                            .cursor_pointer()
                            .occlude()
                            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                            .group("feedback-button")
                            .simple_tooltip_at(
                                "feedback-button",
                                ["Geri bildirim / hata bildir"],
                                crate::ui::Side::Bottom,
                            )
                            .child(hover_icon(
                                "icons/solar-flag-bold-duotone.svg",
                                20.0,
                                Theme::text_secondary(),
                                Theme::text_primary(),
                                "feedback-button",
                            ))
                            .on_click(move |_, _, cx| {
                                cx.stop_propagation();
                                if interactive { cx.open_url(FEEDBACK_URL); }
                            }),
                    )
                    .child(
                        div()
                            .id(ElementId::Name("inbox-button".into()))
                            .debug_selector(|| "inbox-button".into())
                            .relative()
                            .child(crate::ui::anchor::surface_probe("inbox-button"))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                cx.stop_propagation();
                                if interactive { this.toggle_inbox(cx); }
                            }))
                            .occlude()
                            .size(px(28.0))
                            .rounded(px(6.0))
                            .flex()
                            .items_center()
                            .justify_center()
                            .cursor_pointer()
                            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                            .group("inbox-button")
                            .simple_tooltip_at(
                                "inbox-button",
                                [crate::i18n::tr("inbox.title")],
                                crate::ui::Side::Bottom,
                            )
                            .child(hover_icon(
                                "icons/solar-inbox-bold-duotone.svg",
                                20.0,
                                Theme::text_secondary(),
                                Theme::text_primary(),
                                "inbox-button",
                            ))
                            .children(self.inbox_badge()),
                    )
                    .child(div().w(px(8.0)))
                    .child(controls),
            )
            .into_any_element()
    }
}
