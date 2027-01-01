use super::*;
use crate::{
    profile_theme::{Palette, RowStyle},
    theme::{alpha, tw},
    ui::{anchor, icon, SimpleTooltip},
};
use gpui::{
    anchored, canvas, deferred, div, img, point, prelude::*, px, AnyElement, Bounds, Corner, FontWeight, MouseButton,
    ObjectFit, SharedString,
};

fn tr(key: &'static str) -> SharedString {
    crate::i18n::tr(key).into()
}
fn separator(line: gpui::Rgba) -> gpui::Div {
    crate::ui::Separator::horizontal().color(line).into_div()
}

fn status_image(value: i64, size: f32) -> gpui::Img {
    img(match value {
        1 => "presence/online-small.png",
        2 => "presence/dnd-small.png",
        3 => "presence/idle-small.png",
        _ => "presence/offline-small.png",
    })
    .size(px(size))
    .object_fit(ObjectFit::Contain)
    .flex_none()
}
fn row(
    id: impl Into<SharedString>,
    title: SharedString,
    description: Option<SharedString>,
    style: RowStyle,
) -> gpui::Stateful<gpui::Div> {
    div()
        .id(id.into())
        .relative()
        .w_full()
        .flex_none()
        .min_h(px(48.0))
        .when(crate::i18n::rtl(), |d| d.flex_row_reverse())
        .px(px(12.0))
        .py(px(10.0))
        .flex()
        .items_center()
        .gap(px(12.0))
        .rounded(px(6.0))
        .cursor_pointer()
        .hover(move |s| s.bg(style.hover))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .child(
                    div()
                        .text_size(px(14.0))
                        .line_height(px(20.0))
                        .font(crate::theme::inter(FontWeight::MEDIUM))
                        .text_color(style.ink)
                        .when(crate::i18n::content_rtl(title.as_ref()), |d| d.text_right())
                        .truncate()
                        .child(title),
                )
                .children(description.map(|d| {
                    div()
                        .text_size(px(11.0))
                        .line_height(px(16.0))
                        .text_color(style.desc)
                        .when(crate::i18n::content_rtl(d.as_ref()), |d| d.text_right())
                        .truncate()
                        .child(d)
                })),
        )
}

mod profile;
mod submenus;

fn account_badge(id: String, count: u64, label: String) -> gpui::Stateful<gpui::Div> {
    div()
        .id(SharedString::from(id.clone()))
        .flex_none()
        .rounded_full()
        .shadow_lg()
        .simple_tooltip(format!("{id}-tip"), label)
        .debug_selector(move || id)
        .child(crate::ui::UnreadBadge::mention(count).cap(99))
}

impl HomeView {
    fn account_avatar(&mut self, account: &crate::store::Account, trigger: bool, cx: &mut Context<Self>) -> AnyElement {
        let size = if trigger { 24.0 } else { 32.0 };
        let face = if let Some(url) = account.avatar_url.as_deref().filter(|url| !url.is_empty()) {
            self.avatar_animated(Some(url), &account.username, size, if trigger { 10.0 } else { 12.0 }, cx)
        } else {
            let initial = account.username.chars().next().unwrap_or('?').to_uppercase().to_string();
            div()
                .size(px(size))
                .flex_none()
                .rounded_full()
                .flex()
                .items_center()
                .justify_center()
                .when(trigger, |d| {
                    d.bg(Theme::surface_overlay())
                        .text_color(Theme::text_secondary())
                        .font(crate::theme::inter(FontWeight::SEMIBOLD))
                        .text_size(px(10.0))
                })
                .when(!trigger, |d| {
                    d.bg(gpui::linear_gradient(
                        135.0,
                        gpui::linear_color_stop(tw::slate_600(), 0.0),
                        gpui::linear_color_stop(tw::slate_700(), 1.0),
                    ))
                    .text_color(Theme::text_primary())
                    .font(crate::theme::inter(FontWeight::MEDIUM))
                    .text_size(px(12.0))
                })
                .child(initial)
                .into_any_element()
        };
        let face = if trigger {
            face
        } else {
            div()
                .relative()
                .size(px(size))
                .flex_none()
                .child(
                    div()
                        .absolute()
                        .left(px(-2.0))
                        .top(px(-2.0))
                        .size(px(size + 4.0))
                        .rounded_full()
                        .bg(Theme::border_default()),
                )
                .child(face)
                .into_any_element()
        };
        crate::profile_effects::avatar(account.user_id, size, face, false)
    }

