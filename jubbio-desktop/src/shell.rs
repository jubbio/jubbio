//! The app shell (`jubbio-native/ui/home_view.slint`, `shell.slint`): navigation, resizable sidebar and
//! content. `settings.appearance.navigationLayout == "vertical"` puts the 72px rail at the left of the
//! sidebar; anything else (the default) puts the navigation in a bottom bar (`BottomNavBar`).
//!
//! The sidebar keeps a share of the window (react-resizable-panels): one ratio for the home pages,
//! one for servers, reset when the layout changes. Nothing is saved, like the web.
use crate::home::HomeView;
use crate::theme::{alpha, mix, tw, Theme};
use crate::ui::icon;
use gpui::{
    div, prelude::*, px, AnyElement, Context, CursorStyle, FontWeight, MouseButton, MouseDownEvent, MouseMoveEvent,
    SharedString, Window,
};

#[derive(Default)]
pub struct Shell {
    home_ratio: Option<f32>,
    server_ratio: Option<f32>,
    /// While the handle is held: the distance between the pointer and the panel's right edge.
    drag: Option<SidebarDrag>,
    vertical: Option<bool>,
}

struct SidebarDrag {
    offset: f32,
    on_server: bool,
}

/// Listen from the initial press, including a release before the next paint.
/// Capture runs before child controls and also receives events outside the panel.
pub(crate) fn resize_events(
    cx: &Context<HomeView>,
    active: fn(&HomeView) -> bool,
    resize: impl Fn(&mut HomeView, &MouseMoveEvent, &mut Window, &mut Context<HomeView>) + 'static,
    finish: fn(&mut HomeView, &mut Context<HomeView>),
) -> impl IntoElement {
    let view = cx.weak_entity();
    gpui::canvas(
        |_, _, _| (),
        move |_, _, window, _| {
            let current = move |cx: &gpui::App| view.upgrade().filter(|view| active(view.read(cx)));
            let moving = current.clone();
            window.on_mouse_event(move |event: &MouseMoveEvent, phase, window, cx| {
                if phase != gpui::DispatchPhase::Capture { return; }
                let Some(view) = moving(cx) else { return };
                view.update(cx, |this, cx| {
                    if event.pressed_button == Some(MouseButton::Left) {
                        resize(this, event, window, cx);
                        cx.stop_propagation();
                    } else {
                        // A lost mouse-up must never contribute one last resize.
                        finish(this, cx);
                    }
                });
            });
            let release = current.clone();
            window.on_mouse_event(move |event: &gpui::MouseUpEvent, phase, _, cx| {
                if phase == gpui::DispatchPhase::Capture && event.button == MouseButton::Left {
                    if let Some(view) = release(cx) {
                        view.update(cx, finish);
                    }
                }
            });
            // A fresh press elsewhere cannot resume an interrupted gesture.
            window.on_mouse_event(move |event: &MouseDownEvent, phase, _, cx| {
                if phase == gpui::DispatchPhase::Capture && event.button == MouseButton::Left {
                    if let Some(view) = current(cx) {
                        view.update(cx, finish);
                    }
                }
            });
        },
    )
    .absolute()
    .size_0()
}

/// getSidebarLimits (components/ui/sidebar-resizable-panel.tsx). With navigation the panel also holds
/// the 72px rail.
pub use jubbio_ui::resizable::{maximum, minimum, preferred};

impl HomeView {
    /// settings.appearance.navigationLayout; anything but "vertical" is the horizontal default.
    /// `JUBBIO_NAV=vertical|horizontal` overrides it (screenshots, tests).
    pub fn nav_vertical(&self) -> bool {
        if let Ok(forced) = std::env::var("JUBBIO_NAV") {
            return forced == "vertical";
        }
        self.display_me()
            .and_then(|me| {
                me.settings
                    .pointer("/appearance/navigationLayout")
                    .and_then(|v| v.as_str().map(str::to_owned))
            })
            .as_deref()
            == Some("vertical")
    }

