//! The reaction hover popup (React `MessageReactions.tsx`, `ReactionPopupContent`): after 200 ms on
//! a reaction chip a `w-64` card shows the emoji large and who reacted ("a, b, c and N more reacted
//! with :emoji:"). Leaving the chip and the card closes it after 100 ms; a click on the card opens
//! the full reactions dialog. The summary (`getReactionSummary`) is fetched when it has not been
//! yet or when a small count changed.
use crate::app_api::AppApi;
use crate::home::HomeView;
use crate::rest::reactions::ReactionUser;
use crate::theme::{alpha, tw, Theme};
use gpui::{div, img, point, prelude::*, px, AnyElement, Bounds, Context, Corner, FontWeight, ObjectFit, Pixels, SharedString, Window};
use std::collections::HashMap;
use std::time::Duration;

pub struct ReactionHover {
    pub message_id: String,
    pub emoji: String,
    pub count: i64,
    /// Where the popup points (the top centre of the chip).
    pub at: gpui::Point<Pixels>,
    /// Where the pointer was when the card opened.
    pub pointer: gpui::Point<Pixels>,
}

#[derive(Default)]
pub struct ReactionSummaries {
    pub open: Option<ReactionHover>,
    /// The chips and the card the pointer is on now. Events for two elements can arrive in either order within
    /// one pointer move (the card is drawn above its chip), so each is tracked on its own and a close only
    /// happens when none is hovered.
    pub hovered_chips: std::collections::HashSet<(String, String)>,
    pub card_hovered: bool,
    pub loading: bool,
    /// `(message id, emoji)` to the users and the count they were fetched for.
    pub cache: HashMap<(String, String), (i64, Vec<ReactionUser>)>,
}

impl ReactionSummaries {
    pub(crate) fn dismiss_removed_reaction(&mut self, message_id: String, emoji: String) {
        let key = (message_id, emoji);
        self.hovered_chips.remove(&key);
        self.cache.remove(&key);
        if self.open.as_ref().is_some_and(|open| open.message_id == key.0 && open.emoji == key.1) {
            // An unmounted chip doesn't have to send a pointer-leave event.
            self.open = None;
            self.card_hovered = false;
            self.loading = false;
        }
    }
}

