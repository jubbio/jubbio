use super::{
    model::{Filter, Preferences},
    *,
};
use crate::{
    chat::emoji_picker::{picker_header, picker_input, picker_search},
    input::{Cancel, Edited, Submit, TextInput},
    theme::tw,
};
use gpui::{linear_color_stop, linear_gradient, point, relative, rgb, Entity, ScrollHandle};

const PICKER_RADIUS: f32 = 16.;
const PICKER_INNER_RADIUS: f32 = PICKER_RADIUS - 1.;

// VoiceAppPicker.tsx uses a six-stop mask over the left half of each list card.
// GPUI gradients have two stops, so paint adjoining spans over the image and
// its bottom shading. The labels are drawn afterwards and stay fully opaque.
fn list_art_fade(base: gpui::Rgba) -> impl IntoElement {
    const MASK: [(f32, f32); 6] = [
        (0.18, 1.),
        (0.32, 14. / 15.),
        (0.48, 9. / 15.),
        (0.60, 5. / 15.),
        (0.76, 2. / 15.),
        (1., 0.),
    ];
    gpui::canvas(
        |_, _, _| (),
        move |bounds, _, window, _| {
            let x = |fraction: f32| bounds.left() + bounds.size.width * fraction;
            for (&(start, from), &(end, to)) in MASK.iter().zip(&MASK[1..]) {
                let span = gpui::Bounds::from_corners(
                    point(x(start), bounds.top()),
                    point(x(end), bounds.bottom()),
                );
                window.paint_quad(gpui::fill(span, linear_gradient(
                    90.,
                    linear_color_stop(alpha(base, 1. - from), 0.),
                    linear_color_stop(alpha(base, 1. - to), 1.),
                )));
            }
        },
    )
    .absolute()
    .inset_0()
}

#[cfg(all(test, debug_assertions))]
mod interaction;

pub(super) struct Picker {
    account: i64,
    input: Entity<TextInput>,
    prefs: Preferences,
    filter: Filter,
    selected: Option<App>,
    scroll: ScrollHandle,
    pub(super) submit: Option<App>,
}

impl Picker {
    fn reset(&mut self) {
        self.selected = None;
        self.scroll.set_offset(point(px(0.), px(0.)));
    }

    fn path(id: i64) -> Option<std::path::PathBuf> {
        if id <= 0 {
            return None;
        }
        Some(crate::platform::prefs_dir()?.join(format!("jubbio.voice-apps.v1.{id}.json")))
    }

    fn read(id: i64) -> Preferences {
        let saved = Self::path(id)
            .and_then(|path| std::fs::read(path).ok())
            .and_then(|bytes| serde_json::from_slice::<serde_json::Value>(&bytes).ok())
            .unwrap_or_default();
        let ids = |field: &str| {
            let mut list = Vec::new();
            for app in saved[field]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|v| App::read(v.as_str()?))
            {
                if !list.contains(&app) {
                    list.push(app);
                }
            }
            list
        };
        Preferences {
            favorites: ids("favorites"),
            recent: ids("recent"),
            grid: saved["grid"] == true,
        }
    }

    fn save(&self) {
        let Some(path) = Self::path(self.account) else { return };
        let Some(dir) = path.parent() else { return };
        let ids = |list: &[App]| list.iter().copied().map(App::id).collect::<Vec<_>>();
        let value = serde_json::json!({
            "grid": self.prefs.grid, "recent": ids(&self.prefs.recent), "favorites": ids(&self.prefs.favorites),
        });
        if std::fs::create_dir_all(dir).is_ok() {
            let _ = std::fs::write(path, value.to_string());
        }
    }

    fn selected_filter(&self, eligible: &[App]) -> Filter {
        match self.filter {
            Filter::Category(id) if !eligible.contains(&id) => Filter::All,
            filter => filter,
        }
    }

    fn results(&self, eligible: &[App], social: bool, cx: &Context<HomeView>) -> Vec<App> {
        self.prefs.matches(
            eligible,
            self.selected_filter(eligible),
            self.input.read(cx).text(),
            |app| {
                let official = if app != App::Social {
                    tr("roomActivities.official")
                } else {
                    ""
                };
                let keywords = match app {
                    App::Seyir => "YouTube video TV".into(),
                    App::Tuval => "whiteboard canvas".into(),
                    App::Social => format!("3D 3B {}", tr("socialRoom.camp")),
                };
                [
                    app.name(),
                    app.description(social),
                    app.action(social),
                    Filter::Category(app).label(),
                    official,
                    &keywords,
                ]
                .join(" ")
            },
        )
    }
}