    pub(crate) fn panel_width(&self, window_width: f32, vertical: bool, on_server: bool) -> f32 {
        if self.shell.vertical != Some(vertical) {
            return preferred(window_width, vertical);
        }
        let (min, max) = (minimum(window_width, vertical), maximum(window_width, vertical));
        let ratio = if on_server {
            self.shell.server_ratio
        } else {
            self.shell.home_ratio
        };
        match ratio {
            Some(ratio) => (window_width * ratio).clamp(min, max.max(min)),
            None => preferred(window_width, vertical),
        }
    }

    pub(crate) fn finish_sidebar_resize(&mut self, cx: &mut Context<Self>) {
        if self.shell.drag.take().is_some() {
            cx.notify();
        }
    }

    fn set_panel_width(
        &mut self,
        width: f32,
        window_width: f32,
        vertical: bool,
        on_server: bool,
        cx: &mut Context<Self>,
    ) {
        let (min, max) = (minimum(window_width, vertical), maximum(window_width, vertical));
        let ratio = width.clamp(min, max.max(min)) / window_width.max(1.0);
        if on_server {
            self.shell.server_ratio = Some(ratio);
        } else {
            self.shell.home_ratio = Some(ratio);
        }
        cx.notify();
    }

    /// Navigation, sidebar, resize handle and content for the home screen.
    pub fn compose_shell(
        &mut self,
        sidebar: AnyElement,
        content: AnyElement,
        members: Option<AnyElement>,
        on_server: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        self.compose_shell_opts(sidebar, content, members, on_server, false, window, cx)
    }

    /// Like `compose_shell`, but `full_width` drops the content sidebar panel (and its resize
    /// handle), matching React's full-width pages (`DiscoverPage`) that have no left content
    /// sidebar. The 72px navigation rail is kept in vertical layout; in horizontal layout the
    /// navigation lives in the bottom bar, so the content simply fills the whole body.
    #[allow(clippy::too_many_arguments)]
    pub fn compose_shell_opts(
        &mut self,
        sidebar: AnyElement,
        content: AnyElement,
        members: Option<AnyElement>,
        on_server: bool,
        full_width: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let shell = self.compose_shell_inner(sidebar, content, members, on_server, full_width, window, cx);
        // behind the settings panel the page does not change with its scroll: replay it
        static OFF: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
        let off = *OFF.get_or_init(|| std::env::var_os("JUBBIO_NO_FREEZE").is_some());
        if self.settings_overlay_open() && !off { self.freeze_shell(shell, cx) } else { shell }
    }