impl HomeView {
    /// The pointer entered or left a reaction chip (`from_card` false) or the popup itself.
    pub(crate) fn reaction_hover_changed(
        &mut self,
        over: bool,
        from_card: bool,
        message_id: String,
        emoji: String,
        count: i64,
        at: gpui::Point<Pixels>,
        pointer: gpui::Point<Pixels>,
        cx: &mut Context<Self>,
    ) {
        let key = (message_id.clone(), emoji.clone());
        if from_card {
            self.reaction_hover.card_hovered = over;
        } else if over {
            self.reaction_hover.hovered_chips.insert(key.clone());
        } else {
            self.reaction_hover.hovered_chips.remove(&key);
        }
        // Scrolling moves chips under a pointer that did not move: those hover changes are not the user's, and the
        // open card stays where it is (React: a fixed portal; the browser fires no mouseleave on scroll).
        if self.reaction_hover.open.as_ref().is_some_and(|open| open.pointer == pointer) {
            return;
        }
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(Duration::from_millis(if over { 200 } else { 100 })).await;
            let _ = this.update(cx, |this, cx| {
                if over {
                    // still on it after the delay, and not already showing it
                    let on_it = if from_card { this.reaction_hover.card_hovered } else { this.reaction_hover.hovered_chips.contains(&key) };
                    let showing = this.reaction_hover.open.as_ref().is_some_and(|open| (open.message_id.clone(), open.emoji.clone()) == key);
                    // a chip under the open card never takes over while the pointer is on the card
                    if on_it && !showing && !from_card && !this.reaction_hover.card_hovered {
                        this.show_reaction_hover(message_id, emoji, count, at, pointer, cx);
                    }
                } else {
                    this.close_reaction_hover_if_idle(cx);
                }
            });
        })
        .detach();
    }

    fn close_reaction_hover_if_idle(&mut self, cx: &mut Context<Self>) {
        if self.reaction_hover.hovered_chips.is_empty() && !self.reaction_hover.card_hovered && self.reaction_hover.open.take().is_some() {
            cx.notify();
        }
    }

    /// Any pointer move: after a scroll left the card open over nothing, the first real move closes it
    /// (the browser's deferred mouseleave).
    pub(crate) fn reaction_hover_pointer_moved(&mut self, pointer: gpui::Point<Pixels>, cx: &mut Context<Self>) {
        if self.reaction_hover.open.as_ref().is_some_and(|open| open.pointer != pointer) {
            self.close_reaction_hover_if_idle(cx);
        }
    }

    fn show_reaction_hover(&mut self, message_id: String, emoji: String, count: i64, at: gpui::Point<Pixels>, pointer: gpui::Point<Pixels>, cx: &mut Context<Self>) {
        let key = (message_id.clone(), emoji.clone());
        let needs_fetch = match self.reaction_hover.cache.get(&key) {
            None => true,
            Some((_, users)) if users.is_empty() => true,
            Some((fetched, _)) => count <= 3 && *fetched != count,
        };
        self.reaction_hover.open = Some(ReactionHover { message_id: message_id.clone(), emoji: emoji.clone(), count, at, pointer });
        self.reaction_hover.loading = false;
        cx.notify();
        if !needs_fetch {
            return;
        }
        let Some(session) = self.data().map(|data| data.session.clone()) else { return };
        self.reaction_hover.loading = true;
        let work = {
            let (message_id, emoji) = (message_id.clone(), emoji.clone());
            cx.background_spawn(async move {
                let api = AppApi::for_session(session, 0)?;
                crate::rest::reactions::get_reaction_summary(&api, &message_id, &emoji)
            })
        };
        cx.spawn(async move |this, cx| {
            let result = work.await;
            let _ = this.update(cx, |this, cx| {
                if !this.reaction_hover.open.as_ref().is_some_and(|open| open.message_id == message_id && open.emoji == emoji && open.count == count) {
                    return;
                }
                this.reaction_hover.loading = false;
                if let Ok(summary) = result {
                    this.reaction_hover.cache.insert((message_id, emoji), (count, summary.users));
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// The popup, `None` while closed.
    pub(crate) fn reaction_hover_layer(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        let (message_id, emoji, count, at) = {
            let open = self.reaction_hover.open.as_ref()?;
            (open.message_id.clone(), open.emoji.clone(), open.count, open.at)
        };
        let users: Vec<ReactionUser> = self
            .reaction_hover
            .cache
            .get(&(message_id.clone(), emoji.clone()))
            .map(|(_, users)| users.iter().take(3).cloned().collect())
            .unwrap_or_default();
        let loading = self.reaction_hover.loading && users.is_empty();
        let remaining = (count - users.len() as i64).max(0);

        let shortcode = crate::chat::messages::reaction_label(&emoji);
        let emoji_url = crate::chat::messages::reaction_url(&emoji);
        let picture = emoji_url.as_deref().and_then(|url| self.images.get(url, 32, cx));

        let name_of = |user: &ReactionUser| -> String {
            user.display_name.clone().filter(|name| !name.is_empty()).unwrap_or_else(|| user.username.clone())
        };
        let me = self.data().map(|d| d.me.id);
        let user_el = |this: &mut Self, user: &ReactionUser, index: usize, cx: &mut Context<Self>| -> AnyElement {
            let (id, is_self) = (user.user_id, me == Some(user.user_id));
            let _ = this;
            div()
                .id(SharedString::from(format!("reaction-user-{index}")))
                .cursor_pointer()
                .font(crate::theme::inter(FontWeight::MEDIUM))
                .text_color(Theme::text_primary())
                .hover(|s| s.underline())
                .child(crate::name_style::name(user.user_id, name_of(user)))
                .on_click(cx.listener(move |this, event: &gpui::ClickEvent, _, cx| {
                    this.reaction_hover.open = None;
                    let anchor = Bounds { origin: event.position(), size: gpui::size(px(0.0), px(0.0)) };
                    this.open_user_popover(id, is_self, anchor, cx);
                }))
                .into_any_element()
        };
        let muted = |text: String| div().text_color(Theme::text_muted()).child(SharedString::from(text)).into_any_element();

        let mut line = div().flex().flex_wrap().items_baseline();
        match users.len() {
            0 => {}
            1 => line = line.child(user_el(self, &users[0], 0, cx)),
            2 => {
                line = line
                    .child(user_el(self, &users[0], 0, cx))
                    .child(muted(format!(" {} ", crate::i18n::tr("chat.and"))))
                    .child(user_el(self, &users[1], 1, cx));
            }
            _ => {
                line = line
                    .child(user_el(self, &users[0], 0, cx))
                    .child(muted(", ".into()))
                    .child(user_el(self, &users[1], 1, cx))
                    .child(muted(", ".into()))
                    .child(user_el(self, &users[2], 2, cx));
                if remaining > 0 {
                    line = line.child(muted(format!(
                        " {}",
                        crate::i18n::format("chat.andMore", &[("count", &remaining.to_string())])
                    )));
                }
            }
        }
        let reacted = crate::i18n::format("chat.reactedWith", &[("shortcode", &shortcode)]);

        let (open_message, open_emoji) = (message_id.clone(), emoji.clone());
        let body = if loading {
            // PopupSkeleton: a 48px tile and a line
            div()
                .flex()
                .items_center()
                .gap(px(10.0))
                .child(div().size(px(48.0)).flex_none().rounded(px(8.0)).bg(Theme::surface_inset()))
                .child(div().h(px(12.0)).w(px(144.0)).rounded(px(4.0)).bg(Theme::surface_inset()))
                .into_any_element()
        } else {
            div()
                .id("reaction-popup-body")
                .flex()
                .items_center()
                .gap(px(12.0))
                .cursor_pointer()
                .child(
                    div().size(px(32.0)).flex_none().flex().items_center().justify_center().child(match picture {
                        Some(picture) => img(picture).size(px(32.0)).object_fit(ObjectFit::Contain).into_any_element(),
                        // the picture is still loading: leave the space empty rather than show the raw `<:name:id>`
                        None if emoji_url.is_some() => div().into_any_element(),
                        None => div().text_size(px(26.0)).child(SharedString::from(emoji.clone())).into_any_element(),
                    }),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .text_size(px(12.0))
                        .line_height(px(18.0))
                        .text_color(Theme::text_secondary())
                        .child(line)
                        .child(div().text_color(Theme::text_muted()).child(SharedString::from(reacted))),
                )
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.reaction_hover.open = None;
                    this.open_reactions_dialog(open_message.clone(), open_emoji.clone(), cx);
                }))
                .into_any_element()
        };

        let (hover_message, hover_emoji) = (message_id, emoji);
        let card = div()
            .w(px(256.0))
            .py(px(10.0))
            .px(px(16.0))
            .rounded(px(12.0))
            .border_1()
            .border_color(Theme::border_strong())
            .bg(Theme::surface_overlay())
            .shadow(vec![gpui::BoxShadow {
                color: alpha(tw::black(), 0.35).into(),
                offset: point(px(0.0), px(10.0)),
                blur_radius: px(25.0),
                spread_radius: px(0.0),
            }])
            .child(body);
        // React: the card sits `mb-2` above the chip. The gap is transparent padding of the hover target, so the
        // pointer stays "on the card" while it crosses it (an `anchored` child's margin would be ignored).
        let card = div()
            .id("reaction-popup")
            // the card and its transparent gap block the mouse: the chips of the row above (under the card) must not
            // react while the pointer travels over it
            .occlude()
            .pb(px(8.0))
            .on_hover(cx.listener(move |this, over: &bool, window, cx| {
                this.reaction_hover_changed(*over, true, hover_message.clone(), hover_emoji.clone(), count, at, window.mouse_position(), cx);
            }))
            .child(card);

        Some(
            gpui::deferred(gpui::anchored().position(at).anchor(Corner::BottomLeft).snap_to_window_with_margin(px(8.0)).child(card))
                .with_priority(40)
                .into_any_element(),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[gpui::test]
    fn removing_the_hovered_reaction_closes_the_card_without_pointer_motion(cx: &mut gpui::TestAppContext) {
        let view = cx.new(|cx| {
            let mut view = HomeView::create(cx, false);
            view.bench_start("chat-search".into(), cx);
            view.bench = None;
            view
        });

        view.update(cx, |view, cx| {
            let row = view.open_rows_mut().unwrap().first_mut().unwrap();
            let message_id = row.id.clone();
            let emoji = "👍".to_owned();
            row.reactions = vec![crate::app_api::Reaction { emoji: emoji.clone(), count: 1, me: true }];
            let at = point(px(100.0), px(100.0));
            let key = (message_id.clone(), emoji.clone());
            view.reaction_hover.open = Some(ReactionHover {
                message_id: message_id.clone(), emoji, count: 1, at, pointer: at,
            });
            view.reaction_hover.hovered_chips.insert(key.clone());
            view.reaction_hover.cache.insert(key.clone(), (1, Vec::new()));
            view.reaction_hover.card_hovered = true;
            view.reaction_hover.loading = true;

            view.apply(vec![crate::gateway::parse_event("reaction_removed", json!({
                "message_id": message_id,
                "emoji": crate::chat::emoji::reaction_for_send(&key.1),
                "user_id": view.data().unwrap().me.id.to_string(),
            }))], cx);

            assert!(view.open_rows().unwrap()[0].reactions.is_empty());
            assert!(view.reaction_hover.open.is_none());
            assert!(!view.reaction_hover.hovered_chips.contains(&key));
            assert!(!view.reaction_hover.cache.contains_key(&key));
            assert!(!view.reaction_hover.card_hovered);
            assert!(!view.reaction_hover.loading);
        });
    }
}
