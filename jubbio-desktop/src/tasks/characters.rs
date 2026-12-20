//! Character reward teaser, backed by the same catalog as CharacterRewards.tsx.
use super::*;
use crate::rest::components::app::server::social::room_model::ItemCharacterId;
use crate::ui::Btn;

fn artwork(id: &ItemCharacterId) -> &'static str {
    match id {
        ItemCharacterId::Bird => "tasks/bird.png",
        ItemCharacterId::Bean => "tasks/bean.png",
        ItemCharacterId::Round | ItemCharacterId::Other => "tasks/round.png",
    }
}

pub(crate) struct State {
    catalog: Fetch<crate::rest::companion::CompanionCatalog>,
    pub(crate) characters_open: bool,
    companion: Fetch<crate::rest::companion::CompanionState>,
    character_busy: bool,
    catalog_request: u64,
    companion_request: u64,
    starter_confirm: Option<crate::rest::components::app::server::social::room_model::ItemCharacterId>,
    instance: u64,
    error: String,
}
impl Default for State {
    fn default() -> Self { Self {
            catalog: Fetch::Loading,
            characters_open: false,
            companion: Fetch::Loading,
            character_busy: false,
            catalog_request: 0,
            companion_request: 0,
            starter_confirm: None,
            instance: super::next_instance(), error: String::new(),
    } }
}

