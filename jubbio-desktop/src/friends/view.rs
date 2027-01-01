//! The friends page (`home_sidebar.slint` `FriendsPage`): header with add / search, tabs, the lists
//! (friends, requests, blocked) with their cards and empty states, and the two friend dialogs.
use super::{Card, Confirm, Lists, RequestCard};
use crate::home::HomeView;
use crate::theme::{alpha, mix, tw, Theme};
use crate::ui::dialog::{dialog_body, dialog_description, dialog_footer, dialog_header, dialog_title};
use crate::ui::presence::{presence_badge, status_color};
use crate::ui::tab_pill as pill;
use crate::ui::{icon, Btn, ConfirmDialog, Dialog, Field, GifHover};
use gpui::{
    div, ease_in_out, img, prelude::*, px, uniform_list, Animation, AnimationExt, AnyElement, ClickEvent,
    Context, ElementId, FontWeight, MouseButton, MouseDownEvent, ObjectFit, SharedString, Window,
};

fn s(text: &str) -> SharedString {
    SharedString::from(text.to_owned())
}

/// Per-card hover-transition memory for the status -> username slide. Keyed by card id, holding the
/// last-rendered hover state and the instant it last changed. Lets the card tell a genuine hover
/// change (animate, in either direction) from a plain list rebuild such as a tab switch (hover is
/// unchanged, so no entry flips and nothing animates). Render-thread only, so a thread-local is
/// enough; stale ids simply linger harmlessly.
mod slide {
    use std::cell::RefCell;
    use std::collections::HashMap;
    use std::time::{Duration, Instant};

    pub const DURATION: Duration = Duration::from_millis(200);

    thread_local! {
        static STATE: RefCell<HashMap<i64, (bool, Instant)>> = RefCell::new(HashMap::new());
    }

    /// The slide phase for `id` this render: `Some(true)` animate toward username, `Some(false)`
    /// animate toward status, `None` render the settled end state (no animation element).
    pub fn phase(id: i64, hovered: bool) -> Option<bool> {
        STATE.with(|state| {
            let mut state = state.borrow_mut();
            match state.get(&id).copied() {
                // First time we see this card: record, do not animate (fresh mount / tab switch).
                None => {
                    state.insert(id, (hovered, Instant::now()));
                    None
                }
                // Hover just flipped: start the animation and remember when.
                Some((was, _)) if was != hovered => {
                    state.insert(id, (hovered, Instant::now()));
                    Some(hovered)
                }
                // Unchanged: keep animating until the window elapses, then settle.
                Some((_, since)) => (since.elapsed() < DURATION).then_some(hovered),
            }
        })
    }
}

/// Tab-switch fade gate for the friends lists, mirroring `slide::phase`. `with_animation` drives its
/// 0 -> 1 delta over DURATION by requesting an animation frame each tick, which only works if the
/// animated element KEEPS being built on the consecutive frames that follow — a gate that is true
/// for a single render would drop the `with_animation` wrapper on the very next frame and cut the
/// fade off before it is visible. So this records the instant the active tab changed and reports
/// `true` for the whole DURATION window after a switch, then settles to `false` (full opacity, no
/// animation element). A scroll / data refresh within the same tab is not a change, so it never
/// restarts the fade. Render-thread only, so a thread-local is enough.
mod fade {
    use std::cell::RefCell;
    use std::time::Instant;

    pub const DURATION: std::time::Duration = std::time::Duration::from_millis(180);

    thread_local! {
        static STATE: RefCell<Option<(String, Instant)>> = const { RefCell::new(None) };
    }

    /// Returns true while the fade should play for `tab`: from the render where the tab changed
    /// until DURATION has elapsed. Returns false on the first render (fresh mount, no animation)
    /// and once the window has passed. The timer is only (re)started when the tab actually changes,
    /// so repeated re-renders of the same tab (scroll, data refresh) keep the window counting down
    /// from the switch instant rather than replaying the fade.
    pub fn active(tab: &str) -> bool {
        STATE.with(|state| {
            let mut state = state.borrow_mut();
            match state.as_ref() {
                // First time we see this tab: record, do not animate (fresh mount / tab switch
                // from nothing).
                None => {
                    *state = Some((tab.to_owned(), Instant::now()));
                    false
                }
                // Tab just switched: start the window and remember when.
                Some((prev, _)) if prev != tab => {
                    *state = Some((tab.to_owned(), Instant::now()));
                    true
                }
                // Same tab: keep animating until the window elapses, then settle.
                Some((_, since)) => since.elapsed() < DURATION,
            }
        })
    }
}

