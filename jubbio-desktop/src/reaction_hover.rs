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

#[derive(Clone)]
pub(crate) struct ReactionHover {
    pub window: gpui::WindowId,
    pub message_id: String,
    pub emoji: String,
    pub count: i64,
    /// The top of the chip, offset horizontally to centre the card.
    pub at: gpui::Point<Pixels>,
}

impl ReactionHover {
    fn same_chip(&self, other: &Self) -> bool {
        self.window == other.window && self.message_id == other.message_id && self.emoji == other.emoji
    }
}

#[derive(Default)]
pub struct ReactionSummaries {
    open: Option<ReactionHover>,
    chip: Option<ReactionHover>,
    card_hovered: bool,
    /// Dropping the task cancels a pending open or close, even on a quick re-entry.
    timer: Option<gpui::Task<()>>,
    loading: bool,
    /// `(message id, emoji)` to the users and the count they were fetched for.
    cache: HashMap<(String, String), (i64, Vec<ReactionUser>)>,
}

impl ReactionSummaries {
    pub(crate) fn dismiss(&mut self) {
        self.timer = None;
        self.chip = None;
        self.open = None;
        self.card_hovered = false;
        self.loading = false;
    }

    pub(crate) fn dismiss_removed_reaction(&mut self, message_id: String, emoji: String) {
        let key = (message_id, emoji);
        self.cache.remove(&key);
        if self.open.iter().chain(&self.chip).any(|target| target.message_id == key.0 && target.emoji == key.1) {
            self.dismiss();
        }
    }
}

