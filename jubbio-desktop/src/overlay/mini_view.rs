//! The card of the interactive overlay (see `mini.rs`): a bar to move or close it, and under it the page the application
//! shows for the server: the channel sidebar on the left, the chat on the right.
use super::view::OverlayView;
use crate::theme::{alpha, Theme};
use crate::ui::icon;
use gpui::{div, prelude::*, px, AnyElement, Context, FontWeight, MouseButton, MouseDownEvent, SharedString, Window};

const CARD_W: f32 = 1080.0;
const CARD_H: f32 = 680.0;
const BAR_H: f32 = 36.0;

impl OverlayView {
    /// The floating card, or `None` while no server is open.
    pub(super) fn mini_card(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        let home = self.home.clone();
        let name = {
            let state = home.read(cx);
            let guild = state.overlay.card.clone()?;
            state.data().and_then(|data| data.guilds.iter().find(|row| row.id == guild)).map(|row| row.name.clone()).unwrap_or_default()
        };
        // where the card stands: dragged there, else centred between the top bar and the control bar
        let viewport = window.viewport_size();
        let (vw, vh) = (f32::from(viewport.width), f32::from(viewport.height));
        let (w, h) = (CARD_W.min(vw - 48.0), CARD_H.min(vh - 216.0));
        let origin = self.card_moved.unwrap_or(super::positions::Point { x: ((vw - w) / 2.0).max(0.0), y: 104.0 + ((vh - 216.0 - h) / 2.0).max(0.0) });

        let (sidebar, content) = home.update(cx, |home, hcx| home.server_page(window, hcx));

        let bar = div()
            .id("overlay-mini-bar")
            .h(px(BAR_H))
            .flex_none()
            .flex()
            .items_center()
            .gap(px(8.0))
            .px(px(14.0))
            .cursor_grab()
            .border_b_1()
            .border_color(Theme::border_default())
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, event: &MouseDownEvent, _, cx| {
                    cx.stop_propagation();
                    this.card_drag = Some((f32::from(event.position.x) - origin.x, f32::from(event.position.y) - origin.y));
                    this.card_moved = Some(origin);
                    cx.notify();
                }),
            )
            // the grip: three dots that say the card can be moved
            .child(div().flex().gap(px(3.0)).children((0..3).map(|_| div().size(px(4.0)).rounded_full().bg(Theme::text_muted()))))
            .child(div().flex_1().min_w_0().overflow_hidden().whitespace_nowrap().text_ellipsis().text_size(px(12.0)).font(crate::theme::inter(FontWeight::MEDIUM)).text_color(Theme::text_secondary()).child(SharedString::from(name)))
            .child(
                div()
                    .id("overlay-mini-close")
                    .size(px(24.0))
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded(px(6.0))
                    .cursor_pointer()
                    .hover(|s| s.bg(Theme::interactive_hover()))
                    .child(icon("icons/lucide-x.svg", 14.0, Theme::text_secondary()))
                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.home.update(cx, |home, hcx| home.overlay_card_close(hcx));
                        cx.notify();
                    })),
            );

        // the same frames the application's shell gives them
        // the frames of the application's shell (`compose_shell`): the sidebar at the width the shell gives it, the page beside it
        let vertical = home.read(cx).nav_vertical();
        let panel = home.read(cx).panel_width(w, vertical, true);
        let line = alpha(Theme::border_strong(), 0.6);
        let side = div().w(px(panel)).h_full().flex_none().flex().child(
            div()
                .flex_1()
                .min_w_0()
                .h_full()
                .when(vertical, |d| d.rounded_tl(px(12.0)).border_t_1().border_l_1().border_color(line).overflow_hidden())
                .child(sidebar),
        );
        let main = div().flex_1().min_w_0().h_full().flex().border_t_1().border_color(line).child(content);

        Some(
            div()
                .id("overlay-mini-card")
                .absolute()
                .left(px(origin.x))
                .top(px(origin.y))
                .w(px(w))
                .h(px(h))
                .flex()
                .flex_col()
                .text_color(Theme::text_primary())
                .rounded(px(16.0))
                .border_1()
                .border_color(Theme::border_strong())
                .bg(Theme::surface_base())
                .shadow_2xl()
                .overflow_hidden()
                // a click inside the card is not a click on the empty screen
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .child(bar)
                .child(div().flex_1().min_h_0().flex().child(side).child(main))
                .into_any_element(),
        )
    }
}

impl OverlayView {
    /// The layers the application's page opens above itself, drawn in the overlay window.
    pub(super) fn page_layers(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Vec<AnyElement> {
        if self.home.read(cx).overlay.card.is_none() {
            return Vec::new();
        }
        self.home.update(cx, |home, hcx| {
            [
                home.menu_element(hcx),
                home.user_popover_layer(window, hcx),
                home.reaction_hover_layer(window, hcx),
                home.gallery_layer(window, hcx),
                home.profile_modal_layer(window, hcx),
                home.link_warning_layer(hcx),
                home.report_layer(hcx),
                home.forward_layer(hcx),
                home.reactions_dialog_layer(hcx),
                Some(home.auth_toasts(hcx)),
            ]
            .into_iter()
            .flatten()
            .collect()
        })
    }
}
