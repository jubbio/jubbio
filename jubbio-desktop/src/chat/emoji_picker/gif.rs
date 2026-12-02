//! The GIF section of the picker (web `GifPicker.tsx`): a GIF / Favorites tab bar, the search box,
//! the category and trending start page, and two-column masonry results with the favourite
//! controls of every GIF. Choosing a GIF sends it as a message.
use super::EmojiPickerState;
use crate::{
    home::HomeView,
    input::{Edited, TextInput},
    rest::favorite_gifs::AddFavoriteGifPayload,
    rest::types::tenor::{TenorCategory, TenorGif},
    theme::{alpha, Theme},
    ui::icon,
};
use gpui::{
    div, linear_color_stop, linear_gradient, prelude::*, px, svg, AnyElement, Context, ElementId, Entity,
    FontWeight, ScrollHandle, SharedString,
};

const PAGE: i64 = 30;

pub(crate) struct GifSection {
    search: Entity<TextInput>,
    query: String,
    favorites_tab: bool,
    /// Web `showInitial`: the categories / trending start page.
    initial: bool,
    initial_loading: bool,
    requested: bool,
    categories: Vec<TenorCategory>,
    trending: Vec<String>,
    gifs: Vec<TenorGif>,
    next: String,
    loading: bool,
    loading_more: bool,
    is_typing: bool,
    /// Bumped whenever the query changes so late answers of an older query are dropped.
    epoch: u64,
    scroll: ScrollHandle,
    hover: Option<String>,
    sending: bool,
}

struct Cell {
    key: String,
    preview: String,
    /// height / width
    ratio: f32,
    gif_url: String,
    width: i64,
    height: i64,
    title: String,
}

fn masonry(cells: Vec<Cell>) -> [Vec<Cell>; 2] {
    let mut columns = [Vec::new(), Vec::new()];
    let mut heights = [0.0f32; 2];
    for cell in cells {
        let column = usize::from(heights[1] < heights[0]);
        heights[column] += cell.ratio;
        columns[column].push(cell);
    }
    columns
}

impl GifSection {
    pub(super) fn new(cx: &mut Context<HomeView>) -> Self {
        let search = cx.new(|cx| {
            TextInput::new(crate::i18n::tr("chat.searchGif"), false, cx)
        });
        cx.subscribe(&search, |this, _, _: &Edited, cx| this.gif_query_edited(cx)).detach();
        Self {
            search,
            query: String::new(),
            favorites_tab: false,
            initial: true,
            initial_loading: true,
            requested: false,
            categories: Vec::new(),
            trending: Vec::new(),
            gifs: Vec::new(),
            next: String::new(),
            loading: false,
            loading_more: false,
            is_typing: false,
            epoch: 0,
            scroll: ScrollHandle::new(),
            hover: None,
            sending: false,
        }
    }
}

impl HomeView {
    fn gif_state(&mut self) -> Option<&mut GifSection> {
        self.message_ui.emoji_picker.as_mut().map(|picker: &mut EmojiPickerState| &mut picker.gif)
    }

    /// Loads categories, trending searches, the featured GIFs and the favourites the first time the
    /// GIF mode is shown (web `loadInitialData` + `fetchFavorites`).
    pub(super) fn gif_picker_opened(&mut self, cx: &mut Context<Self>) {
        self.ensure_gif_favorites(cx);
        let Some(gif) = self.gif_state() else { return };
        if gif.requested {
            return;
        }
        gif.requested = true;
        self.run_in_background(
            |api| {
                let categories = crate::rest::tenor::get_categories(&api).map(|r| r.tags).unwrap_or_default();
                let trending = crate::rest::tenor::get_trending_terms(&api, Some(8)).map(|r| r.results).unwrap_or_default();
                let featured = crate::rest::tenor::get_featured_gifs(&api, Some(PAGE), None)?;
                Ok((categories, trending, featured))
            },
            |this, result, cx| {
                let Some(gif) = this.gif_state() else { return };
                gif.initial_loading = false;
                if let Ok((categories, trending, featured)) = result {
                    gif.categories = categories.into_iter().take(8).collect();
                    gif.trending = trending;
                    if gif.initial {
                        gif.gifs = featured.results;
                        gif.next = featured.next;
                    }
                }
                cx.notify();
            },
            cx,
        );
    }