fn circle_button(id: (&'static str, u64)) -> gpui::Stateful<gpui::Div> {
    crate::ui::Button::frame(id)
        .size(px(32.0))
        .flex_none()
        .flex()
        .items_center()
        .justify_center()
        .rounded_full()
        .cursor_pointer()
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
}

impl HomeView {
    /// The undecorated 40px portrait, before the optional 2px presence ring.
    fn card_avatar(&mut self, row: &str, url: Option<&str>, name: &str, dimmed: bool, cx: &mut Context<Self>) -> AnyElement {
        let face = self.avatar_in_row(row, url, name, 32.0, 14.0, None, cx);
        div()
            .size(px(40.0))
            .flex_none()
            .rounded_full()
            .border_4()
            .border_color(Theme::border_default())
            .bg(Theme::surface_overlay())
            .overflow_hidden()
            .flex()
            .items_center()
            .justify_center()
            .when(dimmed, |d| d.opacity(0.5))
            .child(face)
            .into_any_element()
    }

    /// One friend: avatar with presence ring and badge, name, status / activity (sliding to the user
    /// name on hover) and the message / favourite / more buttons.
    fn friend_card(&mut self, card: &Card, cx: &mut Context<Self>) -> AnyElement {
        let id = card.id;
        let group = SharedString::from(format!("fc-{id}"));
        let row_key = format!("friend-card-{id}");
        let forced = self.friends_ui.menu_friend == Some(id);

        // Like UserCard, use the decoration in place of both portrait borders.
        // The presence badge keeps its own position above either portrait.
        let effects = crate::profile_effects::visible(if card.blocked_me { 0 } else { id });
        let presence = if card.blocked_me { 0 } else { card.presence };
        let portrait = div().relative().size(px(44.)).flex().items_center().justify_center();
        let portrait = if let Some(frame) = crate::profile_effects::frame(effects, 44., crate::ui::gif::hovered(&row_key)) {
            let face = self.avatar_in_row(&row_key, card.avatar.as_deref(), &card.name, 44., 14., None, cx);
            portrait.child(gpui::uniform_scale(face, crate::profile_effects::portrait_scale(effects))).child(frame)
        } else {
            portrait
                .rounded_full()
                .border_2()
                .border_color(status_color(presence, gpui::transparent_black().into()))
                .child(self.card_avatar(&row_key, card.avatar.as_deref(), &card.name, false, cx))
        };
        let avatar = div()
            .absolute()
            .left(px(12.0))
            .top(px(8.0))
            .size(px(44.0))
            .child(portrait)
            .child(
                div()
                    .absolute()
                    .left(px(28.0))
                    .top(px(28.0))
                    .child(presence_badge(presence, card.mobile_online, 16.0, 4.0, Theme::surface_raised())),
            );

        // The "@username" row that replaces the status on hover. Stacked at top 0 on top of the
        // status line; visibility is driven by opacity (see below), not a `top` slide.
        let user_line = || {
            div()
                .absolute()
                .top_0()
                .left_0()
                .w_full()
                .h(px(20.0))
                .flex()
                .items_center()
                .truncate()
                .text_size(px(13.0))
                .line_height(px(20.0))
                .font(crate::theme::inter(FontWeight::MEDIUM))
                .text_color(Theme::text_muted())
                .child(SharedString::from(format!("@{}", card.username)))
        };
        let status = &card.status;
        let has_status = !status.text.is_empty() || status.emoji.is_some() || status.activity;
        let status_block: Option<AnyElement> = if has_status {
            let mut line = div().absolute().left_0().w_full().h(px(20.0)).flex().items_center().gap(px(4.0)).overflow_hidden();
            if status.activity {
                let (prefix, suffix) = crate::i18n::tr("member.playing").split_once("{{name}}").unwrap_or_default();
                line = line
                    .child(icon("icons/solar-gamepad-bold.svg", 14.0, tw::emerald_500()))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .truncate()
                            .text_size(px(12.0))
                            .italic()
                            .child(div().text_color(Theme::text_muted()).child(s(prefix)))
                            .child(
                                div()
                                    .font(crate::theme::inter(FontWeight::MEDIUM))
                                    .text_color(Theme::text_tertiary())
                                    .child(s(&status.activity_name)),
                            )
                            .child(div().text_color(Theme::text_muted()).child(s(suffix))),
                    );
            } else {
                if let Some(url) = status.emoji.as_deref().map(super::status::emoji_url) {
                    if let Some(picture) = self.images.get_fit(&url, 16, cx) {
                        line = line.child(img(picture).size(px(16.0)).flex_none().object_fit(ObjectFit::Contain));
                    }
                }
                line = line.child(
                    div()
                        .min_w_0()
                        .truncate()
                        .text_size(px(13.0))
                        .font(crate::theme::inter(FontWeight::MEDIUM))
                        .text_color(Theme::text_muted())
                        .child(s(&status.text)),
                );
            }
            // Slint slides the status up and the username in on hover, and back on hover-out
            // (`animate y { 200ms; ease }`). GPUI's `group_hover` applies styles instantly and a
            // positional `top` refinement through it does not take effect here, so the slide is
            // animated with GPUI's own `with_animation`, driven by the per-key hover signal
            // (`gif::hovered`, refreshed on `on_hover`).
            //
            // `with_animation` always replays its delta 0 -> 1 whenever the element is first built,
            // so animating on every render made each card replay the slide on a plain list rebuild
            // (switching tabs). `slide::phase` gates that: it animates only when THIS card's hover
            // actually flipped (and for the 200ms after), and renders the settled state statically
            // otherwise. That gives a clean tab switch (no motion) plus an animated slide in BOTH
            // directions — hover-in and hover-out. `forced` (context menu open) pins the username.
            let hovered = !forced && crate::ui::gif::hovered(&row_key);
            let phase = if forced { None } else { slide::phase(id, hovered) };
            let settled_username = forced || hovered;
            let slide = div().relative().w_full().h(px(20.0)).overflow_hidden();
            let slide = match phase {
                // Animating: `dir` is the target (true = toward username, false = toward status).
                // status: 0 -> -20 / fade 1 -> 0 toward username, and the reverse toward status.
                // username: 20 -> 0 / fade 0 -> 1 toward username, and the reverse toward status.
                Some(dir) => {
                    let status_anim = line.top_0().with_animation(
                        ElementId::Name(format!("fc-slide-status-{id}-{}", dir as u8).into()),
                        Animation::new(slide::DURATION).with_easing(ease_in_out),
                        move |el, delta| {
                            let (top, opacity) =
                                if dir { (-20.0 * delta, 1.0 - delta) } else { (-20.0 + 20.0 * delta, delta) };
                            el.top(px(top)).opacity(opacity)
                        },
                    );
                    let name_anim = user_line().with_animation(
                        ElementId::Name(format!("fc-slide-name-{id}-{}", dir as u8).into()),
                        Animation::new(slide::DURATION).with_easing(ease_in_out),
                        move |el, delta| {
                            let (top, opacity) =
                                if dir { (20.0 - 20.0 * delta, delta) } else { (20.0 * delta, 1.0 - delta) };
                            el.top(px(top)).opacity(opacity)
                        },
                    );
                    slide.child(status_anim).child(name_anim)
                }
                // Settled end state, static (no animation element), so a list rebuild never animates.
                None if settled_username => slide.child(line.top_0().opacity(0.0)).child(user_line().top_0()),
                None => slide.child(line.top_0()).child(user_line().opacity(0.0)),
            };
            Some(slide.into_any_element())
        } else {
            None
        };

        let info = div()
            .absolute()
            .left(px(72.0))
            .right(px(128.0))
            .top_0()
            .h(px(60.0))
            .flex()
            .flex_col()
            .justify_center()
            .child(
                div().flex().items_center().child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .truncate()
                        .text_size(px(14.0))
                        // GPUI's default line box is `phi()` (1.618x font size, ~22.6px at 14px),
                        // which opens a gap under the name. React's `text-sm` (14px/20px leading)
                        // has no space-y between the name and the subtitle; pin the leading to 20px
                        // and drop the flex gap so the two rows sit tight, as the DM cards do.
                        .line_height(px(20.0))
                        .font(crate::theme::inter(FontWeight::MEDIUM))
                        .text_color(Theme::text_primary())
                        .child(self.display_name(card.id, card.name.clone())),
                ),
            )
            .children(status_block)
            .when(!has_status && !card.username.is_empty(), |d| {
                d.child(
                    div()
                        .truncate()
                        .text_size(px(13.0))
                        // Match the status/username row height (20px) so the line box does not
                        // inflate under the name via GPUI's `phi()` default leading.
                        .line_height(px(20.0))
                        .font(crate::theme::inter(FontWeight::MEDIUM))
                        .text_color(Theme::text_muted())
                        .child(SharedString::from(format!("@{}", card.username))),
                )
            });

        // buttons
        let reveal = |button: gpui::Stateful<gpui::Div>, always: bool| {
            if always || forced {
                button
            } else {
                button.opacity(0.0).group_hover(group.clone(), |style| style.opacity(1.0))
            }
        };
        let blocked_marker = card.blocked_me.then(|| {
            div()
                .size(px(32.0))
                .flex_none()
                .flex()
                .items_center()
                .justify_center()
                .rounded_full()
                .bg(alpha(tw::red_500(), 0.1))
                .child(icon("icons/solar-forbidden-bold-duotone.svg", 16.0, tw::red_400()))
        });
        let message = (!card.blocked_me).then(|| {
            let can_message = card.can_message;
            reveal(
                circle_button(("fc-msg", id as u64))
                    .hover(|s| s.bg(Theme::interactive_muted()))
                    .child(icon("icons/solar-chat-round-dots-bold-duotone.svg", 18.0, Theme::text_tertiary()))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if !this.friends_ui.busy && can_message {
                            this.friends_action("open", &id.to_string(), cx);
                        }
                    })),
                false,
            )
        });
        let favorite_button = {
            let favorite = card.favorite;
            reveal(
                circle_button(("fc-fav", id as u64))
                    .when(favorite, |b| b.bg(Theme::accent_subtle()))
                    .when(!favorite, |b| b.hover(|s| s.bg(Theme::interactive_muted())))
                    .child(icon(
                        "icons/solar-star-bold-duotone.svg",
                        18.0,
                        if favorite { Theme::accent_primary_text() } else { Theme::text_tertiary() },
                    ))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if !this.friends_ui.busy {
                            this.friends_action("favorite", &id.to_string(), cx);
                        }
                    })),
                favorite,
            )
        };
        let more = reveal(
            circle_button(("fc-more", id as u64))
                .when(forced, |b| b.bg(Theme::interactive_active()))
                .when(!forced, |b| b.hover(|s| s.bg(Theme::interactive_muted())))
                .child(icon("icons/solar-menu-dots-bold.svg", 18.0, Theme::text_tertiary()))
                .on_click(cx.listener(move |this, event: &ClickEvent, window, cx| {
                    // React (UserCard): the "more" button dispatches a synthetic `contextmenu` at
                    // the click's clientX/clientY, so the menu opens AT the cursor exactly like the
                    // right-click ContextMenu — not offset from it.
                    this.open_friend_menu(id, event.position(), window, cx);
                })),
            false,
        );
        let actions = div()
            .absolute()
            .right(px(12.0))
            .top(px(14.0))
            .h(px(32.0))
            .flex()
            .items_center()
            .gap(px(4.0))
            .children(blocked_marker)
            .children(message)
            .child(favorite_button)
            .child(more);

        div()
            .id(("friend-card", id as u64))
            .group(group.clone())
            .gif_hover(row_key)
            .relative()
            .w_full()
            .h(px(60.0))
            .flex_none()
            .rounded(px(12.0))
            .cursor_pointer()
            .when(card.favorite, |d| d.bg(Theme::accent_subtle()))
            .when(!card.favorite && forced, |d| d.bg(Theme::interactive_muted()))
            .when(!card.favorite && !forced, |d| d.hover(|s| s.bg(Theme::interactive_muted())))
            .on_click(cx.listener(move |this, _, _, cx| {
                if !this.friends_ui.busy {
                    this.friends_action("open", &id.to_string(), cx);
                }
            }))
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(move |this, event: &MouseDownEvent, window, cx| {
                    this.open_friend_menu(id, event.position, window, cx);
                }),
            )
            .child(avatar)
            .child(info)
            .child(actions)
            .into_any_element()
    }

    fn request_card(&mut self, request: &RequestCard, incoming: bool, cx: &mut Context<Self>) -> AnyElement {
        let row_key = format!("request-{}", request.request_id);
        let face = self.card_avatar(&row_key, request.avatar.as_deref(), &request.name, false, cx);
        let accept_id = request.request_id.clone();
        let reject_id = request.request_id.clone();
        let accept = incoming.then(|| {
            div()
                .id(("request-accept", 0u64))
                .size(px(36.0))
                .flex_none()
                .flex()
                .items_center()
                .justify_center()
                .rounded_full()
                .cursor_pointer()
                .bg(alpha(Theme::accent_primary(), 0.8))
                .hover(|s| s.bg(Theme::accent_primary()))
                .child(icon("icons/lucide-check.svg", 16.0, tw::black()))
                .on_click(cx.listener(move |this, _, _, cx| this.friends_action("accept", &accept_id, cx)))
        });
        let reject = div()
            .id(("request-reject", 0u64))
            .size(px(36.0))
            .flex_none()
            .flex()
            .items_center()
            .justify_center()
            .rounded_full()
            .cursor_pointer()
            .bg(alpha(Theme::surface_inset(), 0.6))
            .hover(|s| s.bg(Theme::interactive_muted()))
            .child(icon("icons/lucide-x.svg", 16.0, Theme::text_primary()))
            .on_click(cx.listener(move |this, _, _, cx| {
                this.friends_action(if incoming { "reject" } else { "cancel" }, &reject_id, cx)
            }));
        div()
            .id(ElementId::Name(format!("request-card-{}", request.request_id).into()))
            .gif_hover(row_key)
            .w_full()
            .h(px(60.0))
            .flex_none()
            .px(px(12.0))
            .flex()
            .items_center()
            .gap(px(12.0))
            .rounded(px(12.0))
            .hover(|s| s.bg(Theme::interactive_muted()))
            .child(div().w(px(48.0)).flex_none().flex().items_center().child(face))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .justify_center()
                    .child(
                        div()
                            .truncate()
                            .text_size(px(14.0))
                            // React `text-sm` (14px/20px) with no space-y; pin the leading so GPUI's
                            // `phi()` default does not open a gap under the name (same fix as the
                            // friend cards and the DM cards).
                            .line_height(px(20.0))
                            .font(crate::theme::inter(FontWeight::MEDIUM))
                            .text_color(Theme::text_primary())
                            .child(s(&request.name)),
                    )
                    .when(!request.username.is_empty(), |d| {
                        d.child(
                            div()
                                .truncate()
                                .text_size(px(12.0))
                                .line_height(px(16.0))
                                .text_color(Theme::text_muted())
                                .child(SharedString::from(format!("@{}", request.username))),
                        )
                    })
                    .when(!request.message.is_empty(), |d| {
                        // React gives the message row a small `mt-0.5` (2px); everything else is
                        // tight.
                        d.child(
                            div()
                                .mt(px(2.0))
                                .truncate()
                                .text_size(px(12.0))
                                .line_height(px(16.0))
                                .text_color(Theme::text_muted())
                                .child(s(&request.message)),
                        )
                    }),
            )
            .child(div().flex_none().flex().items_center().gap(px(8.0)).children(accept).child(reject))
            .into_any_element()
    }

    fn blocked_card(&mut self, card: &Card, cx: &mut Context<Self>) -> AnyElement {
        let id = card.id;
        let unblock_name = card.username.clone();
        let row_key = format!("blocked-{id}");
        let face = self.card_avatar(&row_key, card.avatar.as_deref(), &card.name, true, cx);
        div()
            .id(("blocked-card", id as u64))
            .gif_hover(row_key)
            .w_full()
            .h(px(60.0))
            .flex_none()
            .px(px(12.0))
            .flex()
            .items_center()
            .gap(px(12.0))
            .rounded(px(12.0))
            .hover(|s| s.bg(Theme::interactive_muted()))
            .child(div().w(px(48.0)).flex_none().flex().items_center().child(face))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .justify_center()
                    .child(
                        div()
                            .truncate()
                            .text_size(px(14.0))
                            // React `text-sm` (14px/20px), no space-y; pin leading so the `phi()`
                            // default does not open a gap under the name.
                            .line_height(px(20.0))
                            .font(crate::theme::inter(FontWeight::MEDIUM))
                            .text_color(Theme::text_tertiary())
                            .child(self.display_name(card.id, card.name.clone())),
                    )
                    .when(!card.username.is_empty(), |d| {
                        d.child(
                            div()
                                .truncate()
                                .text_size(px(12.0))
                                .line_height(px(16.0))
                                .text_color(Theme::text_muted())
                                .child(SharedString::from(format!("@{}", card.username))),
                        )
                    }),
            )
            .child(
                div()
                    .id(("unblock", id as u64))
                    .h(px(32.0))
                    .flex_none()
                    .px(px(12.0))
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded(px(8.0))
                    .cursor_pointer()
                    .bg(alpha(Theme::surface_inset(), 0.4))
                    .hover(|s| s.bg(Theme::interactive_muted()))
                    .text_size(px(12.0))
                    .font(crate::theme::inter(FontWeight::MEDIUM))
                    .text_color(Theme::text_secondary())
                    .child(s(crate::i18n::tr("friends.unblock")))
                    .on_click(cx.listener(move |this, _, _, cx| this.confirm_unblock(id, unblock_name.clone(), cx))),
            )
            .into_any_element()
    }

    fn friends_empty(kind: &str, title: &str, description: &str) -> AnyElement {
        let path = match kind {
            "search" => "icons/solar-magnifer-bold-duotone.svg",
            "pending" => "icons/solar-inbox-bold-duotone.svg",
            "sent" => "icons/solar-plain-bold-duotone.svg",
            "blocked" => "icons/solar-forbidden-bold-duotone.svg",
            _ => "icons/solar-users-group-rounded-bold-duotone.svg",
        };
        div()
            .size_full()
            .flex()
            .items_center()
            .justify_center()
            .child(
                div()
                    .flex()
                    .flex_col()
                    .items_center()
                    .gap(px(12.0))
                    .child(
                        div()
                            .size(px(80.0))
                            .flex()
                            .items_center()
                            .justify_center()
                            .rounded(px(24.0))
                            .bg(Theme::surface_inset())
                            .child(icon(path, 40.0, Theme::text_muted())),
                    )
                    .child(
                        div()
                            .text_size(px(14.0))
                            .font(crate::theme::inter(FontWeight::MEDIUM))
                            .text_color(Theme::text_secondary())
                            .child(s(title)),
                    )
                    .child(
                        div()
                            .max_w(px(320.0))
                            .text_center()
                            .text_size(px(12.0))
                            .text_color(Theme::text_muted())
                            .child(s(description)),
                    ),
            )
            .into_any_element()
    }

    fn friends_header(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let focused = self.friends_ui.search.read(cx).is_focused(window);
        let has_text = !self.friends_ui.search.read(cx).text().is_empty();
        let search_input = self.friends_ui.search.clone();
        let clear_input = self.friends_ui.search.clone();
        let focus_input = self.friends_ui.search.clone();

        let add = div()
            .id("friends-add")
            .relative()
            .h(px(36.0))
            .flex_none()
            .pl(px(10.0))
            .pr(px(10.0))
            .flex()
            .items_center()
            .gap(px(6.0))
            .rounded(px(6.0))
            .border_1()
            .border_color(Theme::border_default())
            .bg(alpha(Theme::surface_overlay(), 0.8))
            .hover(|s| s.bg(alpha(Theme::surface_inset(), 0.6)))
            .cursor_pointer()
            .children(self.tour_probe(crate::app_tour::Target::AddFriend))
            .on_click(cx.listener(|this, _, window, cx| {
                this.friends_ui.add_open = true;
                this.friends_ui.add_input.read(cx).focus(window);
                cx.notify();
            }))
            .child(icon("icons/lucide-plus.svg", 14.0, Theme::text_tertiary()))
            .child(
                div()
                    .text_size(px(12.0))
                    .font(crate::theme::inter(FontWeight::MEDIUM))
                    .text_color(Theme::text_secondary())
                    .child(s(crate::i18n::tr("friends.addFriend"))),
            );

        let search = crate::ui::Input::new("friends-search").height(36.0).focused(focused)
            .icon("icons/solar-magnifer-bold-duotone.svg")
            .on_press(move |_, window, cx| focus_input.read(cx).focus(window))
            .child(div().pr(px(if !has_text && !focused { 70.0 } else { 24.0 })).child(search_input))
            .into_div().w(px(224.0)).rounded(px(6.0))
            .when(!has_text && !focused, |d| {
                d.child(
                    div()
                        .absolute()
                        .right(px(8.0))
                        .top(px(5.0))
                        .child(crate::ui::Kbd::new("Ctrl+K")),
                )
            })
            .when(has_text && focused, |d| {
                d.child(
                    div()
                        .id("friends-search-clear")
                        .absolute()
                        .right(px(8.0))
                        .top(px(5.0))
                        .size(px(24.0))
                        .flex()
                        .items_center()
                        .justify_center()
                        .rounded(px(6.0))
                        .cursor_pointer()
                        .hover(|s| s.bg(alpha(Theme::surface_inset(), 0.6)))
                        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                        .on_click(cx.listener(move |this, _, _, cx| {
                            clear_input.update(cx, |input, cx| input.clear(cx));
                            this.friends_ui.query.clear();
                            cx.notify();
                        }))
                        .child(icon("icons/lucide-x.svg", 16.0, Theme::text_tertiary())),
                )
            });

        div()
            .w_full()
            .h(px(57.0))
            .flex_none()
            .px(px(16.0))
            .flex()
            .items_center()
            .justify_between()
            .border_b_1()
            .border_color(Theme::border_subtle())
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(12.0))
                    .child(
                        div()
                            .size(px(36.0))
                            .flex()
                            .items_center()
                            .justify_center()
                            .rounded(px(8.0))
                            .bg(alpha(tw::violet_500(), 0.15))
                            .child(icon("icons/solar-users-group-rounded-bold-duotone.svg", 24.0, tw::violet_400())),
                    )
                    .child(
                        div()
                            .text_size(px(14.0))
                            .font(crate::theme::inter(FontWeight::MEDIUM))
                            .text_color(Theme::text_primary())
                            .child(s(crate::i18n::tr("nav.friends"))),
                    ),
            )
            .child(div().flex().items_center().gap(px(8.0)).child(add).child(search))
            .into_any_element()
    }

    fn friends_tabs(&mut self, lists: &Lists, window: &mut Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        if lists.tabs.is_empty() {
            return None;
        }

        // Deterministic geometry for the sliding pill. Tab labels are localized and of varying
        // width (e.g. "Çevrimiçi" vs "Tümü") plus an optional count, so each button's width and
        // x-offset are computed from the SHAPED text width rather than guessed. These layout
        // constants must match the button/strip styling below exactly.
        const STRIP_PAD_X: f32 = 12.0; // strip .px(12)
        const BTN_GAP: f32 = 4.0; // gap between buttons (React gap-1)
        const BTN_PAD_X: f32 = 12.0; // each button .px(12)
        const LABEL_COUNT_GAP: f32 = 8.0; // gap between label and count .gap(8)
        const LABEL_SIZE: f32 = 12.0;
        const COUNT_SIZE: f32 = 11.0;

        // Measure one line of text at `size` with the Inter-medium face used for labels. The pill's
        // alignment depends on this matching the painted glyph run, so it uses the same font helper.
        let measure = |text: &str, size: f32| -> f32 {
            if text.is_empty() {
                return 0.0;
            }
            let text: SharedString = SharedString::from(text.to_owned());
            let run = gpui::TextRun {
                len: text.len(),
                font: crate::theme::inter(FontWeight::MEDIUM),
                color: Theme::text_primary().into(),
                background_color: None,
                underline: None,
                strikethrough: None,
            };
            let shaped = window.text_system().shape_line(text, px(size), &[run], None);
            f32::from(shaped.width)
        };

        // Per-tab width + cumulative x-offset within the strip content box, and the active rect.
        let mut x = STRIP_PAD_X;
        let mut active_rect: Option<pill::Rect> = None;
        let mut geom: Vec<(f32, f32)> = Vec::with_capacity(lists.tabs.len()); // (x, width)
        for tab in &lists.tabs {
            let label_w = measure(tab.label, LABEL_SIZE);
            let count_w = if tab.count > 0 {
                LABEL_COUNT_GAP + measure(&tab.count.to_string(), COUNT_SIZE)
            } else {
                0.0
            };
            let width = BTN_PAD_X + label_w + count_w + BTN_PAD_X;
            geom.push((x, width));
            if lists.selected == tab.id {
                active_rect = Some((x, width));
            }
            x += width + BTN_GAP;
        }

        // The single pill: slides (x + width) from the old active tab to the new one on a switch.
        let pill: Option<AnyElement> = active_rect.map(|rect| {
            let base = div()
                .absolute()
                .top(px(8.0)) // strip .py(8) places the 36px-tall button row here
                .h(px(36.0))
                .rounded(px(6.0))
                .bg(Theme::surface_overlay());
            match pill::target(&lists.selected, rect) {
                pill::Phase::Static((px_x, w)) => base.left(px(px_x)).w(px(w)).into_any_element(),
                pill::Phase::Animate { from, to } => base
                    .with_animation(
                        ElementId::Name(format!("friends-pill-{}", lists.selected).into()),
                        Animation::new(pill::DURATION).with_easing(ease_in_out),
                        move |el, delta| {
                            let (px_x, w) = pill::lerp(from, to, delta);
                            el.left(px(px_x)).w(px(w))
                        },
                    )
                    .into_any_element(),
            }
        });

        let buttons: Vec<AnyElement> = lists
            .tabs
            .iter()
            .map(|tab| {
                let active = lists.selected == tab.id;
                let id = tab.id;
                div()
                    .id(("friends-tab", tab.id.len() as u64 * 31 + tab.id.as_bytes()[0] as u64))
                    .relative() // keep buttons above the absolutely-positioned pill
                    .h(px(36.0))
                    .px(px(BTN_PAD_X))
                    .flex()
                    .items_center()
                    .justify_center()
                    .gap(px(LABEL_COUNT_GAP))
                    .rounded(px(6.0))
                    .cursor_pointer()
                    // No per-button active bg — the single sliding pill draws the active highlight.
                    .when(!active, |b| b.hover(|s| s.bg(alpha(Theme::surface_overlay(), 0.5))))
                    .on_click(cx.listener(move |this, _, _, cx| this.friends_tab(id, cx)))
                    .child(
                        div()
                            .text_size(px(LABEL_SIZE))
                            // Always MEDIUM so the label width never changes between active/inactive
                            // (a weight change would widen the text and shift the adjacent tabs).
                            // Only the color reflects the active state.
                            .font(crate::theme::inter(FontWeight::MEDIUM))
                            .text_color(if active { Theme::text_primary() } else { Theme::text_tertiary() })
                            .when(!active, |t| t.hover(|s| s.text_color(Theme::text_primary())))
                            .child(s(tab.label)),
                    )
                    .when(tab.count > 0, |b| {
                        b.child(
                            div()
                                .text_size(px(COUNT_SIZE))
                                .font(crate::theme::tabular(crate::theme::inter(FontWeight::NORMAL)))
                                .text_color(if active { Theme::text_secondary() } else { Theme::text_muted() })
                                .child(SharedString::from(tab.count.to_string())),
                        )
                    })
                    .into_any_element()
            })
            .collect();
        Some(
            div()
                .relative()
                .w_full()
                .h(px(52.0))
                .flex_none()
                .px(px(STRIP_PAD_X))
                .py(px(8.0))
                .flex()
                .items_center()
                .gap(px(BTN_GAP))
                .border_b_1()
                .border_color(Theme::border_subtle())
                .children(pill) // drawn first => behind the buttons
                .children(buttons)
                .into_any_element(),
        )
    }

    /// Wrap the active list container so it fades in (opacity 0 -> 1) when the active tab changes.
    /// Pure opacity, no slide/translate — React has no equivalent; this is an extra GPUI-only
    /// polish. `fade::active(tab)` reports true for the whole DURATION window after a switch, so the
    /// `with_animation` wrapper survives across the consecutive frames `with_animation` needs to
    /// drive its 0 -> 1 delta; once the window elapses (or on a scroll / data refresh within the
    /// same tab, which is not a switch) it reports false and the list renders at full opacity with
    /// no animation element. The animation id carries the tab so each switch gets a fresh element.
    fn fade_list(tab: &str, list: AnyElement) -> AnyElement {
        let container = div().size_full().child(list);
        if fade::active(tab) {
            container
                .with_animation(
                    ElementId::Name(format!("friends-fade-{tab}").into()),
                    Animation::new(fade::DURATION).with_easing(ease_in_out),
                    |el, delta| el.opacity(delta),
                )
                .into_any_element()
        } else {
            container.into_any_element()
        }
    }

    /// The whole page.
    pub fn friends_page(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let lists = self.friends_lists();
        let searching = !self.friends_ui.query.trim().is_empty();
        let different = crate::i18n::tr("roles.tryDifferentKeywords");

        let header = self.friends_header(window, cx);
        let tabs = self.friends_tabs(&lists, window, cx);

        let content: AnyElement = match lists.selected.as_str() {
            tab @ ("online" | "all") => {
                let rows = lists.friends;
                if rows.is_empty() {
                    let title = if searching {
                        crate::i18n::tr("invite.friendNotFound")
                    } else if tab == "online" {
                        crate::i18n::tr("friends.noOnlineFriends")
                    } else {
                        crate::i18n::tr("friends.noFriends")
                    };
                    let description = if searching {
                        different
                    } else if tab == "online" {
                        crate::i18n::tr("friends.emptyTitle")
                    } else {
                        crate::i18n::tr("sidebar.addFriendCta")
                    };
                    Self::friends_empty(if searching { "search" } else { "friends" }, title, description)
                } else {
                    // Virtualized: uniform_list renders only the rows in the viewport (friend_card
                    // is a fixed 60px tall), so switching to a large tab (e.g. "all" = ~181 cards)
                    // no longer builds every card at once. `rows` is moved into the 'static
                    // processor closure and indexed by the requested range.
                    let list = uniform_list(
                        "friends-list",
                        rows.len(),
                        cx.processor(move |this, range: std::ops::Range<usize>, _window, cx| {
                            range.map(|i| {
                                let Some(friend) = this.display_friends().get(rows[i]) else { return div().into_any_element() };
                                let card = this.card_of(friend);
                                this.friend_card(&card, cx)
                            }).collect::<Vec<_>>()
                        }),
                    )
                    .track_scroll(self.friends_ui.list_scroll.clone())
                    .size_full()
                    .p(px(8.0));
                    Self::fade_list(tab, list.into_any_element())
                }
            }
            "pending" | "sent" => {
                let incoming = lists.selected == "pending";
                let rows = lists.requests;
                if rows.is_empty() {
                    let (kind, title, description) = if incoming {
                        ("pending", crate::i18n::tr("friends.noPending"), crate::i18n::tr("friends.noPendingDesc"))
                    } else {
                        ("sent", crate::i18n::tr("friends.noSentRequests"), crate::i18n::tr("friends.noSentRequestsDesc"))
                    };
                    if searching {
                        Self::friends_empty(
                            "search",
                            if incoming { crate::i18n::tr("friends.noPending") } else { crate::i18n::tr("friends.noPending") },
                            different,
                        )
                    } else {
                        Self::friends_empty(kind, title, description)
                    }
                } else {
                    // Virtualized: request_card is a fixed 60px tall.
                    let list = uniform_list(
                        "requests-list",
                        rows.len(),
                        cx.processor(move |this, range: std::ops::Range<usize>, _window, cx| {
                            range.map(|i| this.request_card(&rows[i], incoming, cx)).collect::<Vec<_>>()
                        }),
                    )
                    .track_scroll(self.friends_ui.list_scroll.clone())
                    .size_full()
                    .p(px(8.0));
                    Self::fade_list(lists.selected.as_str(), list.into_any_element())
                }
            }
            _ => {
                let rows = lists.friends;
                if rows.is_empty() {
                    if searching {
                        Self::friends_empty("search", crate::i18n::tr("chat.userNotFound"), different)
                    } else {
                        Self::friends_empty("blocked", crate::i18n::tr("friends.noBlocked"), crate::i18n::tr("privacy.blockedUsersDescEmpty"))
                    }
                } else {
                    // Virtualized: blocked_card is a fixed 60px tall.
                    let list = uniform_list(
                        "blocked-list",
                        rows.len(),
                        cx.processor(move |this, range: std::ops::Range<usize>, _window, cx| {
                            range.map(|i| {
                                let Some(friend) = this.display_friends().get(rows[i]) else { return div().into_any_element() };
                                let card = this.card_of(friend);
                                this.blocked_card(&card, cx)
                            }).collect::<Vec<_>>()
                        }),
                    )
                    .track_scroll(self.friends_ui.list_scroll.clone())
                    .size_full()
                    .p(px(8.0));
                    Self::fade_list("blocked", list.into_any_element())
                }
            }
        };

        div()
            .flex_1()
            .min_w_0()
            .h_full()
            .debug_selector(|| "friends-page".into())
            .p(px(12.0))
            .bg(Theme::surface_base())
            .child(
                div()
                    .size_full()
                    .flex()
                    .flex_col()
                    .overflow_hidden()
                    .rounded(px(8.0))
                    .border_1()
                    .border_flat()
                    .border_color(Theme::border_subtle())
                    .bg(Theme::surface_raised())
                    .child(header)
                    .children(tabs)
                    .child(
                        div().relative().flex_1().min_h_0().w_full()
                            .children(self.tour_probe(crate::app_tour::Target::FriendsList)).child(content).child(
                            crate::ui::scrollbar(
                                "friends-list-scrollbar",
                                crate::ui::ScrollMetrics::from_uniform(&self.friends_ui.list_scroll),
                                crate::ui::ScrollTarget::Uniform(self.friends_ui.list_scroll.clone()),
                            ),
                        ),
                    ),
            )
            .into_any_element()
    }

    /// Remove / block confirmation and the add-friend dialog.
    pub fn friends_dialogs(&mut self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let mut out = Vec::new();
        let busy = self.friends_ui.busy;
        let this = cx.entity();

        if let Some((which, id, username)) = self.friends_ui.confirm.clone() {
            let (title, description, action_label, action) = match which {
                Confirm::Remove => (
                    crate::i18n::tr("friends.removeConfirmTitle").to_owned(),
                    crate::i18n::format("friends.removeConfirmDesc", &[("username", &username)]),
                    crate::i18n::tr(if busy { "friends.removing" } else { "friends.removeFriend" }),
                    "remove",
                ),
                Confirm::Block => (
                    crate::i18n::tr("friends.blockConfirmTitle").to_owned(),
                    crate::i18n::format("friends.blockConfirmDescription", &[("username", &username)]),
                    crate::i18n::tr("friends.block"),
                    "block",
                ),
                Confirm::Unblock => (
                    crate::i18n::tr("friends.unblock").to_owned(),
                    crate::i18n::format("friends.unblockConfirm", &[("username", &username)]),
                    crate::i18n::tr("friends.unblock"),
                    "unblock",
                ),
            };
            let warning = matches!(which, Confirm::Unblock);
            // The i18n sentence already contains `@{{username}}`; highlight that span including the @.
            let subject = format!("@{username}");
            let dismiss = this.clone();
            let dialog = ConfirmDialog::new("friend-confirm", title)
                .description(description)
                .subject(subject)
                .confirm_label(action_label)
                .loading(busy)
                .cancel_disabled(busy)
                .disabled_reason(crate::i18n::tr("auth.pleaseWait"));
            let dialog = if warning { dialog.warning() } else { dialog.danger() };
            out.push(
                dialog
                    .on_dismiss(move |_, cx| {
                        dismiss.update(cx, |view, cx| {
                            if !view.friends_ui.busy {
                                view.friends_ui.confirm = None;
                                cx.notify();
                            }
                        });
                    })
                    .on_cancel(cx.listener(|this, _, _, cx| {
                        this.friends_ui.confirm = None;
                        cx.notify();
                    }))
                    .on_confirm(cx.listener(move |this, _, _, cx| {
                        this.friends_action(action, &id.to_string(), cx)
                    }))
                    .into_any_element(),
            );
        }

        if self.friends_ui.add_open {
            let username = self.friends_ui.add_input.read(cx).text().to_owned();
            let own = self.data().map(|data| data.me.username.clone()).unwrap_or_default();
            let reason = super::request_reason(&username, &own);
            let dismiss = this.clone();
            out.push(
                Dialog::new("friend-add")
                    .plain()
                    .max_width(512.0)
                    .on_dismiss(move |_, cx| {
                        dismiss.update(cx, |view, cx| {
                            view.friends_ui.add_open = false;
                            cx.notify();
                        });
                    })
                    .child(
                        dialog_header()
                            .pl(px(20.0))
                            .pr(px(56.0))
                            .pt(px(20.0))
                            .gap(px(6.0))
                            .child(dialog_title(crate::i18n::tr("friends.addFriend"), 20.0))
                            .child(dialog_description(crate::i18n::tr("friends.usernameRequired"), 14.0)),
                    )
                    .child(
                        dialog_body().px(px(20.0)).pb(px(20.0)).gap(px(12.0)).child(
                            Field::new("friend-add-field", &self.friends_ui.add_input)
                                .label(crate::i18n::tr("friends.usernameLabel"))
                                .info(crate::i18n::tr("friends.usernameHint"))
                                .icon("icons/lucide-at-sign.svg"),
                        ),
                    )
                    .child(
                        dialog_footer().px(px(20.0)).child(
                            div().flex_1().child(
                                Btn::new("friend-add-submit", crate::i18n::tr("friends.sendRequest"))
                                    .loading(busy)
                                    .disabled(busy || !reason.is_empty())
                                    .disabled_reason(reason)
                                    .on_click(cx.listener(|this, _, _, cx| this.friend_add_submit(cx))),
                            ),
                        ),
                    )
                    .into_any_element(),
            );
        }
        let _ = mix;
        out
    }
}