    fn user_menu_actions(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let palette = Palette::new(self.data().and_then(|d| d.me.profile_theme.as_deref()));
        // The actions sit at the bottom of the card; React samples the gradient there, not at the
        // banner. The shared palette owns the themed/app fallbacks for every tone.
        let style = palette.row_style(0.9);
        let key_bg = palette.key_bg();
        let key_line = palette.line;
        let line = palette.line_soft;
        let soft = palette.secondary();
        let me = self.data().map(|d| d.me.id);
        let unread_total = if self.user_menu_state.account_busy { None } else { self.menu_unread_total() };
        let first_account = self
            .user_menu_state
            .accounts
            .iter()
            .find(|a| Some(a.user_id) != me)
            .cloned();
        let account_picture = if let Some(account) = first_account {
            self.account_avatar(&account, true, cx)
        } else {
            icon("icons/solar-users-group-two-rounded-bold-duotone.svg", 24.0, soft).into_any_element()
        };
        let current = STATUSES.iter().find(|s| s.0 == self.status).unwrap_or(&STATUSES[3]);
        let action_row = |id: &'static str, title, description, image: AnyElement, active| {
            row(id, title, Some(description), style)
                .when(active, |r| r.bg(style.hover))
                .child(
                    div()
                        .absolute()
                        .when(crate::i18n::rtl(), |d| d.right(px(12.0)))
                        .when(!crate::i18n::rtl(), |d| d.left(px(12.0)))
                        .top(gpui::relative(0.5))
                        .mt(px(-12.0))
                        .child(image),
                )
                .when(crate::i18n::rtl(), |d| d.pr(px(48.0)))
                .when(!crate::i18n::rtl(), |d| d.pl(px(48.0)))
        };
        let trigger = |id: &'static str, title, description, image: AnyElement, sub: Submenu| {
            let active = self.user_menu_state.sub == Some(sub)
                || (self.user_menu_state.keyboard
                    && self.user_menu_state.menu_focus == if sub == Submenu::Status { 0 } else { 2 });
            action_row(id, title, description, image, active)
                .when(sub == Submenu::Status, |r| {
                    r.when(!active, |r| r.bg(key_bg)).border_1().border_color(key_line)
                })
                .child(anchor::probe(id))
                .on_hover(cx.listener(move |this, over, window, cx| {
                    this.submenu_hover(Some(sub), *over, cx);
                    if *over && this.user_menu_state.sub != Some(sub) {
                        this.user_menu_state.sub = Some(sub);
                        this.status_open = sub == Submenu::Status;
                        cx.notify();
                        // Queue the refresh outside drawing. request_animation_frame() reads
                        // current_view(), which panics when called from a mouse-event callback.
                        window.on_next_frame(|window, _| window.refresh());
                    }
                }))
                .on_mouse_move(cx.listener(move |this, event: &gpui::MouseMoveEvent, _, cx| {
                    if event.pressed_button.is_none() && (this.user_menu_state.trigger_hovered != Some(sub) || this.user_menu_state.keyboard) {
                        this.submenu_hover(Some(sub), true, cx);
                        this.user_menu_state.keyboard = false;
                        this.user_menu_state.sub = Some(sub);
                        this.status_open = sub == Submenu::Status;
                        cx.notify();
                    }
                }))
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.user_menu_state.sub = Some(sub);
                    this.status_open = sub == Submenu::Status;
                    cx.notify();
                }))
        };
        let presence = trigger(
            "self-status-trigger",
            tr(current.2),
            tr(current.3),
            status_image(self.status, 24.0).into_any_element(),
            Submenu::Status,
        );
        let settings = action_row(
            "self-settings",
            tr("userProfileMenu.userSettings"),
            tr("userProfileMenu.userSettingsDesc"),
            div()
                .relative()
                .size(px(24.0))
                .child(icon("icons/solar-settings-bold-duotone.svg", 24.0, soft))
                .when(self.stores.fuel_attention, |el| el.child(crate::user_settings::settings_indicator()))
                .into_any_element(),
            self.user_menu_state.keyboard && self.user_menu_state.sub.is_none() && self.user_menu_state.menu_focus == 1,
        )
        .on_hover(cx.listener(|this, over, window, cx| {
            if *over {
                this.user_menu_state.sub = None;
                this.reset_submenu_hover();
                this.status_open = false;
                cx.notify();
                window.on_next_frame(|window, _| window.refresh());
            }
        }))
        .on_click(cx.listener(|this, _, window, cx| {
            this.close_user_menu(window, cx);
            this.open_settings(cx);
        }));
        let accounts = trigger(
            "self-accounts-trigger",
            tr("userProfileMenu.switchAccount"),
            tr("userProfileMenu.switchAccountDesc"),
            account_picture,
            Submenu::Accounts,
        )
        .py(px(12.0))
        .gap(px(8.0))
        .when(crate::i18n::rtl(), |d| d.pr(px(44.0)))
        .when(!crate::i18n::rtl(), |d| d.pl(px(44.0)))
        .when_some(unread_total, |row, (count, label)| {
            row.child(account_badge("account-unread-total".into(), count, label))
        });
        let actions = div()
            .p(px(10.0))
            .flex()
            .flex_col()
            .gap(px(10.0))
            .flex_none()
            .child(presence)
            .child(
                div()
                    .rounded(px(6.0))
                    .overflow_hidden()
                    .border_1()
                    .border_color(key_line)
                    .bg(key_bg)
                    .child(settings.rounded(px(0.0)).rounded_t(px(5.0)))
                    .child(separator(line).mx(px(12.0)))
                    .child(accounts.rounded(px(0.0)).rounded_b(px(5.0))),
            );
        let logout = if self.menu_confirm {
            row("self-logout-confirm", tr("userProfileMenu.areYouSure"), None, style)
            .bg(alpha(tw::red_500(), 0.1))
            .child(
                div()
                    .id("self-logout-yes")
                    .size(px(32.0))
                    .rounded(px(8.0))
                    .flex()
                    .items_center()
                    .justify_center()
                    .bg(alpha(tw::green_500(), 0.2))
                    .child(icon("icons/lucide-check.svg", 16.0, tw::green_400()))
                    .on_click(cx.listener(|this, _, _, cx| this.sign_out(cx))),
            )
            .child(
                div()
                    .id("self-logout-cancel")
                    .size(px(32.0))
                    .rounded(px(8.0))
                    .flex()
                    .items_center()
                    .justify_center()
                    .bg(style.hover)
                    .child(icon("icons/lucide-x.svg", 16.0, soft))
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.menu_confirm = false;
                        cx.notify();
                    })),
            )
        } else {
            row(
                "self-logout",
                tr("userProfileMenu.logout"),
                None,
                RowStyle {
                    ink: tw::red_400(),
                    desc: tw::red_400(),
                    hover: alpha(tw::red_500(), 0.2),
                },
            )
            .bg(alpha(tw::red_500(), 0.1))
                .when(crate::i18n::rtl(), |d| d.pr(px(44.0)))
                .when(!crate::i18n::rtl(), |d| d.pl(px(44.0)))
                .child(div().absolute()
                    .when(crate::i18n::rtl(), |d| d.right(px(12.0)))
                    .when(!crate::i18n::rtl(), |d| d.left(px(12.0)))
                    .top(px(14.0)).child(icon(
                    "icons/solar-logout-2-bold-duotone.svg",
                    20.0,
                    tw::red_400(),
                )))
                .on_click(cx.listener(|this, _, _, cx| {
                    this.menu_confirm = true;
                    this.user_menu_state.sub = None;
                    cx.notify();
                }))
        };
        div()
            .flex()
            .flex_col()
            .flex_none()
            .child(separator(line))
            .child(actions)
            .child(separator(line))
            .child(div().p(px(10.0)).child(logout))
            .into_any_element()
    }

    pub fn user_menu(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        if !window.is_window_hovered() || !window.is_window_active() {
            self.reset_submenu_hover();
            if !self.user_menu_state.keyboard {
                self.user_menu_state.sub = None;
                self.status_open = false;
            }
        }
        let viewport = window.viewport_size();
        let (vw, vh) = (f32::from(viewport.width), f32::from(viewport.height));
        let (key, match_width) = if self.nav_vertical() {
            ("sidebar-user-panel", true)
        } else {
            self.user_menu_state.anchor.unwrap_or(("profile-header", false))
        };
        let trigger = anchor::bounds(key).unwrap_or(Bounds::new(
            point(px(8.0), px(vh - 72.0)),
            gpui::size(px(320.0), px(48.0)),
        ));
        // In the vertical sidebar layout the panel is the shell's bottom overlay at left 12. Derive
        // its box from the layout constants: the painted surface probe trails the overlay by a few
        // pixels, which made the menu look shifted right. Full-width pages (discover/store) use the
        // centered floating panel, so they keep the probe.
        let sidebar_layout = self.nav_vertical() && f32::from(trigger.left()) < 160.0;
        let surface = if sidebar_layout {
            geometry::Rect {
                x: 12.0,
                y: f32::from(trigger.top()),
                width: (self.panel_width(vw, true, self.server.is_some()) - 24.0).max(1.0),
                height: f32::from(trigger.size.height),
            }
        } else {
            geometry::Rect {
                x: f32::from(trigger.left()),
                y: f32::from(trigger.top()),
                width: f32::from(trigger.size.width),
                height: f32::from(trigger.size.height),
            }
        };
        let geometry::Rect { x, y, width, height } =
            geometry::dropdown(surface, match_width, self.user_menu_state.card_height, (vw, vh));
        let max_height = geometry::max_height(surface, match_width, vh);
        let palette = Palette::new(self.data().and_then(|d| d.me.profile_theme.as_deref()));
        let profile = self.user_menu_profile(width - if palette.themed { 6.0 } else { 0.0 }, window, cx);
        let actions = self.user_menu_actions(cx);
        let weak = cx.entity().downgrade();
        let measure = canvas(
            move |bounds, window, cx| {
                let h = f32::from(bounds.size.height) + if palette.themed { 6.0 } else { 0.0 };
                let changed = weak.update(cx, |this, cx| {
                    if (this.user_menu_state.card_height - h).abs() > 0.5 {
                        this.user_menu_state.card_height = h;
                        cx.notify();
                        return true;
                    }
                    false
                });
                if changed.unwrap_or(false) {
                    window.on_next_frame(|window, _| window.refresh());
                }
            },
            |_, _, _, _| {},
        )
        .absolute()
        .size_full();
        let content = div()
            .relative()
            .w_full()
            .flex_none()
            .flex()
            .flex_col()
            .child(profile)
            .child(actions)
            .child(measure);
        let card = div()
            .id("self-menu-card")
            .w(px(width))
            .max_h(px(max_height))
            .overflow_y_scroll()
            .track_scroll(&self.user_menu_state.scroll)
            .rounded(px(16.0))
            .shadow_lg()
            .bg(Theme::surface_raised())
            .when(palette.themed, |d| {
                d.p(px(3.0)).bg(gpui::linear_gradient(
                    180.0,
                    gpui::linear_color_stop(palette.top, 0.0),
                    gpui::linear_color_stop(palette.bottom, 1.0),
                ))
            })
            .opacity(if height > 0.0 { 1.0 } else { 0.0 })
            .occlude()
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .on_mouse_down(MouseButton::Right, |_, _, cx| cx.stop_propagation())
            .child(
                div()
                    .rounded(px(12.0))
                    .overflow_hidden()
                    .bg(gpui::linear_gradient(
                        180.0,
                        gpui::linear_color_stop(palette.top, 0.0),
                        gpui::linear_color_stop(palette.bottom, 1.0),
                    ))
                    .child(content),
            );
        let submenu = self.user_menu_submenu(x, width, vw, vh, window, cx);
        let focus = self
            .user_menu_state
            .focus
            .get_or_insert_with(|| cx.focus_handle())
            .clone();
        div()
            .id("user-menu")
            .absolute()
            .size_full()
            .track_focus(&focus)
            .on_key_down(cx.listener(|this, event: &gpui::KeyDownEvent, window, cx| {
                this.user_menu_key(&event.keystroke.key, window, cx)
            }))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, event: &gpui::MouseDownEvent, window, cx| {
                    let other = [("sidebar-user-panel", true), ("profile-header", false)]
                        .into_iter()
                        .find(|(key, _)| anchor::bounds(key).is_some_and(|b| b.contains(&event.position)));
                    if let Some((key, match_width)) = other {
                        this.toggle_user_menu(key, match_width, window, cx);
                    } else {
                        this.close_user_menu(window, cx);
                    }
                }),
            )
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(|this, _, window, cx| this.close_user_menu(window, cx)),
            )
            .child(
                deferred(
                    anchored()
                        .position(point(px(x), px(y)))
                        .anchor(Corner::TopLeft)
                        .child(div().relative().child(card).child(jubbio_ui::occluder::probe())),
                )
                .with_priority(180),
            )
            .children(submenu)
            .child(
                canvas(
                    move |_, window, _| {
                        // The shell's bounds probes run before this overlay's prepaint. Resize and
                        // navigation-layout changes need one corrective frame, never a polling timer.
                        if anchor::bounds(key).is_some_and(|current| current != trigger) {
                            window.on_next_frame(|window, _| window.refresh());
                        }
                    },
                    |_, _, _, _| {},
                )
                .absolute()
                .size(px(0.0)),
            )
            .into_any_element()
    }
}

fn icon_button(id: impl Into<SharedString>, path: &'static str, size: f32, color: gpui::Rgba) -> gpui::Stateful<gpui::Div> {
    crate::ui::Button::frame(id.into())
        .size(px(28.0))
        .flex_none()
        .flex()
        .items_center()
        .justify_center()
        .rounded(px(6.0))
        .cursor_pointer()
        .child(icon(path, size, color))
}