    #[allow(clippy::too_many_arguments)]
    fn compose_shell_inner(
        &mut self,
        sidebar: AnyElement,
        content: AnyElement,
        members: Option<AnyElement>,
        on_server: bool,
        full_width: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let vertical = self.nav_vertical();
        if full_width || self.shell.vertical != Some(vertical)
            || self.shell.drag.as_ref().is_some_and(|drag| drag.on_server != on_server)
        {
            self.shell.drag = None;
        }
        if self.shell.vertical != Some(vertical) {
            self.shell.vertical = Some(vertical);
            self.shell.home_ratio = None;
            self.shell.server_ratio = None;
        }
        let window_width = f32::from(window.viewport_size().width);
        let panel_width = self.panel_width(window_width, vertical, on_server);
        let dragging = self.shell.drag.is_some();
        let line = alpha(Theme::border_strong(), 0.6);

        // Full-width pages (React `DiscoverPage`): no content sidebar panel. Keep the 72px rail in
        // vertical layout; in horizontal layout the navigation is in the bottom bar, so `left` is
        // empty and the content fills the whole body.
        let left = if full_width {
            let _ = sidebar;
            if vertical {
                div()
                    .flex_none()
                    .h_full()
                    .flex()
                    .bg(Theme::surface_base())
                    .child(self.panes(cx).rail())
                    .into_any_element()
            } else {
                div().flex_none().h_full().into_any_element()
            }
        } else {
            let frame = div()
                .flex_1()
                .min_w_0()
                .h_full()
                .when(vertical, |d| {
                    d.rounded_tl(px(12.0))
                        .border_t_1()
                        .border_l_1()
                        .border_color(line)
                        .overflow_hidden()
                })
                .when(!vertical && !on_server, |d| d.border_t_1().border_color(line))
                .child(sidebar);
            let mut left = div()
                .relative()
                .w(px(panel_width))
                .h_full()
                .flex_none()
                .flex()
                .bg(Theme::surface_base())
                .when(vertical, |d| d.child(self.panes(cx).rail()))
                .child(frame);
            // React `absolute bottom-4 left-3 right-3`: the user panel spans the navigation rail
            // and the sidebar, not just the sidebar.
            if vertical {
                left = left.child(
                    div()
                        .absolute()
                        .bottom(px(16.0))
                        .left(px(12.0))
                        .w(px(panel_width - 24.0))
                        .child(self.user_panel(cx)),
                );
            }
            left.into_any_element()
        };

        // ResizableHandle withHandle: a 2px line with a wide hit area and a grip in the middle.
        let active = if on_server && !vertical {
            tw::blue_500()
        } else {
            Theme::accent_primary()
        };
        let hover = if on_server {
            Theme::interactive_active()
        } else {
            Theme::surface_inset()
        };
        let handle = div()
            .id("sidebar-handle")
            .debug_selector(|| "sidebar-handle".into())
            .group("sidebar-handle")
            .absolute()
            .top_0()
            .left(px(panel_width - 3.0))
            .w(px(8.0))
            .h_full()
            .cursor(CursorStyle::ResizeLeftRight)
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, event: &MouseDownEvent, window, cx| {
                    window.prevent_default();
                    cx.stop_propagation();
                    this.shell.drag = Some(SidebarDrag {
                        offset: f32::from(event.position.x) - panel_width,
                        on_server,
                    });
                    cx.notify();
                }),
            )
            .child(
                div()
                    .absolute()
                    .left(px(3.0))
                    .top_0()
                    .w(px(2.0))
                    .h_full()
                    .when(dragging, |d| d.bg(active))
                    .when(!dragging, |d| d.group_hover("sidebar-handle", |s| s.bg(hover))),
            )
            .child(
                div()
                    .absolute()
                    .left(px(-2.0))
                    .top_0()
                    .h_full()
                    .flex()
                    .items_center()
                    .child(
                        div()
                            .w(px(12.0))
                            .h(px(16.0))
                            .flex()
                            .items_center()
                            .justify_center()
                            .rounded(px(2.0))
                            .border_1()
                            .border_color(Theme::border())
                            .bg(Theme::surface_overlay())
                            .child(icon("icons/lucide-grip-vertical.svg", 10.0, Theme::text_secondary())),
                    ),
            );

        let body = div()
            .relative()
            .flex_1()
            .min_h_0()
            .w_full()
            .flex()
            .bg(Theme::surface_base())
            .when(dragging, |d| d.cursor(CursorStyle::ResizeLeftRight))
            .when(!full_width, |body| body.child(resize_events(
                cx,
                |view| view.shell.drag.is_some(),
                move |this, event, window, cx| {
                    if let Some(drag) = &this.shell.drag {
                        let width = f32::from(window.viewport_size().width);
                        this.set_panel_width(f32::from(event.position.x) - drag.offset, width, vertical, on_server, cx);
                    }
                },
                Self::finish_sidebar_resize,
            )))
            .child(left)
            .child(
                // The shell owns the page frame. Full-width pages must not add a second border.
                div()
                    .flex_1()
                    .min_w_0()
                    .h_full()
                    .flex()
                    .border_t_1()
                    .border_color(line)
                    .when(full_width && vertical, |frame| {
                        frame.rounded_tl(px(12.0)).border_l_1().overflow_hidden()
                    })
                    .child(content)
                    .children(members),
            )
            .when(!full_width, |d| d.child(handle))
            .children(self.journey_layer(true, window, cx));

        div()
            .size_full()
            .flex()
            .flex_col()
            .child(body)
            .when(!vertical, |d| d.child(self.bottom_bar(cx)))
            .into_any_element()
    }

    /// `BottomNavBar` (BottomNavigationBar, horizontal layout): `h-16 bg-surface-raised border-t`, the
    /// profile at the left and the navigation tiles centred.
    fn bottom_bar(&mut self, cx: &mut Context<Self>) -> AnyElement {
        use crate::ui::SimpleTooltip;
        use crate::voice::VoiceStatus;
        let (name, handle, avatar) = self
            .display_me()
            .map(|me| {
                (
                    me.display_name
                        .clone()
                        .filter(|name| !name.is_empty())
                        .unwrap_or_else(|| me.username.clone()),
                    format!("@{}", me.username),
                    me.avatar_url.clone(),
                )
            })
            .unwrap_or_default();
        let face = self.avatar(avatar.as_deref(), &name, 36.0, 14.0, cx);
        let face = crate::profile_effects::avatar(self.data().map_or(0, |d| d.me.id), 36.0, face, true);
        let strip = self.rail_strip(cx);

        // `ProfileHeader`: `hasVoiceSession` (the right area shows the room), `isInVoiceChannel` (joined), `isConnecting`.
        let status = self.voice.status;
        let in_voice = status != VoiceStatus::Idle;
        let joined = status == VoiceStatus::Joined;
        let connecting = matches!(status, VoiceStatus::Joining | VoiceStatus::Reconnecting);
        let muted = self.voice.self_mute || self.voice.self_deaf;
        let deafened = self.voice.self_deaf;
        let ptt = self.voice.ptt_mode() && joined;
        let ptt_active = ptt && self.voice.ptt_active;

        // control-base / control-border of the user panel buttons
        let control_base = mix(Theme::surface_inset(), tw::black(), 0.25);
        let control_alt = mix(Theme::surface_inset(), tw::black(), 0.15);
        let control_border = mix(Theme::border_strong(), tw::black(), 0.10);
        let red_fill = alpha(Theme::danger(), 0.2);
        let red_soft = alpha(Theme::danger(), 0.1);
        let hover_fill = alpha(Theme::surface_inset(), 0.6);

        // The idle controls of the left side: mic + device chevron, deafen, settings (`profile-idle-controls`).
        let idle_key = move |id: &'static str, path: &'static str, tone: gpui::Rgba, active: bool, split: bool| {
            div()
                .id(id)
                .size(px(36.0))
                .flex_none()
                .flex()
                .items_center()
                .justify_center()
                .rounded(px(6.0))
                .when(split, |d| d.rounded_r(px(0.0)).border_y_1().border_l_1())
                .when(!split, |d| d.border_1())
                .border_color(if active { red_fill } else { control_border })
                .bg(if active { red_fill } else { control_base })
                .hover(move |s| s.bg(if active { red_fill } else { hover_fill }))
                .cursor_pointer()
                .child(icon(path, 20.0, tone))
        };
        let left_controls = (!in_voice).then(|| {
            let chevron = div()
                .id("bar-mic-menu")
                .relative()
                .w(px(20.0))
                .h(px(36.0))
                .flex_none()
                .flex()
                .items_center()
                .justify_center()
                .rounded_r(px(6.0))
                .border_y_1()
                .border_r_1()
                .border_color(if muted { red_fill } else { control_border })
                .bg(if muted { red_soft } else { control_alt })
                .hover(move |s| s.bg(if muted { red_fill } else { hover_fill }))
                .cursor_pointer()
                .on_click(cx.listener(|this, _, window, cx| this.open_voice_device_menu(window, cx)))
                .child(crate::ui::anchor::probe("voice-device-menu"))
                .child(icon("icons/lucide-chevron-down.svg", 14.0, if muted { Theme::danger() } else { Theme::text_tertiary() }));
            div()
                .flex()
                .items_center()
                .gap(px(4.0))
                .child(
                    div()
                        .flex()
                        .child(
                            idle_key(
                                "bar-mic",
                                if muted { "icons/jubbio-microphone-bold-muted-20.svg" } else { "icons/solar-microphone-bold.svg" },
                                if muted { Theme::danger() } else { Theme::text_secondary() },
                                muted,
                                true,
                            )
                            .on_click(cx.listener(|this, _, _, cx| this.toggle_self_mute(cx))),
                        )
                        .child(chevron),
                )
                .child(
                    idle_key(
                        "bar-deafen",
                        if deafened { "icons/jubbio-headphone-off.svg" } else { "icons/jubbio-headphone.svg" },
                        if deafened { Theme::danger() } else { Theme::text_secondary() },
                        deafened,
                        false,
                    )
                    .on_click(cx.listener(|this, _, _, cx| this.toggle_self_deaf(cx))),
                )
                .child(
                    div()
                        .id("bar-settings")
                        .size(px(36.0))
                        .flex_none()
                        .flex()
                        .items_center()
                        .justify_center()
                        .rounded(px(6.0))
                        .border_1()
                        .border_color(control_border)
                        .bg(control_base)
                        .cursor_pointer()
                        .hover(|s| s.bg(alpha(Theme::surface_inset(), 0.6)))
                        .relative()
                        .when(self.stores.fuel_attention, |el| el.child(crate::user_settings::settings_indicator()))
                        .on_click(cx.listener(|this, _, _, cx| this.open_settings(cx)))
                        .child(icon("icons/solar-settings-bold.svg", 20.0, Theme::text_secondary())),
                )
                .into_any_element()
        });

        // The right side while a voice session exists (`bottom-nav-voice-details`): the room and its timer, share / leave, and
        // the four keys in one bordered group (`bottom-nav-voice-controls`).
        let details = in_voice.then(|| {
            let channel = self
                .voice
                .channel_name
                .clone()
                .filter(|name| !name.is_empty())
                .unwrap_or_else(|| crate::i18n::tr("app.voicePanel.voiceChannel").to_owned());
            let elapsed = self.voice.connected_at.map_or(0, |at| at.elapsed().as_secs());
            let (hours, minutes, seconds) = (elapsed / 3600, elapsed / 60 % 60, elapsed % 60);
            let timer = if self.voice.connected_at.is_none() {
                String::new()
            } else if hours > 0 {
                format!("{hours:02}:{minutes:02}:{seconds:02}")
            } else {
                format!("{minutes:02}:{seconds:02}")
            };
            let sharing = self.voice.screen_active();
            let noise = self.voice.prefs.noise_suppression;

            let room = div()
                .id("bar-voice-room")
                .group("bar-voice-room")
                .w_full()
                .min_w_0()
                .flex()
                .items_center()
                .justify_center()
                .gap(px(6.0))
                .cursor_pointer()
                .simple_tooltip(
                    "bar-voice-room-tip",
                    crate::i18n::format("profileHeader.goToChannel", &[("channel", &channel)]),
                )
                .on_click(cx.listener(|this, _, _, cx| this.open_voice_media(cx)))
                .child(
                    div()
                        .min_w_0()
                        .truncate()
                        .text_size(px(12.0))
                        .line_height(px(16.0))
                        .font(crate::theme::inter(FontWeight::SEMIBOLD))
                        .text_color(Theme::text_primary())
                        .group_hover("bar-voice-room", |s| s.text_color(Theme::accent_primary_text()))
                        .child(SharedString::from(channel.clone())),
                )
                .child(
                    div()
                        .flex_none()
                        .text_size(px(10.0))
                        .line_height(px(15.0))
                        .font(crate::theme::tabular(crate::theme::inter(FontWeight::MEDIUM)))
                        .text_color(Theme::text_muted())
                        .child(SharedString::from(timer)),
                );

            // `voiceActions`: two 18px chips, "Paylaş" / "Durdur" and "Çık".
            let chip = |id: &'static str, fill: gpui::Rgba, hover: gpui::Rgba| {
                div()
                    .id(id)
                    .h(px(18.0))
                    .flex_none()
                    .flex()
                    .items_center()
                    .justify_center()
                    .gap(px(4.0))
                    .px(px(6.0))
                    .py(px(2.0))
                    .rounded(px(4.0))
                    .text_size(px(11.0))
                    .line_height(px(16.0))
                    .bg(fill)
                    .when(connecting, |d| d.opacity(0.5).cursor_not_allowed())
                    .when(!connecting, |d| d.cursor_pointer().hover(move |s| s.bg(hover)))
            };
            let share_tone = if sharing { tw::green_300() } else { Theme::text_secondary() };
            let share = chip(
                "bar-voice-share",
                if sharing { alpha(tw::green_600(), 0.6) } else { alpha(Theme::surface_inset(), 0.6) },
                if sharing { alpha(tw::green_500(), 0.8) } else { alpha(Theme::surface_inset(), 0.8) },
            )
            .text_color(share_tone)
            .simple_tooltip(
                "bar-voice-share-tip",
                crate::i18n::tr(if sharing { "profileHeader.stopScreenShare" } else { "profileHeader.shareScreen" }),
            )
            .child(icon("icons/solar-screencast-bold-duotone.svg", 14.0, share_tone))
            .child(crate::i18n::tr(if sharing { "profileHeader.stop" } else { "profileHeader.share" }))
            .when(!connecting, |d| d.on_click(cx.listener(|this, _, _, cx| this.toggle_voice_video(true, cx))));
            let active = self.voice.social.is_some();
            let social = chip(
                "bar-voice-social",
                if active { alpha(tw::green_600(), 0.6) } else { alpha(Theme::surface_inset(), 0.6) },
                if active { alpha(tw::green_500(), 0.8) } else { alpha(Theme::surface_inset(), 0.8) },
            )
            .simple_tooltip("bar-voice-social-tip", self.social_toggle_label())
            .child(icon("icons/solar-box-minimalistic-bold-duotone.svg", 16.0, if active { tw::green_300() } else { Theme::text_secondary() }))
            .when(!connecting, |d| d.on_click(cx.listener(|this, _, window, cx| this.toggle_social(window, cx))));
            let leave = chip("bar-voice-leave", alpha(tw::red_600(), 0.6), alpha(tw::red_500(), 0.8))
                .text_color(tw::red_300())
                .simple_tooltip("bar-voice-leave-tip", crate::i18n::tr("profileHeader.leaveVoice"))
                .child(icon("icons/solar-logout-2-bold-duotone.svg", 12.0, tw::red_300()))
                .child(crate::i18n::tr("profileHeader.leave"))
                .when(!connecting, |d| d.on_click(cx.listener(|this, _, _, cx| this.leave_voice(cx))));

            // The group's keys are 36 x 40, transparent, a hairline-free hover fill; muted keys take a red wash, the
            // push-to-talk key the accent one (`.bottom-nav-voice-controls button[data-voice-state]`).
            let key = move |id: &'static str, path: &'static str, size: f32, tone: gpui::Rgba, state: u8, off: bool| {
                div()
                    .id(id)
                    .relative()
                    .w(px(36.0))
                    .h(px(40.0))
                    .flex_none()
                    .flex()
                    .items_center()
                    .justify_center()
                    .bg(match state {
                        1 => gpui::Rgba { a: 0.08, ..tw::red_400() },
                        2 => Theme::accent_subtle(),
                        _ => gpui::rgba(0),
                    })
                    .when(off, |d| d.opacity(0.5).cursor_not_allowed())
                    .when(!off, |d| {
                        d.cursor_pointer().hover(move |s| {
                            s.bg(match state {
                                1 => gpui::Rgba { a: 0.18, ..tw::red_400() },
                                2 => Theme::accent_subtle(),
                                _ => Theme::surface_inset(),
                            })
                        })
                    })
                    .child(icon(path, size, tone))
            };
            let mic_state = if ptt_active { 2 } else if muted { 1 } else { 0 };
            let mic = key(
                "bar-voice-mic",
                if muted { "icons/jubbio-microphone-bold-muted-20.svg" } else { "icons/solar-microphone-bold.svg" },
                20.0,
                if ptt_active {
                    Theme::accent_primary_text()
                } else if muted {
                    tw::red_400()
                } else {
                    Theme::text_secondary()
                },
                mic_state,
                connecting || (ptt && !ptt_active),
            )
            .when(!(connecting || ptt), |d| d.on_click(cx.listener(|this, _, _, cx| this.toggle_self_mute(cx))));
            let chevron = key(
                "bar-voice-device",
                "icons/lucide-chevron-down.svg",
                16.0,
                if ptt_active {
                    Theme::accent_primary_text()
                } else if muted {
                    tw::red_400()
                } else {
                    Theme::text_secondary()
                },
                0,
                false,
            )
            .child(crate::ui::anchor::probe("voice-device-menu"))
            .on_click(cx.listener(|this, _, window, cx| this.open_voice_device_menu(window, cx)));
            let deafen = key(
                "bar-voice-deafen",
                if deafened { "icons/jubbio-headphone-off.svg" } else { "icons/jubbio-headphone.svg" },
                20.0,
                if deafened { tw::red_400() } else { Theme::text_secondary() },
                if deafened { 1 } else { 0 },
                connecting,
            )
            .when(!connecting, |d| d.on_click(cx.listener(|this, _, _, cx| this.toggle_self_deaf(cx))));
            let noise_key = joined.then(|| {
                key(
                    "bar-voice-noise",
                    "icons/solar-soundwave-bold.svg",
                    19.0,
                    if noise { Theme::accent_primary_text() } else { Theme::text_secondary() },
                    if noise { 2 } else { 0 },
                    false,
                )
                .simple_tooltip("bar-voice-noise-tip", crate::i18n::tr("voice.noiseSuppression"))
                .child(crate::ui::anchor::probe("bar-voice-noise"))
                .on_click(cx.listener(|this, _, _, cx| {
                    this.voice.noise_open = !this.voice.noise_open;
                    cx.notify();
                }))
            });
            let group = div()
                .flex()
                .flex_none()
                .items_center()
                .h(px(42.0))
                .rounded(px(6.0))
                .border_1()
                .border_color(alpha(Theme::border_default(), 0.5))
                .bg(alpha(Theme::surface_inset(), 0.3))
                .overflow_hidden()
                .child(mic)
                .child(chevron)
                .child(deafen)
                .children(noise_key);
            let card = self.voice_noise_popover("bar-voice-noise", cx);
            div()
                .flex()
                .items_center()
                .gap(px(8.0))
                .min_w_0()
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(4.0))
                        .min_w_0()
                        .max_w(px(144.0))
                        .child(room)
                        .child(div().flex().items_center().gap(px(6.0)).child(share).child(social).child(leave)),
                )
                .child(group)
                .children(card)
                .into_any_element()
        });

        div()
            .relative()
            .w_full()
            .h(px(64.0))
            .flex_none()
            .flex()
            .items_center()
            .justify_center()
            // the centre keeps clear of both sides: the profile with its keys on the left, the room area on the right
            .px(px(if in_voice { 330.0 } else { 340.0 }))
            .bg(Theme::surface_raised())
            .border_t_1()
            .border_color(Theme::border_default())
            .child(
                div()
                    .absolute()
                    .left(px(8.0))
                    .top(px(14.0))
                    .h(px(36.0))
                    .flex()
                    .items_center()
                    .gap(px(8.0))
                    .child(
                        div()
                            .id("bar-profile")
                            .relative()
                            .rounded(px(8.0))
                            .when(self.menu_open && self.user_menu_state.anchor == Some(("profile-header", false)), |d| d.bg(alpha(Theme::surface_inset(), 0.3)))
                            .hover(|d| d.bg(alpha(Theme::surface_inset(), 0.3)))
                            .h_full()
                            .px(px(8.0))
                            .flex()
                            .items_center()
                            .gap(px(12.0))
                            .cursor_pointer()
                            .child(crate::ui::anchor::probe("profile-header"))
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.toggle_user_menu("profile-header", false, window, cx);
                            }))
                            .child(face)
                            .child(
                                div()
                                    .flex()
                                    .flex_col()
                                    .justify_center()
                                    .child(
                                        div()
                                            .max_w(px(100.0))
                                            .truncate()
                                            .text_size(px(13.0))
                                            // pinned like the friend cards (20px / 16px rows): GPUI's default leading opens a gap
                                            .line_height(px(20.0))
                                            .font(crate::theme::inter(FontWeight::MEDIUM))
                                            .text_color(Theme::text_secondary())
                                            .child(SharedString::from(name)),
                                    )
                                    .child(
                                        div()
                                            .max_w(px(80.0))
                                            .truncate()
                                            .text_size(px(12.0))
                                            .line_height(px(16.0))
                                            .text_color(Theme::text_tertiary())
                                            .child(SharedString::from(handle)),
                                    ),
                            ),
                    )
                    .children(left_controls),
            )
            .children(details.map(|details| div().absolute().right(px(12.0)).top_0().h_full().flex().items_center().min_w_0().child(details)))
            .child(strip)
            .into_any_element()
    }
}