impl HomeView {
    pub(crate) fn tasks_load_catalog(&mut self, cx: &mut Context<Self>) {
        self.characters.get_or_insert_with(State::default);
        let Some(session) = self.data().map(|data| data.session.clone()) else {
            return;
        };
        let Some(state) = self.characters.as_mut() else { return };
        state.catalog = Fetch::Loading;
        state.catalog_request += 1;
        let request = state.catalog_request;
        let instance = state.instance;
        let work = cx.background_spawn(async move {
            let api = crate::app_api::AppApi::for_session(session, 0)?;
            crate::rest::companion::get_companion_catalog(&api)
        });
        cx.spawn(async move |this, cx| {
            let result = work.await;
            let _ = this.update(cx, |this, cx| {
                let Some(state) = this
                    .characters
                    .as_mut()
                    .filter(|state| state.instance == instance && state.catalog_request == request)
                else {
                    return;
                };
                state.catalog = match result {
                    Ok(catalog) => Fetch::Ready(catalog),
                    Err(error) => Fetch::Failed(error.message),
                };
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    pub(crate) fn tasks_open_characters(&mut self, cx: &mut Context<Self>) {
        if self.characters.is_none() { self.tasks_load_catalog(cx); }
        let Some(session) = self.data().map(|data| data.session.clone()) else {
            return;
        };
        let Some(state) = self.characters.as_mut() else { return };
        state.characters_open = true;
        state.companion = Fetch::Loading;
        state.companion_request += 1;
        let request = state.companion_request;
        state.error.clear();
        state.starter_confirm = None;
        let instance = state.instance;
        let work = cx.background_spawn(async move {
            let api = crate::app_api::AppApi::for_session(session, 0)?;
            crate::rest::companion::get_companion(&api)
        });
        cx.spawn(async move |this, cx| {
            let result = work.await;
            let _ = this.update(cx, |this, cx| {
                let Some(state) = this
                    .characters
                    .as_mut()
                    .filter(|state| state.instance == instance && state.companion_request == request)
                else {
                    return;
                };
                state.companion = match result {
                    Ok(value) => Fetch::Ready(value),
                    Err(error) => Fetch::Failed(error.message),
                };
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    pub(super) fn tasks_character_rewards(&self, cx: &mut Context<Self>) -> AnyElement {
        let price = self.characters.as_ref().and_then(|state| match &state.catalog {
            Fetch::Ready(catalog) => catalog
                .characters
                .iter()
                .map(|character| character.purchase_price.unwrap_or(character.unlock_price))
                .filter(|price| price.is_finite() && *price >= 0.0)
                .min_by(f64::total_cmp),
            _ => None,
        });
        let failed = self
            .characters
            .as_ref()
            .is_some_and(|state| matches!(state.catalog, Fetch::Failed(_)));
        let label: AnyElement = if let Some(price) = price {
            div()
                .child(s(&crate::i18n::format(
                    "tasks.characters.price",
                    &[("count", &price.to_string())],
                )))
                .into_any_element()
        } else if failed {
            div()
                .id("tasks-character-retry")
                .cursor_pointer()
                .underline()
                .child(s(crate::i18n::tr("referrals.retry")))
                .on_click(cx.listener(|this, _, _, cx| this.tasks_load_catalog(cx)))
                .into_any_element()
        } else {
            div()
                .w(px(128.0))
                .h(px(12.0))
                .rounded(px(4.0))
                .bg(Theme::surface_overlay())
                .into_any_element()
        };
        let portraits = div().relative().w(px(156.0)).h(px(72.0)).flex_none().children(
            [ItemCharacterId::Bird, ItemCharacterId::Bean, ItemCharacterId::Round]
                .iter()
                .enumerate()
                .map(|(i, id)| {
                    img(artwork(id))
                        .absolute()
                        .left(px(i as f32 * 48.0))
                        .w(px(60.0))
                        .h(px(72.0))
                        .object_fit(gpui::ObjectFit::Contain)
                }),
        );
        div()
            .w_full()
            .p(px(20.0))
            .rounded(px(16.0))
            .border_1()
            .border_color(Theme::border_default())
            .bg(Theme::surface_raised())
            .flex()
            .gap(px(20.0))
            .when(self.tasks_width() < 640.0, |d| d.flex_col())
            .when(self.tasks_width() >= 640.0, |d| d.items_center().justify_between())
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(16.0))
                    .min_w_0()
                    .child(portraits)
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .flex_col()
                            .child(
                                div()
                                    .text_size(px(16.0))
                                    .font(crate::theme::inter(FontWeight::SEMIBOLD))
                                    .text_color(Theme::text_primary())
                                    .child(s(crate::i18n::tr("tasks.characters.title"))),
                            )
                            .child(
                                div()
                                    .mt(px(4.0))
                                    .max_w(px(448.0))
                                    .text_size(px(12.0))
                                    .line_height(px(19.5))
                                    .text_color(Theme::text_muted())
                                    .child(s(crate::i18n::tr("tasks.characters.description"))),
                            )
                            .child(
                                div()
                                    .mt(px(8.0))
                                    .min_h(px(20.0))
                                    .flex()
                                    .items_center()
                                    .gap(px(6.0))
                                    .text_size(px(12.0))
                                    .font(crate::theme::tabular(crate::theme::inter(FontWeight::NORMAL)))
                                    .text_color(Theme::text_secondary())
                                    .child(crate::ui::JubitIcon::new().size(16.0))
                                    .child(label),
                            ),
                    ),
            )
            .child(
                div().flex_none().child(
                    DialogButton::new("tasks-characters-open", crate::i18n::tr("tasks.characters.open"))
                        .outline()
                        .compact(36.0, 14.0)
                        .trailing_icon("icons/lucide-arrow-up-right.svg")
                        .on_click(cx.listener(|this, _, _, cx| this.tasks_open_characters(cx))),
                ),
            )
            .into_any_element()
    }

    pub(crate) fn tasks_characters_dialog(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let state = self.characters.as_ref()?;
        if !state.characters_open { return None; }
        let close = cx.entity();
        let body = match (&state.catalog, &state.companion) {
            (Fetch::Ready(catalog), Fetch::Ready(companion)) => div()
                .flex()
                .flex_col()
                .gap(px(12.0))
                .when(catalog.nexus_discount_percent > 0.0, |d| {
                    let percent = crate::nexus::nexus_percentage(catalog.nexus_discount_percent as i64, crate::i18n::language());
                    d.child(div().text_size(px(13.)).whitespace_normal().text_color(Theme::accent_primary_text())
                        .child(format!("Nexus · {} · {percent}", crate::i18n::tr("subscription.feature.companionDiscountPercent"))))
                })
                .when(companion.needs_starter, |d| {
                    d.child(
                        div()
                            .text_size(px(13.0))
                            .line_height(px(20.0))
                            .text_color(Theme::text_secondary())
                            .child(s(crate::i18n::tr("characters.starter.body")))
                            .child(
                                div()
                                    .mt(px(8.0))
                                    .text_color(Theme::text_muted())
                                    .child(s(crate::i18n::tr("characters.starter.permanent"))),
                            ),
                    )
                })
                .children(
                    catalog
                        .characters
                        .iter()
                        .filter(|character| !matches!(character.id, ItemCharacterId::Other))
                        .map(|character| {
                            let owned = companion.characters.iter().any(|owned| owned.id == character.id);
                            let price = character.purchase_price.unwrap_or(character.unlock_price);
                            let eligible = !owned
                                && (companion.needs_starter
                                    || (!companion.in_debt && companion.balance as f64 >= price));
                            let id = character.id.clone();
                            let label = if companion.needs_starter {
                                crate::i18n::format(
                                    if state.starter_confirm.as_ref() == Some(&id) {
                                        "characters.confirmStart"
                                    } else {
                                        "characters.startWith"
                                    },
                                    &[("name", &character.name)],
                                )
                            } else {
                                crate::i18n::tr(if owned {
                                    "characters.state.owned"
                                } else {
                                    "characters.unlockButton"
                                })
                                .to_owned()
                            };
                            div()
                                .flex()
                                .items_center()
                                .gap(px(16.0))
                                .p(px(12.0))
                                .rounded(px(12.0))
                                .bg(Theme::surface_overlay())
                                .child(
                                    img(artwork(&id))
                                        .w(px(60.0))
                                        .h(px(72.0))
                                        .object_fit(gpui::ObjectFit::Contain),
                                )
                                .child(div().flex_1().child(s(&character.name)).child(
                                    div().text_size(px(12.0)).text_color(Theme::text_muted()).child(s(
                                        &if companion.needs_starter {
                                            crate::i18n::tr("characters.free").to_owned()
                                        } else {
                                            points(price as i64)
                                        },
                                    )),
                                ))
                                .child(
                                    Btn::new(ElementId::Name(format!("character-unlock-{id:?}").into()), s(&label))
                                        .disabled(!eligible || state.character_busy)
                                        .loading(state.character_busy)
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            this.tasks_unlock_character(id.clone(), price, cx)
                                        })),
                                )
                        }),
                )
                .into_any_element(),
            (Fetch::Failed(error), _) | (_, Fetch::Failed(error)) => div()
                .text_color(Theme::destructive())
                .child(s(error))
                .child(
                    Btn::new("character-data-retry", crate::i18n::tr("characters.retry")).on_click(cx.listener(
                        |this, _, _, cx| {
                            this.tasks_load_catalog(cx);
                            this.tasks_open_characters(cx);
                        },
                    )),
                )
                .into_any_element(),
            _ => div()
                .h(px(120.0))
                .flex()
                .items_center()
                .justify_center()
                .child(crate::ui::spinner("characters-loading", 32.0, Theme::accent_primary()))
                .into_any_element(),
        };
        Some(
            Dialog::new("tasks-characters")
                .plain()
                .max_width(600.0)
                .on_dismiss(move |_, cx| {
                    close.update(cx, |this, cx| {
                        if let Some(state) = this.characters.as_mut() {
                            if !state.character_busy {
                                state.characters_open = false;
                            }
                        }
                        cx.notify();
                    })
                })
                .child(
                    dialog_header()
                        .gap(px(6.0))
                        .child(dialog_title(crate::i18n::tr("characters.dialog.title"), 18.0))
                        .child(dialog_description(
                            crate::i18n::tr("characters.dialog.description"),
                            13.0,
                        )),
                )
                .child(
                    crate::ui::dialog::dialog_body()
                        .child(body)
                        .when(!state.error.is_empty(), |d| {
                            d.child(div().text_color(Theme::destructive()).child(s(&state.error)))
                        }),
                )
                .into_any_element(),
        )
    }

    fn tasks_unlock_character(&mut self, id: ItemCharacterId, price: f64, cx: &mut Context<Self>) {
        let Some(session) = self.data().map(|data| data.session.clone()) else {
            return;
        };
        let Some(state) = self.characters.as_mut() else { return };
        if state.character_busy {
            return;
        }
        let Fetch::Ready(companion) = &state.companion else {
            return;
        };
        let starter = companion.needs_starter;
        if companion.characters.iter().any(|owned| owned.id == id) {
            return;
        }
        if !starter && (companion.in_debt || (companion.balance as f64) < price) {
            return;
        }
        if starter && state.starter_confirm.as_ref() != Some(&id) {
            state.starter_confirm = Some(id);
            cx.notify();
            return;
        }
        state.character_busy = true;
        state.error.clear();
        let instance = state.instance;
        let work = cx.background_spawn(async move {
            let api = crate::app_api::AppApi::for_session(session, 0)?;
            if starter {
                crate::rest::companion::select_starter_character(&api, &id)?;
            } else {
                crate::rest::companion::unlock_character(&api, &id, Some(price))?;
            }
            crate::rest::companion::get_companion(&api)
        });
        cx.spawn(async move |this, cx| {
            let result = work.await;
            let _ = this.update(cx, |this, cx| {
                let Some(state) = this.characters.as_mut().filter(|state| state.instance == instance) else {
                    return;
                };
                state.character_busy = false;
                match result {
                    Ok(value) => state.companion = Fetch::Ready(value),
                    Err(error) => state.error = error.message,
                }
                this.load_tasks(cx);
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }
}