    /// Web `handleSearchChange`: an empty box returns to the start page, anything else searches
    /// after a 300 ms pause.
    fn gif_query_edited(&mut self, cx: &mut Context<Self>) {
        let Some(gif) = self.gif_state() else { return };
        let text = gif.search.read(cx).text().trim().to_owned();
        gif.epoch += 1;
        if text.is_empty() {
            gif.initial = true;
            gif.query.clear();
            gif.loading = false;
            gif.is_typing = false;
            cx.notify();
            return;
        }
        gif.is_typing = true;
        let epoch = gif.epoch;
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(std::time::Duration::from_millis(300)).await;
            let _ = this.update(cx, |this, cx| {
                if this.gif_state().is_some_and(|gif| gif.epoch == epoch) {
                    this.gif_fetch(text, false, cx);
                }
            });
        })
        .detach();
        cx.notify();
    }

    fn gif_quick_search(&mut self, term: String, cx: &mut Context<Self>) {
        let Some(gif) = self.gif_state() else { return };
        gif.epoch += 1;
        gif.favorites_tab = false;
        let search = gif.search.clone();
        search.update(cx, |input, cx| input.set_text(&term, cx));
        self.gif_fetch(term, false, cx);
    }

    fn gif_back(&mut self, cx: &mut Context<Self>) {
        let Some(gif) = self.gif_state() else { return };
        gif.epoch += 1;
        gif.initial = true;
        gif.query.clear();
        gif.next.clear();
        gif.loading = false;
        gif.scroll.set_offset(gpui::point(px(0.0), px(0.0)));
        let search = gif.search.clone();
        search.update(cx, |input, cx| input.set_text("", cx));
        cx.notify();
    }

    fn gif_fetch(&mut self, query: String, more: bool, cx: &mut Context<Self>) {
        let Some(gif) = self.gif_state() else { return };
        if gif.loading || gif.loading_more {
            return;
        }
        let pos = if more { gif.next.clone() } else { String::new() };
        if more && pos.is_empty() {
            return;
        }
        if more {
            gif.loading_more = true;
        } else {
            gif.loading = true;
            gif.initial = false;
            gif.scroll.set_offset(gpui::point(px(0.0), px(0.0)));
        }
        let epoch = gif.epoch;
        let q = query.clone();
        self.run_in_background(
            move |api| {
                let pos = (!pos.is_empty()).then_some(pos.as_str());
                if q.is_empty() {
                    crate::rest::tenor::get_featured_gifs(&api, Some(PAGE), pos).map(|r| (r.results, r.next))
                } else {
                    crate::rest::tenor::search_gifs(&api, &q, Some(PAGE), pos).map(|r| (r.results, r.next))
                }
            },
            move |this, result, cx| {
                let Some(gif) = this.gif_state() else { return };
                gif.loading = false;
                gif.loading_more = false;
                if gif.epoch != epoch {
                    return;
                }
                gif.is_typing = false;
                if let Ok((results, next)) = result {
                    if more {
                        gif.gifs.extend(results);
                    } else {
                        gif.gifs = results;
                    }
                    gif.next = next;
                    gif.query = query;
                }
                cx.notify();
            },
            cx,
        );
        cx.notify();
    }

    fn gif_send(&mut self, url: String, width: i64, height: i64, id: String, cx: &mut Context<Self>) {
        let Some(picker) = self.message_ui.emoji_picker.as_mut() else { return };
        if picker.gif.sending {
            return;
        }
        picker.gif.sending = true;
        let (guild, channel, query) = (picker.guild.clone(), picker.channel.clone(), picker.gif.query.clone());
        if !self
            .open_scope()
            .is_some_and(|(open_guild, open_channel)| open_guild == guild && open_channel == channel)
        {
            self.message_ui.emoji_picker = None;
            cx.notify();
            return;
        }
        let reply_to_id = self.reply.take().map(|reply| reply.id);
        // Web `handleGifSelectInternal`: the picker closes after the choice.
        self.message_ui.emoji_picker = None;
        let generation = self.realtime.generation;
        self.run_in_background(
            move |api| {
                let scope = match &guild {
                    Some(guild) => crate::app_api::ChatScope::Guild { guild_id: guild, channel_id: &channel },
                    None => crate::app_api::ChatScope::Dm { channel_id: &channel },
                };
                let response = api.post_message(
                    scope,
                    &crate::app_api::OutgoingMessage {
                        reply_to_id,
                        gif: Some(serde_json::json!({
                            "url": url, "width": width, "height": height, "filename": format!("{id}.gif"),
                        })),
                        ..Default::default()
                    },
                )?;
                let _ = crate::rest::tenor::register_share(&api, &id, (!query.is_empty()).then_some(query.as_str()));
                Ok(response)
            },
            move |this, result, cx| {
                if this.realtime.generation != generation {
                    return;
                }
                match result {
                    Ok(response) if response.get("id").is_some() => {
                        this.apply(vec![crate::gateway::parse_event("message_created", response)], cx);
                    }
                    Ok(_) => {}
                    Err(error) => eprintln!("gif send failed: {}", error.message),
                }
            },
            cx,
        );
        cx.notify();
    }

    #[allow(clippy::too_many_arguments)]
    fn gif_toggle_favorite(&mut self, gif_id: String, gif_url: String, preview: String, title: String, width: i64, height: i64, cx: &mut Context<Self>) {
        self.toggle_favorite_gif(AddFavoriteGifPayload { gif_id, gif_url, preview_url: Some(preview), title: Some(title), width: Some(width), height: Some(height) }, cx);
    }

    pub(super) fn gif_section(&mut self, width: f32, cx: &mut Context<Self>) -> AnyElement {
        let favorites = self.message_ui.gif_favorites.rows.clone();
        // Endless scroll (web `handleScroll`): the next page loads within 350px of the end.
        let near_end = self.gif_state().is_some_and(|gif| {
            let max = gif.scroll.max_offset().height;
            max > px(0.0) && gif.scroll.offset().y.abs() + px(350.0) >= max && !gif.favorites_tab && !gif.initial
        });
        if near_end {
            let query = self.gif_state().map(|gif| gif.query.clone()).unwrap_or_default();
            self.gif_fetch(query, true, cx);
        }
        let Some(gif) = self.gif_state() else { return div().into_any_element() };
        let favorites_tab = gif.favorites_tab;
        let initial = gif.initial;
        let query_active = !gif.search.read(cx).text().is_empty();
        let favorite_ids: std::collections::HashSet<String> = favorites.iter().map(|fav| fav.gif_id.clone()).collect();
        let favorite_count = favorites.len();
        let (loading, loading_more, is_typing, initial_loading) = (gif.loading, gif.loading_more, gif.is_typing, gif.initial_loading);
        let scroll = gif.scroll.clone();
        let search = gif.search.clone();
        let categories = gif.categories.clone();
        let trending = gif.trending.clone();
        let hover = gif.hover.clone();
        let no_gifs = gif.gifs.is_empty();

        let cells: Vec<Cell> = if favorites_tab {
            favorites
                .iter()
                .map(|fav| Cell {
                    key: fav.gif_id.clone(),
                    preview: fav.preview_url.clone().filter(|url| !url.is_empty()).unwrap_or_else(|| fav.gif_url.clone()),
                    ratio: match (fav.width, fav.height) {
                        (Some(w), Some(h)) if w > 0 && h > 0 => h as f32 / w as f32,
                        _ => 1.0,
                    },
                    gif_url: fav.gif_url.clone(),
                    width: fav.width.unwrap_or(0),
                    height: fav.height.unwrap_or(0),
                    title: fav.title.clone().unwrap_or_default(),
                })
                .collect()
        } else {
            gif.gifs
                .iter()
                .map(|item| {
                    let tiny = &item.media_formats.tinygif;
                    let full = &item.media_formats.gif;
                    let (w, h) = (tiny.dims.first().copied().unwrap_or(1), tiny.dims.get(1).copied().unwrap_or(1));
                    Cell {
                        key: item.id.clone(),
                        preview: tiny.url.clone(),
                        ratio: if w > 0 { h as f32 / w as f32 } else { 1.0 },
                        gif_url: full.url.clone(),
                        width: full.dims.first().copied().unwrap_or(0),
                        height: full.dims.get(1).copied().unwrap_or(0),
                        title: if item.content_description.is_empty() { item.title.clone() } else { item.content_description.clone() },
                    }
                })
                .collect()
        };

        let content_w = width - 2.0 - 24.0;
        let col_w = (content_w - 8.0) / 2.0;
        let t = crate::i18n::tr;

        // ---- header ----
        let tab = |id: &'static str, active: bool, favorites: bool, cx: &mut Context<Self>| {
            div()
                .id(id)
                .flex_1()
                .py(px(6.0))
                .flex()
                .items_center()
                .justify_center()
                .gap(px(6.0))
                .rounded(px(6.0))
                .cursor_pointer()
                .text_size(px(14.0))
                .font(crate::theme::inter(FontWeight::MEDIUM))
                .text_color(if active { Theme::text_primary() } else { Theme::text_tertiary() })
                .when(active, |d| d.bg(Theme::surface_inset()))
                .when(!active, |d| d.hover(|s| s.text_color(Theme::text_secondary()).bg(alpha(Theme::surface_inset(), 0.4))))
                .on_click(cx.listener(move |this, _, _, cx| {
                    if let Some(gif) = this.gif_state() {
                        gif.favorites_tab = favorites;
                        gif.scroll.set_offset(gpui::point(px(0.0), px(0.0)));
                        cx.notify();
                    }
                }))
        };
        let favorites_label = div()
            .flex()
            .items_center()
            .gap(px(6.0))
            .child(icon("icons/solar-heart-bold-duotone.svg", 16.0, crate::theme::tw::red_400()))
            .child(t("chat.favorites"))
            .when(favorite_count > 0, |d| {
                d.child(
                    div()
                        .min_w(px(17.0))
                        .h(px(17.0))
                        .px(px(4.0))
                        .flex()
                        .items_center()
                        .justify_center()
                        .rounded(px(2.0))
                        .bg(crate::theme::tw::red_500())
                        .text_size(px(12.0))
                        .font(crate::theme::inter(FontWeight::BOLD))
                        .text_color(crate::theme::tw::white())
                        .child(if favorite_count > 9 { "9+".to_owned() } else { favorite_count.to_string() }),
                )
            });
        let back = (!favorites_tab && !initial).then(|| {
            div()
                .id("gif-back")
                .flex_none()
                .size(px(36.0))
                .flex()
                .items_center()
                .justify_center()
                .rounded(px(8.0))
                .bg(alpha(Theme::surface_overlay(), 0.5))
                .cursor_pointer()
                .hover(|s| s.bg(alpha(Theme::surface_inset(), 0.6)))
                .child(icon("icons/lucide-arrow-left.svg", 18.0, Theme::text_tertiary()))
                .on_click(cx.listener(|this, _, _, cx| this.gif_back(cx)))
        });
        let tabs = div()
            .flex()
            .flex_1()
            .gap(px(4.0))
            .p(px(2.0))
            .rounded(px(8.0))
            .bg(alpha(Theme::surface_overlay(), 0.5))
            .child(tab("gif-tab-browse", !favorites_tab, false, cx).child("GIF"))
            .child(tab("gif-tab-favorites", favorites_tab, true, cx).child(favorites_label));
        let search_box = (!favorites_tab).then(|| {
            div()
                .relative()
                .child(crate::ui::Field::new("gif-search", &search).box_height(48.0))
                .child(
                    div()
                        .absolute()
                        .top_0()
                        .bottom_0()
                        .right(px(12.0))
                        .flex()
                        .items_center()
                        .gap(px(6.0))
                        .when(is_typing, |d| d.child(crate::ui::spinner("gif-typing", 16.0, Theme::text_tertiary())))
                        .when(!is_typing, |d| {
                            d.child(
                                div()
                                    .flex()
                                    .flex_col()
                                    .items_end()
                                    .child(div().text_size(px(8.0)).line_height(px(8.0)).font(crate::theme::inter(FontWeight::MEDIUM)).text_color(Theme::text_muted()).child("powered"))
                                    .child(div().mt(px(-1.0)).text_size(px(10.0)).line_height(px(10.0)).font(crate::theme::inter(FontWeight::SEMIBOLD)).text_color(Theme::text_tertiary()).child("by")),
                            )
                            .child(svg().path("icons/tenor-logo.svg").w(px(50.0)).h(px(16.0)).text_color(Theme::text_secondary()))
                            .when(query_active, |d| {
                                d.child(
                                    div()
                                        .id("gif-clear")
                                        .size(px(24.0))
                                        .flex()
                                        .items_center()
                                        .justify_center()
                                        .rounded(px(6.0))
                                        .cursor_pointer()
                                        .hover(|s| s.bg(alpha(Theme::surface_inset(), 0.6)))
                                        .child(icon("icons/lucide-x.svg", 16.0, Theme::text_tertiary()))
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            if let Some(gif) = this.gif_state() {
                                                gif.epoch += 1;
                                                gif.initial = true;
                                                gif.query.clear();
                                                let search = gif.search.clone();
                                                search.update(cx, |input, cx| input.set_text("", cx));
                                                cx.notify();
                                            }
                                        })),
                                )
                            })
                        }),
                )
        });
        let header = div()
            .flex_none()
            .p(px(12.0))
            .pb(px(8.0))
            .bg(linear_gradient(
                180.0,
                linear_color_stop(alpha(Theme::surface_base(), 0.8), 0.0),
                linear_color_stop(gpui::transparent_black(), 1.0),
            ))
            .child(div().flex().gap(px(8.0)).mb(px(8.0)).children(back).child(tabs))
            .children(search_box);

        // ---- masonry cells ----
        let pictures: std::collections::HashMap<String, Option<std::sync::Arc<gpui::RenderImage>>> =
            cells.iter().map(|cell| {
                let url = if crate::media::is_gif(&cell.preview) { &cell.preview } else { &cell.gif_url };
                (cell.preview.clone(), self.images.get_cover_playing(url, col_w.ceil() as u32, (col_w * cell.ratio).ceil() as u32, true, cx))
            }).collect();
        let nothing_loaded = categories.is_empty() && trending.is_empty() && no_gifs;
        let masonry_row = |cells: Vec<Cell>, cx: &mut Context<Self>| -> AnyElement {
            let mut row = div().flex().gap(px(8.0)).items_start();
            for column in masonry(cells) {
                let mut col = div().flex().flex_col().gap(px(8.0)).w(px(col_w));
                for cell in column {
                    let favorite = favorite_ids.contains(&cell.key);
                    let hovered = hover.as_deref() == Some(cell.key.as_str());
                    let image = pictures.get(&cell.preview).cloned().flatten();
                    let (send_id, send_url, w, h) = (cell.key.clone(), cell.gif_url.clone(), cell.width, cell.height);
                    let (fav_id, fav_url, preview, title) = (cell.key.clone(), cell.gif_url.clone(), cell.preview.clone(), cell.title.clone());
                    let hover_key = cell.key.clone();
                    let mut item = div()
                        .id(ElementId::Name(SharedString::from(format!("gif-{}-{}", favorites_tab, cell.key))))
                        .relative()
                        .w(px(col_w))
                        .h(px(col_w * cell.ratio))
                        .rounded(px(8.0))
                        .overflow_hidden()
                        .bg(alpha(Theme::surface_overlay(), 0.5))
                        .cursor_pointer()
                        .on_hover(cx.listener(move |this, over: &bool, _, cx| {
                            if let Some(gif) = this.gif_state() {
                                if *over {
                                    gif.hover = Some(hover_key.clone());
                                } else if gif.hover.as_deref() == Some(hover_key.as_str()) {
                                    gif.hover = None;
                                }
                                cx.notify();
                            }
                        }))
                        .children(image.map(|image| {
                            crate::media::picture(image, format!("gif-picker-{}", cell.key)).size_full().rounded(px(8.0)).object_fit(gpui::ObjectFit::Cover).opacity(if hovered { 1.0 } else { 0.8 })
                        }))
                        .when(hovered, |d| {
                            d.child(
                                div().absolute().inset_0().rounded(px(8.0)).bg(linear_gradient(
                                    0.0,
                                    linear_color_stop(alpha(crate::theme::tw::black(), 0.5), 0.0),
                                    linear_color_stop(gpui::transparent_black(), 0.5),
                                )),
                            )
                        });
                    let toggle = {
                        let (fav_id, fav_url, preview, title) = (fav_id.clone(), fav_url.clone(), preview.clone(), title.clone());
                        move |this: &mut Self, cx: &mut Context<Self>| {
                            cx.stop_propagation();
                            this.gif_toggle_favorite(fav_id.clone(), fav_url.clone(), preview.clone(), title.clone(), w, h, cx);
                        }
                    };
                    if favorites_tab {
                        // Remove button (web `FavoriteGifItem`).
                        let toggle = toggle.clone();
                        item = item.child(
                            div()
                                .id(ElementId::Name(SharedString::from(format!("gif-unfav-{}", cell.key))))
                                .absolute()
                                .top(px(6.0))
                                .right(px(6.0))
                                .size(px(28.0))
                                .flex()
                                .items_center()
                                .justify_center()
                                .rounded_full()
                                .bg(alpha(crate::theme::tw::red_500(), 0.8))
                                .hover(|s| s.bg(crate::theme::tw::red_600()))
                                .child(icon("icons/solar-heart-bold-duotone.svg", 14.0, crate::theme::tw::white()))
                                .on_click(cx.listener(move |this, _, _, cx| toggle(this, cx))),
                        );
                    } else if favorite {
                        let toggle = toggle.clone();
                        item = item.child(
                            div()
                                .id(ElementId::Name(SharedString::from(format!("gif-fav-{}", cell.key))))
                                .absolute()
                                .top(px(6.0))
                                .right(px(6.0))
                                .flex()
                                .items_center()
                                .gap(px(6.0))
                                .px(px(10.0))
                                .py(px(4.0))
                                .rounded_full()
                                .bg(alpha(crate::theme::tw::red_500(), 0.9))
                                .hover(|s| s.bg(crate::theme::tw::red_600()))
                                .child(icon("icons/solar-heart-bold-duotone.svg", 16.0, crate::theme::tw::white()))
                                .child(
                                    div()
                                        .text_size(px(12.0))
                                        .line_height(px(12.0))
                                        .font(crate::theme::inter(FontWeight::SEMIBOLD))
                                        .text_color(crate::theme::tw::white())
                                        .child(t("chat.favorite")),
                                )
                                .on_click(cx.listener(move |this, _, _, cx| toggle(this, cx))),
                        );
                    } else if hovered {
                        let toggle = toggle.clone();
                        item = item.child(
                            div().absolute().bottom(px(6.0)).left_0().right_0().flex().justify_center().child(
                                div()
                                    .id(ElementId::Name(SharedString::from(format!("gif-addfav-{}", cell.key))))
                                    .flex()
                                    .items_center()
                                    .gap(px(6.0))
                                    .px(px(10.0))
                                    .py(px(6.0))
                                    .rounded_full()
                                    .bg(alpha(crate::theme::tw::black(), 0.7))
                                    .hover(|s| s.bg(alpha(crate::theme::tw::black(), 0.85)))
                                    .text_size(px(14.0))
                                    .font(crate::theme::inter(FontWeight::MEDIUM))
                                    .text_color(crate::theme::tw::white())
                                    .child(icon("icons/solar-heart-bold-duotone.svg", 16.0, crate::theme::tw::white()))
                                    .child(t("chat.addToFavorites"))
                                    .on_click(cx.listener(move |this, _, _, cx| toggle(this, cx))),
                            ),
                        );
                    }
                    col = col.child(item.on_click(cx.listener(move |this, _, _, cx| this.gif_send(send_url.clone(), w, h, send_id.clone(), cx))));
                }
                row = row.child(div().flex_1().child(col));
            }
            row.into_any_element()
        };

        // ---- body ----
        let heading = |text: &'static str| {
            div()
                .mb(px(12.0))
                .text_size(px(14.0))
                .font(crate::theme::inter(FontWeight::MEDIUM))
                .text_color(Theme::text_secondary())
                .child(text)
        };
        let skeleton = |count: usize, ratio: f32| {
            let mut grid = div().flex().flex_wrap().gap(px(8.0));
            for _ in 0..count {
                grid = grid.child(div().w(px(col_w)).h(px(col_w * ratio)).rounded(px(8.0)).bg(alpha(Theme::surface_overlay(), 0.5)));
            }
            grid
        };
        let body: AnyElement = if favorites_tab {
            if cells.is_empty() {
                div()
                    .h(px(260.0))
                    .flex()
                    .flex_col()
                    .items_center()
                    .justify_center()
                    .child(icon("icons/solar-ghost-bold-duotone.svg", 64.0, Theme::text_muted()).mb(px(12.0)))
                    .child(div().text_size(px(16.0)).font(crate::theme::inter(FontWeight::SEMIBOLD)).text_color(Theme::text_primary()).child(t("chat.noFavoriteGifs")))
                    .child(div().mt(px(4.0)).text_size(px(14.0)).text_color(Theme::text_muted()).child(t("chat.noFavoriteGifsHint")))
                    .into_any_element()
            } else {
                let element = masonry_row(cells, cx);
                element
            }
        } else if initial {
            if initial_loading {
                div().flex().flex_col().gap(px(16.0)).child(skeleton(4, 0.75)).into_any_element()
            } else {
                let mut sections = div().flex().flex_col().gap(px(16.0));
                if !categories.is_empty() {
                    let mut pairs = div().flex().flex_col().gap(px(8.0));
                    let total = categories.len();
                    let mut pair = div().flex().gap(px(8.0));
                    for (index, category) in categories.into_iter().enumerate() {
                        let term = category.searchterm.clone();
                        let image = self.images.get_cover_playing(&category.image, col_w.ceil() as u32, (col_w * 0.75).ceil() as u32, true, cx);
                        pair = pair.child(
                            div()
                                .id(ElementId::Name(SharedString::from(format!("gif-category-{}", category.searchterm))))
                                .relative()
                                .w(px(col_w))
                                .h(px(col_w * 0.75))
                                .rounded(px(8.0))
                                .overflow_hidden()
                                .bg(alpha(Theme::surface_overlay(), 0.5))
                                .cursor_pointer()
                                .hover(|s| s.bg(alpha(Theme::surface_inset(), 0.5)))
                                .children(image.map(|image| crate::media::picture(image, format!("gif-category-{}", category.searchterm)).size_full().rounded(px(8.0)).object_fit(gpui::ObjectFit::Cover).opacity(0.75)))
                                .child(div().absolute().inset_0().rounded(px(8.0)).bg(linear_gradient(
                                    0.0,
                                    linear_color_stop(alpha(crate::theme::tw::black(), 0.6), 0.0),
                                    linear_color_stop(gpui::transparent_black(), 0.5),
                                )))
                                .child(
                                    div()
                                        .absolute()
                                        .bottom(px(8.0))
                                        .left(px(8.0))
                                        .right(px(8.0))
                                        .truncate()
                                        .text_size(px(14.0))
                                        .font(crate::theme::inter(FontWeight::MEDIUM))
                                        .text_color(crate::theme::tw::white())
                                        .child(SharedString::from(category.name.clone())),
                                )
                                .on_click(cx.listener(move |this, _, _, cx| this.gif_quick_search(term.clone(), cx))),
                        );
                        if index % 2 == 1 || index + 1 == total {
                            pairs = pairs.child(std::mem::replace(&mut pair, div().flex().gap(px(8.0))));
                        }
                    }
                    sections = sections.child(div().child(heading(t("chat.categories"))).child(pairs));
                }
                if !trending.is_empty() {
                    let mut terms = div().flex().flex_wrap().gap(px(8.0));
                    for term in trending {
                        let value = term.clone();
                        terms = terms.child(
                            div()
                                .id(ElementId::Name(SharedString::from(format!("gif-trend-{term}"))))
                                .px(px(12.0))
                                .py(px(6.0))
                                .rounded_full()
                                .bg(alpha(Theme::surface_overlay(), 0.5))
                                .hover(|s| s.bg(alpha(Theme::surface_inset(), 0.5)))
                                .text_size(px(14.0))
                                .text_color(Theme::text_secondary())
                                .cursor_pointer()
                                .child(SharedString::from(term))
                                .on_click(cx.listener(move |this, _, _, cx| this.gif_quick_search(value.clone(), cx))),
                        );
                    }
                    sections = sections.child(div().child(heading(t("chat.trendingSearches"))).child(terms));
                }
                if !cells.is_empty() {
                    let featured = masonry_row(cells, cx);
                    sections = sections.child(
                        div()
                            .child(heading(t("chat.showFeaturedGifs")))
                            .child(featured)
                            .when(loading_more, |d| d.child(loader())),
                    );
                }
                if nothing_loaded {
                    sections = sections.child(
                        div()
                            .py(px(16.0))
                            .flex()
                            .flex_col()
                            .items_center()
                            .text_size(px(14.0))
                            .text_color(Theme::text_tertiary())
                            .child(t("chat.categoriesLoadFailed"))
                            .child(div().mt(px(4.0)).text_size(px(12.0)).child(t("chat.categoriesLoadFailedHint"))),
                    );
                }
                sections.into_any_element()
            }
        } else if loading {
            skeleton(8, 1.0).into_any_element()
        } else if !no_gifs {
            let results = masonry_row(cells, cx);
            div().child(results).when(loading_more, |d| d.child(loader())).into_any_element()
        } else {
            div()
                .h(px(260.0))
                .flex()
                .items_center()
                .justify_center()
                .text_color(Theme::text_tertiary())
                .child(t("chat.noGifResults"))
                .into_any_element()
        };

        div()
            .size_full()
            .flex()
            .flex_col()
            .bg(alpha(Theme::surface_raised(), 0.5))
            .child(header)
            .child(
                div()
                    .relative()
                    .flex_1()
                    .min_h_0()
                    .child(
                        div()
                            .id("gif-scroll")
                            .size_full()
                            .overflow_y_scroll()
                            .track_scroll(&scroll)
                            .px(px(12.0))
                            .pb(px(12.0))
                            .child(body),
                    )
                    .child(crate::ui::scrollbar::div_scrollbar("gif-scrollbar", &scroll)),
            )
            .into_any_element()
    }
}

fn loader() -> impl IntoElement {
    div().flex().justify_center().py(px(16.0)).child(crate::ui::spinner("gif-more", 20.0, Theme::text_tertiary()))
}