impl HomeView {
    /// Enter and leave can arrive in either order when passing between the chip and its card.
    pub(crate) fn reaction_hover_changed(&mut self, over: bool, from_card: bool, target: ReactionHover, cx: &mut Context<Self>) {
        let state = &mut self.reaction_hover;
        if from_card {
            if !state.open.as_ref().is_some_and(|open| open.same_chip(&target)) {
                return;
            }
            state.card_hovered = over;
        } else if over {
            if state.open.as_ref().is_some_and(|open| open.window != target.window) {
                state.dismiss();
                cx.notify();
            }
            state.chip = Some(target);
        } else if state.chip.as_ref().is_some_and(|chip| chip.same_chip(&target)) {
            state.chip = None;
        } else {
            return;
        }

        state.timer = None;
        if state.card_hovered {
            return;
        }
        let delay = match (&state.chip, &state.open) {
            (Some(chip), Some(open)) if chip.same_chip(open) => return,
            (Some(_), _) => 200,
            (None, Some(_)) => 100,
            (None, None) => return,
        };
        state.timer = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(Duration::from_millis(delay)).await;
            let _ = this.update(cx, |this, cx| {
                if let Some(chip) = this.reaction_hover.chip.clone() {
                    this.show_reaction_hover(chip, cx);
                } else {
                    this.reaction_hover.dismiss();
                    cx.notify();
                }
            });
        }));
    }

    fn show_reaction_hover(&mut self, chip: ReactionHover, cx: &mut Context<Self>) {
        let (message_id, emoji, count) = (chip.message_id.clone(), chip.emoji.clone(), chip.count);
        let key = (message_id.clone(), emoji.clone());
        let needs_fetch = match self.reaction_hover.cache.get(&key) {
            None => true,
            Some((_, users)) if users.is_empty() => true,
            Some((fetched, _)) => count <= 3 && *fetched != count,
        };
        self.reaction_hover.open = Some(chip);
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

    #[cfg(all(test, windows))]
    pub(crate) fn bench_reaction_names(&mut self) {
        let Some(item) = self.open_rows_mut().and_then(|rows| rows.iter_mut().rev().nth(4)) else { return };
        let emoji = "👍".to_string();
        item.reactions = vec![crate::app_api::Reaction { emoji: emoji.clone(), count: 3, me: false }];
        let key = (item.id.clone(), emoji);
        let names = ["Ada", "Sesli oda arkadaşlarını bulan yardımcı bot", "ÇokUzunKullanıcıAdıİleTaşmaDenemesi"];
        let users = names.into_iter().enumerate().map(|(n, name)| ReactionUser {
            user_id: 9001 + n as i64,
            username: name.to_owned(),
            ..Default::default()
        }).collect();
        self.reaction_hover.cache.insert(key, (3, users));
        if let Some(server) = self.server.as_ref() {
            server.messages_list.scroll_to_bottom();
        }
    }

    /// The popup, `None` while closed.
    pub(crate) fn reaction_hover_layer(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        // The mini overlay shares HomeView with the main window.
        let open = self.reaction_hover.open.as_ref()?;
        if open.window != window.window_handle().window_id() {
            return None;
        }
        let target = open.clone();
        let (message_id, emoji, count, at) = (open.message_id.clone(), open.emoji.clone(), open.count, open.at);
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

        let me = self.data().map(|d| d.me.id);
        let mut line = div().w_full().min_w_0().flex().flex_wrap().items_baseline().gap_x(px(3.0));
        for (index, user) in users.iter().enumerate() {
            let (id, is_self) = (user.user_id, me == Some(user.user_id));
            let name = user.display_name.as_ref().filter(|name| !name.is_empty()).unwrap_or(&user.username);
            let label = div()
                .id(SharedString::from(format!("reaction-user-{index}")))
                .debug_selector(|| format!("reaction-user-{index}"))
                .flex_initial()
                .min_w_0()
                .truncate()
                .cursor_pointer()
                .font(crate::theme::inter(FontWeight::MEDIUM))
                .text_color(Theme::text_primary())
                .hover(|s| s.underline())
                .child(crate::name_style::name_without_tag(Some(id), name.clone()))
                .on_click(cx.listener(move |this, event: &gpui::ClickEvent, _, cx| {
                    cx.stop_propagation();
                    this.reaction_hover.dismiss();
                    let anchor = Bounds { origin: event.position(), size: gpui::size(px(0.0), px(0.0)) };
                    this.open_user_popover(id, is_self, anchor, cx);
                }));

            // Wrap between names. Only the label shrinks, leaving its separator on the same line.
            let mut entry = div().flex().items_baseline().min_w_0().max_w_full().text_color(Theme::text_muted());
            if users.len() == 2 && index == 1 {
                entry = entry.child(div().flex_none().mr(px(3.0)).child(crate::i18n::tr("chat.and")));
            }
            entry = entry.child(label);
            if users.len() == 3 && index < 2 {
                entry = entry.child(div().debug_selector(|| format!("reaction-comma-{index}")).flex_none().child(","));
            }
            line = line.child(entry);
        }
        if users.len() == 3 && remaining > 0 {
            let more = crate::i18n::format("chat.andMore", &[("count", &remaining.to_string())]);
            line = line.child(div().min_w_0().max_w_full().truncate().text_color(Theme::text_muted()).child(SharedString::from(more)));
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
                        .overflow_hidden()
                        .text_size(px(12.0))
                        .line_height(px(18.0))
                        .text_color(Theme::text_secondary())
                        .child(line)
                        .child(div().line_clamp(2).text_ellipsis().text_color(Theme::text_muted()).child(SharedString::from(reacted))),
                )
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.reaction_hover.dismiss();
                    this.open_reactions_dialog(open_message.clone(), open_emoji.clone(), cx);
                }))
                .into_any_element()
        };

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
            .debug_selector(|| "reaction-popup".into())
            // the card and its transparent gap block the mouse: the chips of the row above (under the card) must not
            // react while the pointer travels over it
            .occlude()
            .pb(px(8.0))
            .on_hover(cx.listener(move |this, over: &bool, _, cx| {
                this.reaction_hover_changed(*over, true, target.clone(), cx);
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

    // Distinct from the chat fixture's authors so only the popup renders this name.
    const REACTOR_ID: i64 = 9001;

    fn hover_fixture(cx: &mut gpui::TestAppContext) -> (gpui::Entity<HomeView>, &mut gpui::VisualTestContext, Bounds<Pixels>) {
        cx.update(|cx| {
            jubbio_ui::init(cx);
            crate::input::bind_keys(cx);
        });
        let (view, cx) = cx.add_window_view(|_, cx| {
            let mut home = HomeView::create(cx, false);
            home.bench_start("chat-history".into(), cx);
            home.bench = None;
            for emoji in ["❤", "👍"] {
                home.open_rows_mut().unwrap()[495].reactions.push(crate::app_api::Reaction { emoji: emoji.into(), count: 1, me: false });
                home.reaction_hover.cache.insert(("495".into(), emoji.into()), (1, vec![ReactionUser { user_id: REACTOR_ID, username: "Tester".into(), ..Default::default() }]));
            }
            home
        });
        cx.simulate_resize(gpui::size(px(1280.0), px(960.0)));
        view.read_with(cx, |home, _| home.server.as_ref().unwrap().messages_list.scroll_to_bottom());
        cx.update(|window, cx| window.draw(cx).clear());
        let chip = crate::ui::anchor::bounds("reaction-chip-495-0").expect("visible reaction");
        cx.simulate_mouse_move(chip.center(), None, Default::default());
        (view, cx, chip)
    }

    fn advance(cx: &mut gpui::VisualTestContext, ms: u64) {
        cx.executor().advance_clock(Duration::from_millis(ms));
        cx.run_until_parked();
        cx.update(|window, cx| window.draw(cx).clear());
    }

    #[gpui::test]
    fn long_reactor_names_fit_the_text_column_and_keep_their_commas(cx: &mut gpui::TestAppContext) {
        let (view, cx, _) = hover_fixture(cx);
        advance(cx, 210);
        view.update(cx, |home, cx| {
            let open = home.reaction_hover.open.as_mut().unwrap();
            open.count = 3;
            let key = (open.message_id.clone(), open.emoji.clone());
            let users = vec![
                ReactionUser { user_id: REACTOR_ID, username: "Ada".into(), ..Default::default() },
                ReactionUser {
                    user_id: REACTOR_ID + 1,
                    display_name: Some("Sesli oda arkadaşlarını bulan yardımcı bot".into()),
                    ..Default::default()
                },
                ReactionUser { user_id: REACTOR_ID + 2, username: "W".repeat(48), ..Default::default() },
            ];
            home.reaction_hover.cache.insert(key, (3, users));
            cx.notify();
        });
        advance(cx, 1);
        let popup = cx.debug_bounds("reaction-popup").unwrap();
        let right = popup.right() - px(16.0);
        for (label, separator) in [("reaction-user-0", "reaction-comma-0"), ("reaction-user-1", "reaction-comma-1")] {
            let name = cx.debug_bounds(label).unwrap();
            let comma = cx.debug_bounds(separator).unwrap();
            assert!(name.size.width > px(0.0) && name.right() <= comma.left() + px(1.0));
            assert!(comma.center().y >= name.top() && comma.center().y <= name.bottom());
            assert!(comma.right() <= right);
        }
        let last = cx.debug_bounds("reaction-user-2").unwrap();
        assert!(last.size.width > px(0.0) && last.right() <= right);
    }

    #[gpui::test]
    fn stationary_window_exit_closes_reaction(cx: &mut gpui::TestAppContext) {
        let (view, cx, chip) = hover_fixture(cx);
        advance(cx, 210);
        assert!(view.read_with(cx, |home, _| home.reaction_hover.open.is_some()));
        cx.simulate_event(gpui::MouseExitEvent { position: chip.center(), ..Default::default() });
        advance(cx, 110);
        assert!(view.read_with(cx, |home, _| home.reaction_hover.open.is_none()));
    }

    #[gpui::test]
    fn scrolling_the_row_away_then_moving_off_chat_closes_reaction(cx: &mut gpui::TestAppContext) {
        let (view, cx, _) = hover_fixture(cx);
        advance(cx, 210);
        assert!(view.read_with(cx, |home, _| home.reaction_hover.open.is_some()));
        view.update(cx, |home, cx| {
            home.server.as_ref().unwrap().messages_list.scroll_to(Default::default());
            cx.notify();
        });
        cx.update(|window, cx| window.draw(cx).clear());
        cx.simulate_mouse_move(point(px(32.0), px(120.0)), None, Default::default());
        advance(cx, 110);
        assert!(view.read_with(cx, |home, _| home.reaction_hover.open.is_none()));
    }

    #[gpui::test]
    fn settings_cancels_a_pending_reaction(cx: &mut gpui::TestAppContext) {
        let (view, cx, _) = hover_fixture(cx);
        advance(cx, 100);
        view.update(cx, |home, cx| {
            home.settings = Some(crate::user_settings::SettingsState::new());
            cx.notify();
        });
        advance(cx, 150);
        assert!(view.read_with(cx, |home, _| home.reaction_hover.open.is_none()));
    }

    #[gpui::test]
    fn card_and_gap_keep_the_hover_until_both_surfaces_are_left(cx: &mut gpui::TestAppContext) {
        let (view, cx, chip) = hover_fixture(cx);
        advance(cx, 210);
        let popup = cx.debug_bounds("reaction-popup").unwrap();
        let gap = point(chip.center().x, chip.top() - px(4.0));
        assert!(popup.contains(&gap));
        cx.simulate_mouse_move(gap, None, Default::default());
        advance(cx, 120);
        cx.simulate_mouse_move(popup.center(), None, Default::default());
        advance(cx, 120);
        assert!(view.read_with(cx, |home, _| home.reaction_hover.card_hovered));

        let away = point(px(32.0), px(120.0));
        cx.simulate_mouse_move(away, None, Default::default());
        advance(cx, 60);
        assert!(cx.debug_bounds("reaction-popup").is_some());
        cx.simulate_mouse_move(chip.center(), None, Default::default());
        advance(cx, 60);
        assert!(cx.debug_bounds("reaction-popup").is_some());
        cx.simulate_mouse_move(away, None, Default::default());
        advance(cx, 110);
        assert!(cx.debug_bounds("reaction-popup").is_none());
    }

    #[gpui::test]
    fn reentering_a_chip_restarts_the_open_delay(cx: &mut gpui::TestAppContext) {
        let (_, cx, chip) = hover_fixture(cx);
        advance(cx, 150);
        cx.simulate_mouse_move(point(px(32.0), px(120.0)), None, Default::default());
        cx.simulate_mouse_move(chip.center(), None, Default::default());
        advance(cx, 100);
        assert!(cx.debug_bounds("reaction-popup").is_none());
        advance(cx, 110);
        assert!(cx.debug_bounds("reaction-popup").is_some());
    }

    #[gpui::test]
    fn moving_to_another_emoji_replaces_the_target_and_then_closes(cx: &mut gpui::TestAppContext) {
        let (view, cx, _) = hover_fixture(cx);
        advance(cx, 210);
        let next = crate::ui::anchor::bounds("reaction-chip-495-1").unwrap();
        cx.simulate_mouse_move(next.center(), None, Default::default());
        advance(cx, 210);
        view.read_with(cx, |home, _| assert_eq!(home.reaction_hover.open.as_ref().unwrap().emoji, "👍"));
        cx.simulate_mouse_move(point(px(32.0), px(120.0)), None, Default::default());
        advance(cx, 110);
        assert!(cx.debug_bounds("reaction-popup").is_none());
    }

    #[gpui::test]
    fn leaving_chat_with_the_pointer_on_the_card_dismisses_it(cx: &mut gpui::TestAppContext) {
        let (view, cx, _) = hover_fixture(cx);
        advance(cx, 210);
        let popup = cx.debug_bounds("reaction-popup").unwrap();
        cx.simulate_mouse_move(popup.center(), None, Default::default());
        view.update(cx, |home, cx| home.select(None, cx));
        advance(cx, 10);
        assert!(cx.debug_bounds("reaction-popup").is_none());
        assert!(view.read_with(cx, |home, _| home.reaction_hover.open.is_none()));
    }

    #[gpui::test]
    fn settings_dismisses_an_open_card_and_does_not_restore_it(cx: &mut gpui::TestAppContext) {
        let (view, cx, _) = hover_fixture(cx);
        advance(cx, 210);
        let popup = cx.debug_bounds("reaction-popup").unwrap();
        cx.simulate_mouse_move(popup.center(), None, Default::default());
        for settings in [Some(crate::user_settings::SettingsState::new()), None] {
            view.update(cx, |home, cx| {
                home.settings = settings;
                cx.notify();
            });
            advance(cx, 10);
            assert!(cx.debug_bounds("reaction-popup").is_none());
            assert!(view.read_with(cx, |home, _| home.reaction_hover.open.is_none()));
        }
    }

    #[gpui::test]
    fn unmounting_the_chip_during_the_delay_cancels_the_popup(cx: &mut gpui::TestAppContext) {
        let (view, cx, _) = hover_fixture(cx);
        advance(cx, 100);
        view.update(cx, |home, cx| {
            home.open_rows_mut().unwrap()[495].reactions.clear();
            cx.notify();
        });
        cx.update(|window, cx| window.draw(cx).clear());
        advance(cx, 150);
        view.read_with(cx, |home, _| {
            assert!(home.reaction_hover.chip.is_none());
            assert!(home.reaction_hover.open.is_none());
        });
        assert!(cx.debug_bounds("reaction-popup").is_none());
    }

    #[gpui::test]
    fn clicking_a_name_dismisses_the_card_and_only_opens_the_profile(cx: &mut gpui::TestAppContext) {
        let (view, cx, _) = hover_fixture(cx);
        crate::server_tag::seed_test_tag(REACTOR_ID);
        advance(cx, 210);
        let name = cx.debug_bounds("reaction-user-0").unwrap();
        assert!(cx.debug_bounds("server-tag-pill").is_none());
        cx.simulate_mouse_move(name.center(), None, Default::default());
        cx.simulate_click(name.center(), Default::default());
        view.read_with(cx, |home, _| {
            assert_eq!(home.user_popover.as_ref().map(|p| p.user_id), Some(REACTOR_ID));
            assert!(home.reactions_dialog.is_none());
            assert!(home.reaction_hover.open.is_none());
            assert!(!home.reaction_hover.card_hovered);
        });
        crate::server_tag::reset();
    }

    #[gpui::test]
    fn clicking_the_card_opens_details_and_allows_the_next_hover(cx: &mut gpui::TestAppContext) {
        let (view, cx, chip) = hover_fixture(cx);
        advance(cx, 210);
        let popup = cx.debug_bounds("reaction-popup").unwrap();
        let emoji = point(popup.left() + px(32.0), popup.center().y);
        cx.simulate_mouse_move(emoji, None, Default::default());
        cx.simulate_click(emoji, Default::default());
        view.update(cx, |home, cx| {
            assert!(home.reactions_dialog.is_some());
            assert!(!home.reaction_hover.card_hovered);
            assert!(home.reaction_hover.open.is_none());
            home.close_reactions_dialog(cx);
        });
        cx.run_until_parked();
        cx.simulate_mouse_move(chip.center(), None, Default::default());
        advance(cx, 210);
        assert!(cx.debug_bounds("reaction-popup").is_some());
    }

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
                message_id: message_id.clone(), emoji, count: 1, at, window: Default::default(),
            });
            view.reaction_hover.chip = view.reaction_hover.open.clone();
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
            assert!(view.reaction_hover.chip.is_none());
            assert!(!view.reaction_hover.cache.contains_key(&key));
            assert!(!view.reaction_hover.card_hovered);
            assert!(!view.reaction_hover.loading);
        });
    }
}