impl App {
    fn description(self, social: bool) -> &'static str {
        tr(match self {
            Self::Seyir => "roomActivities.watchDescription",
            Self::Tuval => "roomActivities.drawDescription",
            Self::Social if social => "socialRoom.classicHint",
            Self::Social => "roomActivities.socialDescription",
        })
    }

    fn action_icon(self, social: bool) -> &'static str {
        match self {
            Self::Seyir => "icons/solar-play-bold.svg",
            Self::Tuval => "icons/solar-pen-bold.svg",
            Self::Social if social => "icons/solar-widget-bold-duotone.svg",
            Self::Social => "icons/solar-box-minimalistic-bold.svg",
        }
    }
}

impl Filter {
    fn label(self) -> &'static str {
        tr(match self {
            Self::All => "appDiscovery.title",
            Self::Favorites => "chat.favorites",
            Self::Recent => "chat.recentlyUsed",
            Self::Category(App::Seyir) => "search.media",
            Self::Category(App::Tuval) => "appDiscovery.categories.utility",
            Self::Category(App::Social) => "appDiscovery.categories.social",
        })
    }

    fn icon(self) -> &'static str {
        match self {
            Self::All => "icons/solar-widget-bold-duotone.svg",
            Self::Favorites => "icons/solar-star-bold-duotone.svg",
            Self::Recent => "icons/solar-history-bold-duotone.svg",
            Self::Category(App::Seyir) => "icons/solar-clapperboard-play-bold-duotone.svg",
            Self::Category(App::Tuval) => "icons/solar-palette-bold-duotone.svg",
            Self::Category(App::Social) => "icons/solar-users-group-rounded-bold-duotone.svg",
        }
    }
}

fn header_button(id: &'static str, glyph: &'static str, label: &'static str) -> gpui::Stateful<gpui::Div> {
    div()
        .id(id)
        .debug_selector(|| id.into())
        .size(px(36.))
        .flex_none()
        .flex()
        .items_center()
        .justify_center()
        .rounded(px(8.))
        .cursor_pointer()
        .hover(|s| s.bg(Theme::surface_inset()))
        .child(icon(glyph, 20., Theme::text_secondary()))
        .simple_tooltip(format!("{id}-tip"), label)
}

