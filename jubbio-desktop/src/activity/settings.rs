//! The parts of React `GameActivitySettings` around the switches: what is being played, the search that sets an activity
//! by hand, and the note about detection.

use crate::home::HomeView;
use crate::rest::game_activity::GameSearchResult;
use crate::theme::{alpha, inter, Theme};
use crate::ui::icon;
use gpui::{div, prelude::*, px, AnyElement, Context, FontWeight, SharedString};
use std::time::Duration;

pub(crate) struct GameSearch {
    input: gpui::Entity<crate::input::TextInput>,
    results: Vec<GameSearchResult>,
    searching: bool,
    task: Option<gpui::Task<()>>,
}

fn card() -> gpui::Div {
    div().rounded(px(12.0)).border_1().border_color(Theme::border_default()).bg(alpha(Theme::surface_overlay(), 0.4))
}

impl HomeView {
    pub(crate) fn game_search_new(&mut self, cx: &mut Context<Self>) {
        let input = cx.new(|cx| {
            crate::input::TextInput::new(crate::i18n::tr("settings.searchGamesPlaceholder"), false, cx)
        });
        cx.subscribe(&input, |this, _, _: &crate::input::Edited, cx| this.game_search_edited(cx)).detach();
        if let Some(state) = self.settings.as_mut() {
            state.game_search = Some(GameSearch { input, results: Vec::new(), searching: false, task: None });
        }
    }

    fn game_search_edited(&mut self, cx: &mut Context<Self>) {
        let session = self.data().map(|data| data.session.clone());
        let Some(search) = self.settings.as_mut().and_then(|state| state.game_search.as_mut()) else { return };
        let query = search.input.read(cx).text().to_owned();
        search.task = None;
        search.searching = false;
        if query.trim().is_empty() {
            search.results.clear();
            cx.notify();
            return;
        }
        let Some(session) = session else { return };
        search.task = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(Duration::from_millis(300)).await;
            let _ = this.update(cx, |this, cx| {
                if let Some(search) = this.settings.as_mut().and_then(|state| state.game_search.as_mut()) {
                    search.searching = true;
                    cx.notify();
                }
            });
            let work = cx.background_spawn(async move {
                let api = crate::app_api::AppApi::for_session(session, 0)?;
                crate::rest::game_activity::search_games(&api, &query, Some(10))
            });
            let result = work.await;
            let _ = this.update(cx, |this, cx| {
                if let Some(search) = this.settings.as_mut().and_then(|state| state.game_search.as_mut()) {
                    search.searching = false;
                    search.results = result.map(|response| response.games).unwrap_or_default();
                    cx.notify();
                }
            });
        }));
        cx.notify();
    }

    fn game_search_picked(&mut self, game: GameSearchResult, cx: &mut Context<Self>) {
        let message = crate::i18n::tr("settings.gameActivitySet").replace("{{game}}", &game.name);
        self.set_manual_game(game.id, game.name, game.cover_url);
        if let Some(search) = self.settings.as_mut().and_then(|state| state.game_search.as_mut()) {
            search.results.clear();
            search.task = None;
            search.input.clone().update(cx, |input, cx| input.set_text("", cx));
        }
        self.toast(crate::auth::ToastKind::Success, &message, "", cx);
        cx.notify();
    }

    /// The game being played, as the same card profiles show.
    pub(crate) fn game_playing_card(&mut self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let (name, image, since) = self.realtime.games.now_playing()?;
        let activity = super::Activity { name, image, start: Some(since), listening: None };
        Some(div().mt(px(16.0)).child(self.activity_card("game-settings", &activity, cx)).into_any_element())
    }

    pub(crate) fn game_search_section(&mut self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let search = self.settings.as_ref()?.game_search.as_ref()?;
        let (input, results, searching) = (search.input.clone(), search.results.clone(), search.searching);
        let rows: Vec<AnyElement> = results
            .into_iter()
            .map(|game| {
                let picture = self.avatar_shaped(game.icon_url.as_deref(), &game.name, 32.0, 12.0, Some(6.0), cx);
                let name = SharedString::from(game.name.clone());
                let genres = (!game.genres.is_empty()).then(|| SharedString::from(game.genres.join(", ")));
                div()
                    .id(SharedString::from(format!("ga-result-{}", game.id)))
                    .flex()
                    .items_center()
                    .gap(px(12.0))
                    .px(px(12.0))
                    .py(px(8.0))
                    .cursor_pointer()
                    .hover(|s| s.bg(alpha(Theme::surface_overlay(), 0.8)))
                    .child(div().flex_none().child(picture))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .flex_col()
                            .child(
                                div()
                                    .text_size(px(14.0))
                                    .font(inter(FontWeight::MEDIUM))
                                    .text_color(Theme::text_primary())
                                    .truncate()
                                    .child(name),
                            )
                            .children(genres.map(|genres| {
                                div().text_size(px(12.0)).text_color(Theme::text_muted()).truncate().child(genres)
                            })),
                    )
                    .on_click(cx.listener(move |this, _, _, cx| this.game_search_picked(game.clone(), cx)))
                    .into_any_element()
            })
            .collect();
        Some(
            div()
                .flex()
                .flex_col()
                .child(
                    crate::ui::SectionHeader::new(crate::i18n::tr("settings.searchGames"))
                        .icon("icons/solar-magnifer-bold-duotone.svg")
                        .description(crate::i18n::tr("settings.searchGamesDesc"))
                        .mb(16.0)
                        .element(),
                )
                .child(
                    card()
                        .flex()
                        .items_center()
                        .gap(px(8.0))
                        .px(px(12.0))
                        .py(px(8.0))
                        .text_size(px(14.0))
                        .child(icon("icons/solar-magnifer-bold-duotone.svg", 16.0, Theme::text_muted()))
                        .child(div().flex_1().min_w_0().child(input))
                        .children(searching.then(|| crate::ui::spinner("ga-searching", 16.0, Theme::text_muted()))),
                )
                .children((!rows.is_empty()).then(|| {
                    card().id("ga-results").mt(px(8.0)).max_h(px(240.0)).overflow_y_scroll().children(rows)
                }))
                .into_any_element(),
        )
    }

    pub(crate) fn game_activity_note(&self) -> AnyElement {
        card()
            .flex()
            .items_start()
            .gap(px(12.0))
            .p(px(12.0))
            .child(icon("icons/solar-danger-circle-bold-duotone.svg", 16.0, Theme::text_muted()))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .text_size(px(12.0))
                    .text_color(Theme::text_muted())
                    .child(crate::i18n::tr("settings.gameActivityInfo")),
            )
            .into_any_element()
    }
}