impl HomeView {
    fn voice_app_card(
        &self,
        app: App,
        grid: bool,
        card_width: f32,
        favorite: bool,
        selected: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let social = self.voice.social.is_some();
        let narrow = card_width < if grid { 215. } else { 360. };
        let category = Filter::Category(app);
        let official = app != App::Social;
        let left = if narrow { 0.32 } else { 0.30 };
        let ink = tw::white();
        let lime = rgb(0xbef264);
        let base = rgb(0x15161f);
        let name = format!("voice-app-{}", app.id());
        let group = SharedString::from(name.clone());
        // Clipping is rectangular, so each layer of the picture carries the card's inner corners itself.
        let corners = move |d: gpui::Div| {
            d.rounded_tl(px(15.)).rounded_bl(px(15.)).when(grid, |d| d.rounded_tr(px(15.)).rounded_br(px(15.)))
        };
        let art = div()
            .absolute()
            .top_0()
            .bottom_0()
            .left_0()
            .w(relative(if grid { 1. } else { 0.5 }))
            .overflow_hidden()
            .child(
                img(app.image())
                    .size_full()
                    .object_fit(ObjectFit::Cover)
                    .rounded_tl(px(15.))
                    .rounded_bl(px(15.))
                    .when(grid, |d| d.rounded_tr(px(15.)).rounded_br(px(15.))),
            )
            .child(corners(div().absolute().inset_0()).bg(linear_gradient(
                0.,
                linear_color_stop(alpha(tw::black(), 0.90), 0.),
                linear_color_stop(alpha(tw::black(), 0.), if grid { 0.86 } else { 0.48 }),
            )))
            .when(!grid, |d| d.child(list_art_fade(base)))
            .when(grid, |d| {
                d.child(
                    corners(div().absolute().inset_0())
                        .bg(alpha(tw::black(), 0.53))
                        .opacity(if selected { 1. } else { 0. })
                        .group_hover(group.clone(), |s| s.opacity(1.)),
                )
            });
        let copy = div()
            .relative()
            .w_full()
            .min_w_0()
            .flex()
            .flex_col()
            .when(!grid, |d| {
                d.pl(relative(left)).pr(px(if narrow { 10. } else { 16. })).py(px(10.))
            })
            .when(grid, |d| {
                d.mb(px(10.))
                    .pr(px(4.))
                    .opacity(if selected { 1. } else { 0. })
                    .group_hover(group.clone(), |s| s.opacity(1.))
            })
            .when(!grid, |d| {
                d.child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(6.))
                        .pr(px(30.))
                        .mb(px(if narrow { 6. } else { 10. }))
                        .text_color(alpha(ink, 0.90))
                        .font_weight(FontWeight::MEDIUM)
                        .text_size(px(11.))
                        .line_height(px(16.))
                        .child(icon(category.icon(), 16., lime))
                        .child(div().truncate().child(category.label()))
                        .when(official && !narrow, |d| {
                            d.child(div().text_color(alpha(ink, 0.7)).child("·  Jubbio"))
                        }),
                )
            })
            .child(
                div()
                    .min_w_0()
                    .flex()
                    .items_center()
                    .gap(px(6.))
                    .text_size(px(if card_width < 225. { 15. } else { 17. }))
                    .line_height(px(if card_width < 225. { 19. } else { 22. }))
                    .font_weight(FontWeight::BOLD)
                    .child(div().line_clamp(2).child(app.name()))
                    .when(official, |d| {
                        d.child(icon("icons/solar-verified-check-bold.svg", 16., rgb(0x46bfff)))
                    }),
            )
            .child(
                div()
                    .mt(px(2.))
                    .text_size(px(if narrow { 12. } else { 13. }))
                    .line_height(px(if narrow { 16. } else { 18. }))
                    .text_color(alpha(ink, 0.85))
                    .line_clamp(3)
                    .child(app.description(social)),
            );
        let action = div()
            .flex()
            .items_center()
            .gap(px(if narrow { 4. } else { 6. }))
            .when(!grid, |d| {
                d.absolute()
                    .left(px(if narrow { 8. } else { 12. }))
                    .bottom(px(if narrow { 8. } else { 12. }))
                    .max_w(relative(left - 0.045))
            })
            .font_weight(FontWeight::BOLD)
            .text_size(px(if grid {
                if narrow {
                    12.
                } else {
                    14.
                }
            } else if narrow {
                11.
            } else {
                12.
            }))
            .line_height(px(if narrow && !grid { 14. } else { 16. }))
            .when(grid || card_width >= 310., |d| {
                d.child(icon(
                    app.action_icon(social),
                    if narrow && !grid { 14. } else { 16. },
                    lime,
                ))
            })
            .child(div().min_w_0().line_clamp(3).child(app.action(social)));
        let favorite_label = tr(if favorite {
            "profileModal.removeFromFavorites"
        } else {
            "profileModal.addToFavorites"
        });
        let star = div()
            .id(SharedString::from(format!("{name}-star")))
            .debug_selector(|| format!("{name}-star"))
            .absolute()
            .right(px(8.))
            .top(px(8.))
            .size(px(32.))
            .rounded_full()
            .flex()
            .items_center()
            .justify_center()
            .cursor_pointer()
            .occlude()
            .when(grid, |d| d.bg(alpha(tw::black(), 0.5)))
            .hover(move |s| {
                s.bg(if grid {
                    alpha(tw::black(), 0.75)
                } else {
                    alpha(tw::white(), 0.12)
                })
            })
            .child(icon(
                if favorite {
                    "icons/solar-star-bold.svg"
                } else {
                    "icons/solar-star-linear.svg"
                },
                18.,
                if favorite {
                    tw::amber_400()
                } else if grid {
                    ink
                } else {
                    alpha(ink, 0.65)
                },
            ))
            .simple_tooltip(format!("{name}-star-tip"), favorite_label)
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .on_click(cx.listener(move |this, _, _, cx| {
                cx.stop_propagation();
                if let Some(p) = &mut this.voice.panel.apps.picker {
                    p.prefs.star(app);
                    p.save();
                    p.selected = None;
                    cx.notify();
                }
            }));
        div()
            .id(group.clone())
            .debug_selector(move || name.clone())
            .group(group)
            .relative()
            .flex_1()
            .min_w_0()
            .flex()
            .flex_col()
            .rounded(px(16.))
            .overflow_hidden()
            .border_1()
            // Keep the fade target identical to the text side, including on hover.
            // A raised border would tint the card underneath the artwork.
            .when(!grid, |d| d.border_flat())
            .border_color(if selected {
                Theme::accent_primary()
            } else {
                Theme::border_subtle()
            })
            .bg(base)
            .text_color(ink)
            .cursor_pointer()
            .hover(|s| s.border_color(alpha(tw::white(), 0.35)))
            .when(grid, |d| {
                d.justify_end().p(px(if narrow { 12. } else { 14. })).h(px(180.))
            })
            .when(!grid, |d| {
                d.justify_center().min_h(px(if narrow { 122. } else { 132. }))
            })
            .child(art)
            .child(copy)
            .child(action)
            .child(star)
            .on_click(cx.listener(move |this, _, window, cx| this.choose_voice_app(app, window, cx)))
            .into_any_element()
    }

    pub(in crate::voice) fn toggle_voice_apps(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.voice.panel.apps.picker.take().is_some() {
            cx.notify();
            return;
        }
        let eligible = self.voice_apps();
        if eligible.is_empty() {
            return;
        }
        if eligible == [App::Social] {
            self.toggle_social(window, cx);
            return;
        }
        let account = if cfg!(debug_assertions) && self.voice.guild_id.as_deref() == Some("preview") {
            0
        } else if let Some(account) = self.data().map(|data| data.me.id) {
            account
        } else {
            return;
        };
        self.open_menu = None;
        if self.voice.soundboard_open {
            self.toggle_voice_soundboard(cx);
        }
        self.voice.panel.apps.roster = None;
        self.start_app_picker(account, window, cx);
    }

    fn start_app_picker(&mut self, account: i64, window: &mut Window, cx: &mut Context<Self>) {
        let input = cx.new(|cx| picker_input(tr("appDiscovery.searchPlaceholder"), cx).with_max_len(256));
        input.read(cx).focus(window);
        cx.subscribe(&input, |this, _, _: &Edited, cx| {
            if let Some(p) = &mut this.voice.panel.apps.picker {
                p.reset();
            }
            cx.notify();
        })
        .detach();
        cx.subscribe(&input, |this, _, _: &Cancel, cx| {
            this.voice.panel.apps.picker = None;
            cx.notify();
        })
        .detach();
        cx.subscribe(&input, |this, _, _: &Submit, cx| {
            let apps = this.voice_apps();
            let Some(p) = &mut this.voice.panel.apps.picker else {
                return;
            };
            let results = p.results(&apps, this.voice.social.is_some(), cx);
            p.submit = p.selected.filter(|id| results.contains(id)).or_else(|| {
                if p.input.read(cx).text().trim().is_empty() {
                    None
                } else {
                    results.first().copied()
                }
            });
            cx.notify();
        })
        .detach();
        self.voice.panel.apps.picker = Some(Picker {
            account,
            input,
            prefs: Picker::read(account),
            filter: Filter::All,
            selected: None,
            submit: None,
            scroll: ScrollHandle::new(),
        });
        cx.notify();
    }

    pub(super) fn choose_voice_app(&mut self, app: App, window: &mut Window, cx: &mut Context<Self>) {
        if !self.voice_apps().contains(&app) {
            return;
        }
        let Some(picker) = self.voice.panel.apps.picker.as_mut() else {
            return;
        };
        picker.prefs.launch(app);
        picker.save();
        self.launch_voice_app(app, window, cx);
    }

    #[cfg(debug_assertions)]
    pub(in crate::voice) fn voice_app_picker_preview(
        &mut self,
        mode: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.start_app_picker(0, window, cx);
        if let Some(picker) = &mut self.voice.panel.apps.picker {
            picker.prefs.grid = mode.contains("grid");
            if mode.contains("empty") {
                picker.filter = Filter::Favorites;
            } else if mode.contains("search") {
                picker.input.update(cx, |input, cx| input.set_text("YouTube", cx));
            } else {
                picker.prefs.star(App::Seyir);
            }
        }
    }

    pub(in crate::voice) fn voice_app_picker_panel(
        &mut self,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let p = self.voice.panel.apps.picker.as_ref()?;
        let apps = self.voice_apps();
        if apps.is_empty()
            || apps == [App::Social]
            || (p.account != 0 && self.data().map(|d| d.me.id) != Some(p.account))
        {
            self.voice.panel.apps.picker = None;
            return None;
        }
        let viewport = window.viewport_size();
        let bounds = crate::ui::anchor::bounds("voice-bar-apps");
        let center = bounds.map_or(viewport.width * 0.5, |bounds| bounds.center().x);
        let bottom = bounds.map_or(viewport.height - px(78.), |bounds| bounds.top() - px(12.));
        let width = (viewport.width - px(20.)).min(px(576.)).max(px(1.));
        let height = (viewport.height * 0.75).min(px(530.)).min(bottom - px(10.)).max(px(1.));
        let left = (center - width * 0.5)
            .min(viewport.width - width - px(10.))
            .max(px(10.));
        let grid = p.prefs.grid;
        let columns = if grid && viewport.width >= px(480.) { 2 } else { 1 };
        // The card responds to its own content width after the sidebar,
        // container border, padding, grid gap and each card's border.
        let card_width = (f32::from(width) - 74. - if columns == 2 { 12. } else { 0. }) / columns as f32 - 2.;
        let social = self.voice.social.is_some();
        let selected = p.selected_filter(&apps);
        let results = p.results(&apps, social, cx);
        let query = p.input.read(cx).text().trim().to_string();
        let scroll = p.scroll.clone();
        let input = p.input.clone();
        let header = picker_header()
            .rounded_tl(px(PICKER_INNER_RADIUS))
            .rounded_tr(px(PICKER_INNER_RADIUS))
            .border_b_1()
            .border_color(Theme::border_default())
            .child(picker_search(&input, None, window, cx))
            .child(
                header_button(
                    "voice-app-layout",
                    if grid {
                        "icons/solar-list-bold-duotone.svg"
                    } else {
                        "icons/solar-widget-2-bold-duotone.svg"
                    },
                    tr(if grid { "forum.layout.list" } else { "forum.layout.grid" }),
                )
                .on_click(cx.listener(|this, _, _, cx| {
                    if let Some(p) = &mut this.voice.panel.apps.picker {
                        p.prefs.grid = !p.prefs.grid;
                        p.save();
                        p.reset();
                        cx.notify();
                    }
                })),
            )
            .child(
                header_button("voice-app-close", "icons/lucide-x.svg", tr("common.close")).on_click(cx.listener(
                    |this, _, _, cx| {
                        this.voice.panel.apps.picker = None;
                        cx.notify();
                    },
                )),
            );
        let filters = [Filter::All, Filter::Favorites, Filter::Recent]
            .into_iter()
            .chain(apps.iter().copied().map(Filter::Category));
        let mut rail = div()
            .id("voice-app-filters")
            .w(px(48.))
            .h_full()
            .flex_none()
            .flex()
            .flex_col()
            .items_center()
            .overflow_y_scroll()
            .py(px(6.))
            .rounded_bl(px(PICKER_INNER_RADIUS))
            .border_r_1()
            .border_color(Theme::border_default())
            .bg(alpha(Theme::surface_base(), 0.5));
        for (index, filter) in filters.enumerate() {
            let chosen = selected == filter;
            if index == 3 {
                rail = rail.child(
                    div()
                        .flex_none()
                        .w(px(24.))
                        .h(px(1.))
                        .my(px(8.))
                        .bg(Theme::border_default()),
                );
            }
            rail = rail.child(
                div()
                    .id(("voice-app-filter", index))
                    .debug_selector(move || format!("voice-app-filter-{index}"))
                    .w_full()
                    .h(px(36.))
                    .flex_none()
                    .flex()
                    .items_center()
                    .justify_center()
                    .border_l_2()
                    .border_color(if chosen {
                        alpha(Theme::accent_primary(), 0.70)
                    } else {
                        gpui::transparent_black().into()
                    })
                    .cursor_pointer()
                    .when(chosen, |d| d.bg(Theme::accent_subtle()))
                    .when(!chosen, |d| d.hover(|h| h.bg(alpha(Theme::surface_inset(), 0.40))))
                    .child(icon(
                        filter.icon(),
                        20.,
                        if chosen {
                            Theme::accent_primary_text()
                        } else {
                            Theme::text_secondary()
                        },
                    ))
                    .simple_tooltip(format!("voice-app-filter-tip-{index}"), filter.label())
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if let Some(p) = &mut this.voice.panel.apps.picker {
                            p.filter = filter;
                            p.reset();
                            cx.notify();
                        }
                    })),
            );
        }
        let title = div()
            .w_full()
            .min_w_0()
            .h(px(44.))
            .flex_none()
            .flex()
            .items_center()
            .gap(px(8.))
            .px(px(16.))
            .child(
                div()
                    .min_w_0()
                    .truncate()
                    .text_size(px(15.))
                    .font_weight(FontWeight::BOLD)
                    .text_color(Theme::text_primary())
                    .child(selected.label()),
            )
            .child(
                div()
                    .text_size(px(12.))
                    .text_color(Theme::text_tertiary())
                    .child(results.len().to_string()),
            )
            .child(div().flex_1())
            .children(
                self.voice
                    .channel_name
                    .clone()
                    .filter(|_| width > px(400.))
                    .map(|name| {
                        div()
                            .max_w(relative(0.45))
                            .min_w_0()
                            .flex()
                            .items_center()
                            .gap(px(6.))
                            .text_size(px(12.))
                            .text_color(Theme::text_tertiary())
                            .child(icon("icons/solar-volume-loud-bold.svg", 14., Theme::text_tertiary()))
                            .child(div().truncate().child(name))
                    }),
            );
        let mut body = div()
            .id("voice-app-results")
            .flex_1()
            .h_full()
            .min_w_0()
            .flex()
            .flex_col()
            .px(px(12.))
            .pb(px(12.))
            .gap(px(if grid { 12. } else { 10. }))
            .overflow_y_scroll()
            .track_scroll(&scroll);
        if results.is_empty() {
            let hint = if !query.is_empty() {
                crate::i18n::format("appDiscovery.noResultsDesc", &[("query", &query)])
            } else {
                tr(if selected == Filter::Recent {
                    "roomActivities.noRecent"
                } else {
                    "roomActivities.noFavorites"
                })
                .to_string()
            };
            body = body.child(
                div()
                    .debug_selector(|| "voice-app-empty".into())
                    .flex_1()
                    .min_h(px(144.))
                    .flex()
                    .flex_col()
                    .items_center()
                    .justify_center()
                    .px(px(16.))
                    .gap(px(12.))
                    .text_center()
                    .text_size(px(14.))
                    .text_color(Theme::text_secondary())
                    .child(icon(
                        if query.is_empty() {
                            selected.icon()
                        } else {
                            "icons/solar-magnifer-bold-duotone.svg"
                        },
                        40.,
                        Theme::text_muted(),
                    ))
                    .child(div().max_w(px(320.)).line_clamp(3).child(hint))
                    .child(
                        div()
                            .id("voice-app-reset")
                            .cursor_pointer()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(Theme::accent_primary_text())
                            .hover(|h| h.underline())
                            .child(tr("store.allApps"))
                            .on_click(cx.listener(move |this, _, window, cx| {
                                if let Some(p) = &mut this.voice.panel.apps.picker {
                                    p.filter = Filter::All;
                                    p.reset();
                                    p.input.update(cx, |input, cx| {
                                        input.clear(cx);
                                        input.focus(window);
                                    });
                                    cx.notify();
                                }
                            })),
                    ),
            );
        } else {
            for row in results.chunks(columns) {
                let mut seats = div().w_full().flex_none().grid().grid_cols(columns as u16).gap(px(12.));
                for &app in row {
                    seats = seats.child(self.voice_app_card(
                        app,
                        grid,
                        card_width,
                        p.prefs.favorites.contains(&app),
                        p.selected == Some(app),
                        cx,
                    ));
                }
                body = body.child(seats);
            }
        }
        let content = div()
            .relative()
            .flex_1()
            .min_h_0()
            .flex()
            .child(body)
            .child(crate::ui::scrollbar::div_scrollbar("voice-apps-scroll", &scroll));
        let view = cx.entity().downgrade();
        Some(
            crate::ui::popover(point(left, bottom))
                .anchor(gpui::Corner::BottomLeft)
                .width(width)
                .bare()
                .on_dismiss(move |window, cx| {
                    if bounds.is_some_and(|b| b.contains(&window.mouse_position())) {
                        return;
                    }
                    let _ = view.update(cx, |this, cx| {
                        this.voice.panel.apps.picker = None;
                        cx.notify();
                    });
                })
                .child(
                    div()
                        .id("voice-apps-picker")
                        .debug_selector(|| "voice-apps-picker".into())
                        .w_full()
                        .h(height)
                        .flex()
                        .flex_col()
                        .overflow_hidden()
                        .rounded(px(PICKER_RADIUS))
                        .shadow_xl()
                        .border_1()
                        .border_color(Theme::border_default())
                        .bg(Theme::surface_raised())
                        .capture_key_down(cx.listener(move |this, event: &gpui::KeyDownEvent, _, cx| {
                            let Some(p) = &mut this.voice.panel.apps.picker else {
                                return;
                            };
                            if !matches!(event.keystroke.key.as_str(), "up" | "down") || results.is_empty() {
                                return;
                            }
                            let down = event.keystroke.key == "down";
                            let next = results
                                .iter()
                                .position(|id| Some(*id) == p.selected)
                                .map(|i| {
                                    if down {
                                        (i + 1).min(results.len() - 1)
                                    } else {
                                        i.saturating_sub(1)
                                    }
                                })
                                .unwrap_or(0);
                            p.selected = Some(results[next]);
                            p.scroll.scroll_to_item(next / columns);
                            cx.stop_propagation();
                            cx.notify();
                        }))
                        .child(header)
                        .child(
                            div()
                                .flex_1()
                                .min_h_0()
                                .flex()
                                .child(rail)
                                .child(div().flex_1().min_w_0().flex().flex_col().child(title).child(content)),
                        ),
                )
                .into_any_element(),
        )
    }
}
