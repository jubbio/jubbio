//! The server-discovery ("Keşfet") page (`src/pages/app/DiscoverPage.tsx` +
//! `components/app/discovery/*`: `DiscoveryFilterBar`, `DiscoveryHeader`, `DiscoveryGuildCard`).
//!
//! React is the single source of truth. The page is one scrollable column: a hero band holding the
//! filter bar (an "All" tab, the category tabs, a search box) over a big title + subtitle and the
//! featured-guild cards, then a responsive 1–4 column grid of discoverable-guild cards. Data comes from the same
//! REST endpoints the web uses (`rest::discovery`): the category list, the featured guilds, and the
//! paged guild list (home feed, a category, or a search).
//!
//! Ported (visual + behaviour): the hero title + subtitle, the featured-guild cards (official /
//! developer), the filter bar (All + category tabs with counts, a Submit-driven search box), the
//! guild-card grid (banner/splash, LIVE badge, member/online counts, verified/creator marks), the
//! loading/empty/error states, and cursor-based infinite scroll that appends the next page as the
//! grid nears its bottom. Clicking a card the user is already a member of opens that server.
//!
//! Non-members can preview a guild and start the join flow from either type of card.
//! Report-guild context menu is not wired (the feature exists in `rest::discovery` but has no card
//! entry point yet). The filter bar's category tabs that do not fit the measured region are moved
//! into a "Daha fazla" (More) dropdown, matching React's `visibleCount`/overflow menu.
use crate::home::{Fetch, HomeView};
use crate::input::{Submit, TextInput};
use crate::rest::types::discovery::{DiscoveryCategory, DiscoveryGuild, FeaturedGuild};
use crate::theme::{alpha, Theme};
use crate::ui::{icon, ScrollMetrics};
use gpui::{div, prelude::*, px, AnyElement, Context, Entity, FontWeight, ScrollHandle, SharedString, Window};

mod guest;
pub(crate) use guest::Guest;
mod layout;
#[cfg(test)]
mod tests;
use layout::{GRID_GAP,MAX_CONTENT_W};
pub(crate) use layout::content_column_width;
/// How far from the bottom (px) the grid triggers the next page (React `threshold = 400`).
const LOAD_MORE_THRESHOLD: f32 = 400.0;

/// Which guild list is on screen (React `isSearchMode` / `selectedCategoryId`).
#[derive(Clone, PartialEq, Eq)]
pub(crate) enum Scope {
    Home,
    Category(String),
    Search,
}

/// Open state of the discover page.
pub struct DiscoverState {
    instance: u64,
    guest: Option<guest::Guest>,
    checking_guest: bool,
    review: Option<guest::Review>,
    /// The category list (left of the filter bar). Loaded once.
    pub categories: Fetch<Vec<DiscoveryCategory>>,
    /// Featured guilds (hero right side); either may be absent.
    pub featured_official: Option<FeaturedGuild>,
    pub featured_developer: Option<FeaturedGuild>,
    /// The guild list currently displayed and its paging cursor.
    pub guilds: Fetch<Vec<DiscoveryGuild>>,
    pub next_cursor: Option<String>,
    pub has_more: bool,
    pub loading_more: bool,
    /// The active scope (home / a category / a search).
    pub scope: Scope,
    /// The submitted search query (empty = not searching).
    pub query: String,
    /// The search text input (Submit runs the search; React debounces, here Enter submits).
    pub search: Entity<TextInput>,
    /// React `searchExpanded`: the bar shows only a search ICON by default; clicking it expands the
    /// input, and the X collapses it back. False until the user opens it.
    pub search_expanded: bool,
    /// True for the brief close animation: the box is still mounted but playing the reverse
    /// (wide → narrow) width animation before `search_expanded` is cleared.
    pub search_closing: bool,
    pub scroll: ScrollHandle,
    /// Bumped on every scope change / first load so a late page response is dropped.
    pub epoch: u64,
    /// Measured pixel width of the categories region (React `categoriesWrapRef.clientWidth`),
    /// written by the bar's `canvas` during paint and read next frame to split the category tabs
    /// into visible + overflow. `0` until the first paint has measured it.
    pub cat_bar_width: f32,
}

fn s(text: &str) -> SharedString {
    SharedString::from(text.to_owned())
}

/// Compact count (React `formatMemberCount`): 1.5M / 1.5K / plain.
fn format_count(count: i64) -> String {
    if count >= 1_000_000 {
        format!("{:.1}M", count as f64 / 1_000_000.0)
    } else if count >= 1_000 {
        format!("{:.1}K", count as f64 / 1_000.0)
    } else {
        count.to_string()
    }
}

/// A category's display label (React `getCategoryLabel`: name, else key). Falls back to the
/// localized `discover.categoryKeys.<KEY>` when only the locale-independent key is present.
fn category_label(cat: &DiscoveryCategory) -> String {
    if matches!(cat.key.as_str(), "HISTORY" | "STUDENTS") {
        return crate::i18n::tr_dynamic(&format!("guildTools.{}", cat.key)).to_owned();
    }
    if let Some(name) = cat.name.as_ref().filter(|n| !n.is_empty()) {
        return name.clone();
    }
    let key = format!("discover.categoryKeys.{}", cat.key);
    crate::i18n::lookup(&key).unwrap_or(&cat.key).to_owned()
}

/// The discovery card's picture and the ring around it (`ring-6 ring-surface-raised`).
const AVATAR_RADIUS: f32 = 10.0;
const AVATAR_RING: f32 = 6.0;

impl HomeView {
    /// Opens the discover page and loads it if not already loaded. Mutually exclusive with the other
    /// body pages (clears `server`/`dm`/`tasks`/`feed`/`home_dash`), matching `open_feed`.
    pub fn open_discover(&mut self, cx: &mut Context<Self>) {
        self.prepare_route(&crate::navigation::Route::Discover, cx);
        self.drop_discovery_guest();
        if self.discover.is_none() {
            let search = cx.new(|cx| TextInput::new(crate::i18n::tr("discover.searchPlaceholder"), false, cx));
            cx.subscribe(&search, |this, _, _: &Submit, cx| this.discover_submit_search(cx))
                .detach();
            self.discover = Some(DiscoverState {
                instance: crate::navigation::next_request_epoch(),
                guest: None,
                checking_guest: false,
                review: None,
                categories: Fetch::Loading,
                featured_official: None,
                featured_developer: None,
                guilds: Fetch::Loading,
                next_cursor: None,
                has_more: false,
                loading_more: false,
                scope: Scope::Home,
                query: String::new(),
                search,
                search_expanded: false,
                search_closing: false,
                scroll: ScrollHandle::new(),
                epoch: 0,
                cat_bar_width: 0.0,
            });
            self.load_discover_categories(cx);
            self.load_discover_featured(cx);
            self.load_discover_guilds(cx);
        }
        self.sync_gateway_subscriptions();
        cx.notify();
    }

    fn load_discover_categories(&mut self, cx: &mut Context<Self>) {
        let Some(instance) = self.discover.as_ref().map(|state| state.instance) else {
            return;
        };
        let Some(session) = self.data().map(|data| data.session.clone()) else {
            return;
        };
        let work = cx.background_spawn(async move {
            let api = crate::app_api::AppApi::for_session(session, 0)?;
            crate::rest::discovery::get_discovery_categories(&api, None)
        });
        cx.spawn(async move |this, cx| {
            let result = work.await;
            let _ = this.update(cx, |this, cx| {
                let Some(state) = this.discover.as_mut().filter(|state| state.instance == instance) else {
                    return;
                };
                state.categories = match result {
                    Ok(mut categories) => {
                        categories.sort_by_key(|c| c.sort_order);
                        Fetch::Ready(categories)
                    }
                    Err(error) => Fetch::Failed(error.message),
                };
                cx.notify();
            });
        })
        .detach();
    }

    fn load_discover_featured(&mut self, cx: &mut Context<Self>) {
        let Some(instance) = self.discover.as_ref().map(|state| state.instance) else {
            return;
        };
        let Some(session) = self.data().map(|data| data.session.clone()) else {
            return;
        };
        let work = cx.background_spawn(async move {
            let api = crate::app_api::AppApi::for_session(session, 0)?;
            crate::rest::discovery::get_featured_guilds(&api)
        });
        cx.spawn(async move |this, cx| {
            let result = work.await;
            let _ = this.update(cx, |this, cx| {
                let Some(state) = this.discover.as_mut().filter(|state| state.instance == instance) else {
                    return;
                };
                if let Ok(featured) = result {
                    state.featured_official = featured.official;
                    state.featured_developer = featured.developer;
                    cx.notify();
                }
            });
        })
        .detach();
    }

    /// Loads the first page for the current scope (React store `initialize` / category / search).
    fn load_discover_guilds(&mut self, cx: &mut Context<Self>) {
        let Some(session) = self.data().map(|data| data.session.clone()) else {
            return;
        };
        let (scope, query) = {
            let Some(state) = self.discover.as_mut() else { return };
            state.guilds = Fetch::Loading;
            state.next_cursor = None;
            state.has_more = false;
            state.loading_more = false;
            state.epoch = crate::navigation::next_request_epoch();
            (state.scope.clone(), state.query.clone())
        };
        let epoch = self.discover.as_ref().map(|s| s.epoch).unwrap_or(0);
        let work = cx.background_spawn(async move {
            let api = crate::app_api::AppApi::for_session(session, 0)?;
            match &scope {
                Scope::Search => crate::rest::discovery::search_discovery_guilds(&api, &query, None),
                Scope::Category(id) => crate::rest::discovery::get_discovery_guilds(&api, Some(id), None),
                Scope::Home => crate::rest::discovery::get_discovery_guilds(&api, None, None),
            }
        });
        cx.spawn(async move |this, cx| {
            let result = work.await;
            let _ = this.update(cx, |this, cx| {
                let Some(state) = this.discover.as_mut() else { return };
                if state.epoch != epoch {
                    return;
                }
                match result {
                    Ok(response) => {
                        state.next_cursor = response.next_cursor.clone();
                        state.has_more = response.has_more;
                        // React `normalizeDiscoveryResponse`: the server may return `{ guilds }`
                        // instead of `{ data }`, so read the normalized list.
                        state.guilds = Fetch::Ready(response.guilds());
                    }
                    Err(error) => state.guilds = Fetch::Failed(error.message),
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// Appends the next page (React store `loadMore`): cursor-based, deduplicated by id.
    fn load_more_discover(&mut self, cx: &mut Context<Self>) {
        let Some(session) = self.data().map(|data| data.session.clone()) else {
            return;
        };
        let (scope, query, cursor, epoch) = {
            let Some(state) = self.discover.as_mut() else { return };
            if state.loading_more || !state.has_more {
                return;
            }
            let Some(cursor) = state.next_cursor.clone() else {
                return;
            };
            state.loading_more = true;
            (state.scope.clone(), state.query.clone(), cursor, state.epoch)
        };
        let work = cx.background_spawn(async move {
            let api = crate::app_api::AppApi::for_session(session, 0)?;
            match &scope {
                Scope::Search => crate::rest::discovery::search_discovery_guilds(&api, &query, Some(&cursor)),
                Scope::Category(id) => crate::rest::discovery::get_discovery_guilds(&api, Some(id), Some(&cursor)),
                Scope::Home => crate::rest::discovery::get_discovery_guilds(&api, None, Some(&cursor)),
            }
        });
        cx.spawn(async move |this, cx| {
            let result = work.await;
            let _ = this.update(cx, |this, cx| {
                let Some(state) = this.discover.as_mut() else { return };
                if state.epoch != epoch {
                    return;
                }
                state.loading_more = false;
                if let Ok(response) = result {
                    state.next_cursor = response.next_cursor.clone();
                    state.has_more = response.has_more;
                    // React `normalizeDiscoveryResponse`: `guilds` or `data` (see `guilds()`).
                    let page = response.guilds();
                    if let Fetch::Ready(existing) = &mut state.guilds {
                        for guild in page {
                            if !existing.iter().any(|g| g.id == guild.id) {
                                existing.push(guild);
                            }
                        }
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    #[cfg(debug_assertions)]
    pub(crate) fn bench_navigation_categories(&mut self, cx: &mut Context<Self>) {
        self.server = None;
        self.dm = None;
        let categories = [("HISTORY", 12), ("STUDENTS", 32)].into_iter().enumerate()
            .map(|(index, (key, count))| DiscoveryCategory {
                id: 81 + index as i64, key: key.into(), guild_count: Some(count), ..Default::default()
            }).collect();
        let guilds = [
            ("Tarih atölyesi", "Arşiv belgeleri ve haritalar üzerine haftalık sohbetler.", 1850),
            ("Kent belleği", "Yerel tarihi birlikte araştırıyoruz.", 946),
            ("Arkeoloji kulübü", "Yeni bulgular, sergiler ve okuma grupları.", 635),
        ].into_iter().enumerate().map(|(index,(name, description, count))| DiscoveryGuild {
            id: (970 + index).to_string(), name: name.into(), description: Some(description.into()),
            member_count: count, ..Default::default()
        }).collect();
        self.discover = Some(DiscoverState {
            instance: crate::navigation::next_request_epoch(), guest: None, checking_guest: false, review: None,
            categories: Fetch::Ready(categories), featured_official: None, featured_developer: None,
            guilds: Fetch::Ready(guilds), next_cursor: None, has_more: false, loading_more: false,
            scope: Scope::Category("81".into()), query: String::new(),
            search: cx.new(|cx| crate::input::TextInput::new("", false, cx)),
            search_expanded: false, search_closing: false, scroll: ScrollHandle::new(), epoch: 0, cat_bar_width: 0.,
        });
    }

    fn discover_select_category(&mut self, category: Option<String>, cx: &mut Context<Self>) {
        {
            let Some(state) = self.discover.as_mut() else { return };
            let scope = match &category {
                Some(id) => Scope::Category(id.clone()),
                None => Scope::Home,
            };
            if state.scope == scope && state.query.is_empty() {
                return;
            }
            // Leaving search: clear the query + input.
            state.query.clear();
            state.search.update(cx, |input, cx| input.clear(cx));
            state.scope = scope;
            state.scroll.set_offset(gpui::point(px(0.0), px(0.0)));
        }
        self.load_discover_guilds(cx);
    }

    /// A category picked from the "Daha fazla" (More) overflow dropdown. The action is the category
    /// id (empty = the "All" tab). Routed here from `menus::menu_picked`.
    pub(crate) fn discover_category_picked(&mut self, action: &str, cx: &mut Context<Self>) {
        let category = if action.is_empty() {
            None
        } else {
            Some(action.to_owned())
        };
        self.discover_select_category(category, cx);
    }

    /// Opens the search input (React: clicking the search icon sets `searchExpanded = true`) and
    /// focuses it.
    fn discover_open_search(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(state) = self.discover.as_mut() {
            state.search_expanded = true;
            let input = state.search.clone();
            input.read(cx).focus(window);
            cx.notify();
        }
    }

    /// Closes the search input and clears any query (React: the X collapses the bar and exits
    /// search mode). Plays a reverse (wide → narrow) width animation first, then unmounts the box.
    fn discover_close_search(&mut self, cx: &mut Context<Self>) {
        let Some(state) = self.discover.as_mut() else { return };
        if state.search_closing {
            return;
        }
        state.search_closing = true;
        let had_query = !state.query.is_empty();
        state.query.clear();
        state.search.update(cx, |input, cx| input.clear(cx));
        if had_query {
            state.scope = Scope::Home;
        }
        cx.notify();
        if had_query {
            self.load_discover_guilds(cx);
        }
        // After the close animation (260ms, matching the width ease) actually unmount the input,
        // leaving the icon button.
        cx.spawn(async move |this, cx| {
            cx.background_executor()
                .timer(std::time::Duration::from_millis(260))
                .await;
            let _ = this.update(cx, |this, cx| {
                if let Some(state) = this.discover.as_mut() {
                    state.search_expanded = false;
                    state.search_closing = false;
                    cx.notify();
                }
            });
        })
        .detach();
    }

    /// Runs the submitted search (React store `setSearchQuery`): query < 2 chars clears search.
    fn discover_submit_search(&mut self, cx: &mut Context<Self>) {
        {
            let Some(state) = self.discover.as_mut() else { return };
            let text = state.search.read(cx).text().trim().to_owned();
            if text.len() < 2 {
                // Too short: fall back to home feed (React keeps the box but exits search mode).
                state.query.clear();
                state.scope = Scope::Home;
            } else {
                state.query = text;
                state.scope = Scope::Search;
            }
            state.scroll.set_offset(gpui::point(px(0.0), px(0.0)));
        }
        self.load_discover_guilds(cx);
    }

    /// Members navigate normally. Visitors stay in Discover's read-only channel browser.
    pub(crate) fn discover_open_guild(&mut self, guild_id: String, cx: &mut Context<Self>) {
        if let Some(position) = self
            .data()
            .and_then(|data| data.guilds.iter().position(|g| g.id == guild_id))
        {
            self.select_by_user(Some(position), cx);
            return;
        }
        let guild = self
            .discover
            .as_ref()
            .and_then(|state| match &state.guilds {
                Fetch::Ready(guilds) => guilds.iter().find(|g| g.id == guild_id).cloned(),
                _ => None,
            })
            .or_else(|| {
                // Featured cards are not in the paged list; fall back to building a preview guild
                // from the featured entry so both types of cards use the same browser.
                let feat = self.discover.as_ref().and_then(|state| {
                    [state.featured_official.as_ref(), state.featured_developer.as_ref()]
                        .into_iter()
                        .flatten()
                        .find(|g| g.id == guild_id)
                        .cloned()
                });
                feat.map(|f| DiscoveryGuild {
                    id: f.id,
                    name: f.name,
                    server_tag: f.server_tag,
                    description: f.description,
                    avatar_url: f.avatar_url.or(f.icon_url),
                    banner_url: f.banner_url,
                    discovery_splash_url: None,
                    member_count: f.member_count,
                    online_count: f.online_count,
                    is_verified: f.is_verified,
                    is_creator: f.is_creator,
                    is_live: false,
                    discovery_score: 0.0,
                    boost_tier: 0,
                    primary_category: None,
                    preferred_locale: None,
                })
            });
        if let Some(guild) = guild {
            self.open_discovery_guest(guild, cx);
        }
    }

    // ---- rendering ----

    /// The whole discover page content region (fills the space right of the home sidebar).
    pub fn discover_page(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        if let Some(page) = self.discovery_appeal_page(cx) {
            return page;
        }
        if let Some(page) = self.discovery_access_page(cx) {
            return page;
        }
        if let Some(state) = self.discover.as_ref() {
            crate::scroll_cull::page::begin(&state.scroll, "discover");
        }
        // Discover occupies the full content region; only the vertical navigation rail remains.
        let columns=layout::columns(f32::from(window.viewport_size().width),self.nav_vertical());
        // Infinite scroll: if the grid is near its bottom and more pages remain, fetch the next.
        let near_bottom = self
            .discover
            .as_ref()
            .map(|state| {
                let m = ScrollMetrics::from_div(&state.scroll);
                m.content > 0.0 && m.scrolled + m.viewport >= m.content - LOAD_MORE_THRESHOLD
            })
            .unwrap_or(false);
        if near_bottom {
            self.load_more_discover(cx);
        }

        let categories = match self.discover.as_ref().map(|state| &state.categories) {
            Some(Fetch::Ready(categories)) => categories.clone(),
            _ => Vec::new(),
        };
        let active_category = match self.discover.as_ref().map(|state| &state.scope) {
            Some(Scope::Category(id)) => Some(id.clone()),
            _ => None,
        };
        let is_searching = matches!(self.discover.as_ref().map(|s| &s.scope), Some(Scope::Search));
        let query = self
            .discover
            .as_ref()
            .map(|state| state.query.clone())
            .unwrap_or_default();
        let official = self.discover.as_ref().and_then(|state| state.featured_official.clone());
        let developer = self
            .discover
            .as_ref()
            .and_then(|state| state.featured_developer.clone());

        let (loading, failed, guilds) = match self.discover.as_ref().map(|state| &state.guilds) {
            Some(Fetch::Loading) => (true, None, Vec::new()),
            Some(Fetch::Failed(error)) => (false, Some(error.clone()), Vec::new()),
            Some(Fetch::Ready(guilds)) => (false, None, guilds.clone()),
            None => (true, None, Vec::new()),
        };
        let loading_more = self.discover.as_ref().map(|state| state.loading_more).unwrap_or(false);
        let total = guilds.len();

        let hero = self.discover_hero(
            &categories,
            active_category.as_deref(),
            is_searching,
            &query,
            total,
            official,
            developer,
            window,
            cx,
        );

        let body: AnyElement = if loading {
            let mut grid = div().w_full().flex().flex_col().gap(px(GRID_GAP));
            for _ in 0..3 {
                grid = grid.child(Self::discover_skeleton_row(columns));
            }
            grid.into_any_element()
        } else if let Some(message) = failed {
            self.discover_error(message, cx)
        } else if guilds.is_empty() {
            self.discover_empty(is_searching, &query)
        } else {
            self.discover_grid(&guilds, loading_more, columns, layout::card_width(f32::from(window.viewport_size().width),self.nav_vertical()), window, cx)
        };

        // React reserves pb-28 for the floating user panel, pb-52 while in voice.
        let bottom_pad = if self.voice.status == crate::voice::VoiceStatus::Idle {
            112.0
        } else {
            208.0
        };
        let scroll = self
            .discover
            .as_ref()
            .map(|state| state.scroll.clone())
            .unwrap_or_default();
        let column = div()
            .id("discover-scroll")
            .size_full()
            .overflow_y_scroll()
            .track_scroll(&scroll)
            .pb(px(bottom_pad))
            // React scroll-area root `bg-surface-raised/70`.
            .bg(alpha(Theme::surface_raised(), 0.7))
            .flex()
            .flex_col()
            .items_center()
            .child(hero)
            .child(
                div().w_full().flex().justify_center().child(
                    div()
                        .w_full()
                        .max_w(px(MAX_CONTENT_W))
                        .px(px(16.0))
                        .py(px(16.0))
                        .child(body),
                ),
            );

        div()
            .flex_1()
            .min_w_0()
            .h_full()
            .relative()
            // React outer container `bg-surface-raised/95`.
            .bg(alpha(Theme::surface_raised(), 0.95))
            .child(column)
            .child(crate::ui::scrollbar::div_scrollbar("discover-scrollbar", &scroll))
            .child(self.floating_user_panel(cx))
            .into_any_element()
    }

    /// The hero band: filter bar on top, then the big title + subtitle on the left with the
    /// featured-guild cards on the right.
    #[allow(clippy::too_many_arguments)]
    fn discover_hero(
        &mut self,
        categories: &[DiscoveryCategory],
        active_category: Option<&str>,
        is_searching: bool,
        query: &str,
        total: usize,
        official: Option<FeaturedGuild>,
        developer: Option<FeaturedGuild>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let filter_bar = self.discover_filter_bar(categories, active_category, window, cx);

        let title = div()
            .flex()
            .flex_col()
            .gap(px(12.0))
            .flex_1()
            .child(
                div()
                    .text_size(px(48.0))
                    .line_height(px(52.0))
                    .font(crate::theme::inter(FontWeight::BOLD))
                    .text_color(Theme::text_primary())
                    .child(
                        div()
                            .flex()
                            .flex_wrap()
                            .items_center()
                            .gap(px(8.0))
                            .child(s(crate::i18n::tr("discover.heroTitleBefore")))
                            .child(
                                div()
                                    .text_color(Theme::accent_primary())
                                    .child(s(crate::i18n::tr("discover.heroTitleHighlight"))),
                            ),
                    ),
            )
            .child(
                div()
                    .max_w(px(512.0))
                    .text_size(px(18.0))
                    .text_color(Theme::text_muted())
                    .child(s(crate::i18n::tr("discover.subtitle"))),
            )
            .children((is_searching || query.chars().count() >= 2).then(|| {
                let subtitle = if is_searching && total == 0 {
                    crate::i18n::tr("discover.searching").to_owned()
                } else {
                    let base = crate::i18n::tr("discover.searchResults").to_owned();
                    if total > 0 {
                        format!(
                            "{base}  ·  {}",
                            crate::i18n::format("discover.serverCount", &[("count", &total.to_string())])
                        )
                    } else {
                        base
                    }
                };
                div()
                    .mt(px(4.0))
                    .text_size(px(16.0))
                    .text_color(Theme::text_tertiary())
                    .child(s(&subtitle))
            }));

        // Reserve the featured column before its data arrives: two real cards are 60px tall
        // (measured) + 10px gap. Rendering it only when the fetch resolves made the hero row
        // grow after the page appeared — the header layout shift.
        let featured = div()
            .flex()
            .flex_col()
            .gap(px(10.0))
            .flex_none()
            .min_w(px(280.0))
            .max_w(px(360.0))
            .min_h(px(130.0))
            .children(official.map(|guild| self.discover_featured_card(guild, cx)))
            .children(developer.map(|guild| self.discover_featured_card(guild, cx)));

        let hero_row = div()
            .w_full()
            .max_w(px(MAX_CONTENT_W))
            .px(px(16.0))
            .pt(px(16.0))
            .flex()
            // Vertically center the featured/server card beside the hero title.
            .items_center()
            .justify_between()
            .gap(px(48.0))
            .child(title)
            .child(featured);

        // React hero: `pb-12 pt-28 bg-black/40` with the filter bar `absolute top-2` — the 112px
        // top padding exists ONLY to clear that absolutely-positioned bar so the TITLE starts below
        // it. Here the filter bar is a normal flex child at the top, so it already takes its own
        // space; reusing pt-28 would stack a second 112px gap above it (the "fazla boşluk" bug).
        // So the top padding is just React's `top-2` (8px); the bar then the title flow normally.
        div()
            .w_full()
            .flex()
            .flex_col()
            .items_center()
            .bg(alpha(crate::theme::tw::black(), 0.4))
            // A little breathing room above the filter bar at the top of the hero.
            .pt(px(20.0))
            .pb(px(48.0))
            .gap(px(16.0))
            .child(div().w_full().max_w(px(MAX_CONTENT_W)).px(px(16.0)).child(filter_bar))
            .child(hero_row)
            .into_any_element()
    }

    /// The filter bar (React `DiscoveryFilterBar`): a container holding an "All" tab, the category
    /// tabs left-aligned, a "Daha fazla" (More) dropdown for the categories that do not fit, and a
    /// search box on the right. The active tab carries the `bg-surface-inset/60` highlight layer
    /// (React animates a sliding indicator; a static per-tab background is visually identical).
    ///
    /// Overflow (React's hidden "measure" pass + `visibleCount`): every category label's pixel
    /// width is measured with `window.text_system()`, the categories region's width is measured by
    /// an embedded `canvas` into `cat_bar_width`, and the same arithmetic as React splits the tabs
    /// into visible + overflow (the overflow ones go into the More dropdown).
    fn discover_filter_bar(
        &mut self,
        categories: &[DiscoveryCategory],
        active_category: Option<&str>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        use crate::ui::filter_bar::{FilterBar, FilterCategory, FilterSearch, Overflow};

        let is_home =
            active_category.is_none() && !matches!(self.discover.as_ref().map(|s| &s.scope), Some(Scope::Search));

        // The shared bar's categories (React `DiscoveryFilterBar`): plain text tabs with the
        // guild-count badge, no leading icon.
        let bar_categories: Vec<FilterCategory> = categories
            .iter()
            .map(|cat| {
                let id = cat.id.to_string();
                let active = active_category == Some(id.as_str());
                let click_id = id.clone();
                FilterCategory {
                    key: SharedString::from(id),
                    label: SharedString::from(category_label(cat)),
                    icon: None,
                    count: cat.guild_count,
                    active,
                    on_click: Box::new(
                        cx.listener(move |this, _, _, cx| this.discover_select_category(Some(click_id.clone()), cx)),
                    ),
                }
            })
            .collect();

        // The active category key (owned) so the `more` builder can tell whether the selected tab
        // is among the overflow ones (and the More button should light up).
        let active_owned = active_category.map(|id| id.to_owned());
        // Pre-build the full id → dropdown-label map so the `more` builder (handed only the
        // overflow slice) can label the dropdown entries with the guild count.
        let label_for: std::collections::HashMap<String, String> = categories
            .iter()
            .map(|cat| {
                let mut label = category_label(cat);
                if let Some(c) = cat.guild_count.filter(|c| *c > 0) {
                    label = format!("{label}   {c}");
                }
                (cat.id.to_string(), label)
            })
            .collect();

        let region_w = self.discover.as_ref().map(|s| s.cat_bar_width).unwrap_or(0.0);
        let view = cx.entity();
        // The "Daha fazla" (More) dropdown trigger for overflow categories. Built lazily by the
        // shared bar with the overflow slice; it owns a listener capturing its own entries.
        let more = move |overflow: &[crate::ui::filter_bar::FilterCategory]| -> Option<AnyElement> {
            if overflow.is_empty() {
                return None;
            }
            let selected_in_overflow = active_owned
                .as_deref()
                .map(|id| overflow.iter().any(|c| c.key.as_ref() == id))
                .unwrap_or(false);
            let entries: Vec<crate::ui::MenuEntry> = overflow
                .iter()
                .map(|cat| {
                    let id = cat.key.to_string();
                    let label = label_for.get(&id).cloned().unwrap_or_else(|| cat.label.to_string());
                    crate::ui::MenuEntry::item(id, label)
                })
                .collect();
            Some(
                div()
                    .id("discover-tab-more")
                    .debug_selector(|| "discover-tab-more".into())
                    .flex_none()
                    .flex()
                    .items_center()
                    .gap(px(4.0))
                    .h(px(40.0))
                    .px(px(12.0))
                    .rounded(px(12.0))
                    .cursor_pointer()
                    .when(selected_in_overflow, |b| b.bg(alpha(Theme::surface_inset(), 0.6)))
                    .when(!selected_in_overflow, |b| {
                        b.hover(|style| style.bg(alpha(Theme::surface_inset(), 0.3)))
                    })
                    .child(
                        div()
                            .text_size(px(14.0))
                            .font(crate::theme::inter(FontWeight::MEDIUM))
                            .text_color(if selected_in_overflow {
                                Theme::text_primary()
                            } else {
                                Theme::text_tertiary()
                            })
                            .child(s(crate::i18n::tr("discover.categoriesMore"))),
                    )
                    .child(icon("icons/lucide-chevron-down.svg", 16.0, Theme::text_tertiary()))
                    .child(crate::ui::anchor::probe("discover-tab-more"))
                    .on_click(
                        move |event: &gpui::ClickEvent, window: &mut Window, cx: &mut gpui::App| {
                            // DropdownMenu align="center", sideOffset 4: centred below the trigger
                            // (cursor unused). Falls back to the cursor until the trigger is painted.
                            let at = match crate::ui::anchor::bounds("discover-tab-more") {
                                Some(b) => gpui::point(
                                    b.left() + b.size.width / 2.0 - px(crate::ui::Menu::WIDTH / 2.0),
                                    b.bottom() + px(4.0),
                                ),
                                None => event.position(),
                            };
                            let entries = entries.clone();
                            view.update(cx, |this, cx| {
                                this.show_menu(
                                    crate::menus::Owner::DiscoverCategory,
                                    entries,
                                    Vec::new(),
                                    at,
                                    window,
                                    cx,
                                );
                            });
                        },
                    )
                    .into_any_element(),
            )
        };

        let measure_view = cx.entity();
        let search_input = self.discover.as_ref().map(|state| state.search.clone());
        let search_expanded = self.discover.as_ref().map(|s| s.search_expanded).unwrap_or(false);
        let search_closing = self.discover.as_ref().map(|s| s.search_closing).unwrap_or(false);

        let filters = FilterBar {
            id_prefix: "discover",
            all_label: SharedString::from(crate::i18n::tr("discover.allCategories")),
            all_active: is_home,
            on_all: Box::new(cx.listener(|this, _, _, cx| this.discover_select_category(None, cx))),
            categories: bar_categories,
            overflow: Overflow::Dropdown {
                region_w,
                measure: Box::new(move |w, cx| {
                    measure_view.update(cx, |this, cx| {
                        if let Some(state) = this.discover.as_mut() {
                            if (state.cat_bar_width - w).abs() > 0.5 {
                                state.cat_bar_width = w;
                                cx.notify();
                            }
                        }
                    });
                }),
                more: Box::new(more),
            },
            search: FilterSearch {
                expanded: search_expanded,
                closing: search_closing,
                input: search_input.filter(|_| search_expanded),
                on_open: Box::new(cx.listener(|this, _, window, cx| this.discover_open_search(window, cx))),
                on_close: Box::new(cx.listener(|this, _, _, cx| this.discover_close_search(cx))),
            },
        }
        .render(window);
        if let Some(probe) = self.tour_probe(crate::app_tour::Target::DiscoverTabs) {
            div().relative().w_full().child(filters).child(probe).into_any_element()
        } else {
            filters
        }
    }

    /// Joined guilds receive live edits and removals. All other designs come
    /// directly from the discovery response, without a membership lookup.
    fn discover_tag(id: &str, is_member: bool, listed: Option<&crate::server_tag::TagStyle>) -> Option<gpui::Div> {
        let live;
        let style = if is_member {
            live = crate::server_tag::guild_style_or(id, listed);
            live.as_ref()
        } else {
            listed
        }?;
        style.valid().then(|| {
            crate::server_tag::badge(style).debug_selector(|| format!("discover-tag-{id}-{}", style.tag))
        })
    }

    /// One featured-guild card (React `DiscoveryHeader` `FeaturedGuildItem`).
    fn discover_featured_card(&mut self, guild: FeaturedGuild, cx: &mut Context<Self>) -> AnyElement {
        let avatar = self.avatar_shaped(guild.avatar_url.as_deref(), &guild.name, 40.0, 14.0, Some(12.0), cx);
        let guild_id = guild.id.clone();
        let is_member = self.data().is_some_and(|d| d.guilds.iter().any(|g| g.id == guild.id));
        div()
            .id(SharedString::from(format!("discover-featured-{}", guild.id)))
            .relative()
            .flex()
            .items_center()
            .gap(px(12.0))
            .pl(px(10.0))
            .pr(px(16.0))
            .py(px(8.0))
            .min_w(px(280.0))
            .rounded(px(8.0))
            .cursor_pointer()
            .bg(alpha(Theme::surface_overlay(), 0.5))
            .hover(|style| style.bg(alpha(Theme::surface_overlay(), 0.7)))
            .child(crate::ui::raised_fill(8.0))
            .child(avatar)
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .child(
                        // React: `flex items-center gap-1.5` with the name `truncate` (NOT flex-1)
                        // and the tick `shrink-0` right after it. The name takes only its own width
                        // (clipped if long), so the tick sits immediately beside it — not pushed to
                        // the far right. `flex_1` on the name caused the space-between look.
                        div()
                            .flex()
                            .items_center()
                            .gap(px(6.0))
                            .min_w_0()
                            .child(
                                div()
                                    .min_w_0()
                                    .truncate()
                                    .text_size(px(14.0))
                                    .font(crate::theme::inter(FontWeight::SEMIBOLD))
                                    .text_color(Theme::text_primary())
                                    .child(s(&guild.name)),
                            )
                            .children(Self::discover_tag(&guild.id, is_member, guild.server_tag.as_ref()))
                            .children(guild.is_verified.then(|| {
                                div().flex_none().child(icon(
                                    "icons/solar-verified-check-bold.svg",
                                    16.0,
                                    Theme::accent_primary_text(),
                                ))
                            })),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(6.0))
                            .text_size(px(12.0))
                            .text_color(Theme::text_muted())
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap(px(4.0))
                                    .child(
                                        div()
                                            .size(px(6.0))
                                            .rounded_full()
                                            .bg(alpha(Theme::accent_primary(), 0.9)),
                                    )
                                    .child(s(&format!(
                                        "{} {}",
                                        format_count(guild.online_count),
                                        crate::i18n::tr("discover.online")
                                    ))),
                            )
                            .child(div().text_color(Theme::text_tertiary()).child("·"))
                            .child(s(&format!(
                                "{} {}",
                                format_count(guild.member_count),
                                crate::i18n::tr("discover.members")
                            ))),
                    ),
            )
            .child(crate::ui::raised_edge(8.0))
            .on_click(cx.listener(move |this, _, _, cx| this.discover_open_guild(guild_id.clone(), cx)))
            .into_any_element()
    }

    /// Responsive guild-card grid, with a matching trailing skeleton row while a page is loading.
    fn discover_grid(&mut self, guilds: &[DiscoveryGuild], loading_more: bool, columns:usize, card_width:f32, window: &mut gpui::Window, cx: &mut Context<Self>) -> AnyElement {

        let footer = loading_more.then(||Self::discover_skeleton_row(columns));

        // React uses a CSS `grid grid-cols-4`, but this vendored GPUI's Taffy grid does not lay the
        // cards out (they collapsed to zero-height rows — the "empty lines" bug). Use responsive
        // flex rows instead: each row contains up to `columns` cards and a short row gets spacers
        // so its cards keep the same width instead of stretching.
        let mut column = div().w_full().flex().flex_col().gap(px(GRID_GAP));
        // Only the rows near the viewport are built (see `scroll_cull`); the others are spacers of their last height.
        for (index, chunk) in guilds.chunks(columns).enumerate() {
            let block = crate::scroll_cull::page::cull(window, cx, &format!("discover-row-{index}"));
            let body = block.visible.then(|| {
                let mut row = div().w_full().flex().gap(px(GRID_GAP));
                for guild in chunk {
                    row = row.child(div().flex_1().min_w_0().child(self.discover_card(guild, card_width, window, cx)));
                }
                // pad a short final row so cards do not stretch to fill the row
                for _ in chunk.len()..columns {
                    row = row.child(div().flex_1().min_w_0());
                }
                row.into_any_element()
            });
            column = column.child(block.wrap(body));
        }

        column.children(footer).into_any_element()
    }

    /// One row of static card placeholders (React renders `columnsCount` CardSkeletons per row).
    fn discover_skeleton_row(columns:usize) -> gpui::Div {
        let mut row = div().w_full().flex().gap(px(GRID_GAP));
        for _ in 0..columns {
            row = row.child(div().flex_1().min_w_0().child(Self::discover_skeleton_card()));
        }
        row
    }

    /// Mirrors discover_card(): banner, avatar with ring, name, 3 description lines, category
    /// and counts. Static like the tasks skeleton, so loading does not keep an animation loop.
    fn discover_skeleton_card() -> gpui::Div {
        let bar = |width: f32, height: f32, opacity: f32| {
            div()
                .w(gpui::relative(width))
                .h(px(height))
                .flex_none()
                .rounded(px(4.0))
                .bg(alpha(Theme::surface_overlay(), opacity))
        };
        div()
            .relative()
            .flex()
            .flex_col()
            .overflow_hidden()
            .rounded(px(12.0))
            .bg(alpha(Theme::surface_overlay(), 0.5))
            .child(crate::ui::raised_fill(12.0))
            .child(
                div()
                    .w_full()
                    .h(px(104.0))
                    .rounded_tl(px(12.0))
                    .rounded_tr(px(12.0))
                    .bg(alpha(Theme::surface_overlay(), 0.5)),
            )
            .child(
                div()
                    .px(px(16.0))
                    .pb(px(16.0))
                    .mt(px(-40.0))
                    .flex()
                    .flex_col()
                    .items_start()
                    .gap(px(6.0))
                    .child(
                        div()
                            // concentric: the ring's outer radius is the picture's radius plus the ring's width, so
                            // the hole is exactly as round as the picture and no corner gap is left
                            .rounded(px(AVATAR_RADIUS + AVATAR_RING))
                            .border(px(AVATAR_RING))
                            .border_color(Theme::surface_raised())
                            .child(
                                div()
                                    .size(px(64.0))
                                    .rounded(px(12.0))
                                    .bg(alpha(Theme::surface_overlay(), 0.7)),
                            ),
                    )
                    .child(
                        div()
                            .w_full()
                            .flex()
                            .flex_col()
                            .child(bar(1.0, 20.0, 0.5).w(px(128.0)).rounded(px(6.0)))
                            .child(
                                div()
                                    .mt(px(4.0))
                                    .h(px(48.0))
                                    .w_full()
                                    .flex()
                                    .flex_col()
                                    .gap(px(6.0))
                                    .child(bar(1.0, 12.0, 0.4))
                                    .child(bar(5.0 / 6.0, 12.0, 0.4))
                                    .child(bar(2.0 / 3.0, 12.0, 0.4)),
                            )
                            .child(div().mt(px(4.0)).child(bar(1.0, 16.0, 0.4).w(px(64.0))))
                            .child(
                                div()
                                    .mt(px(8.0))
                                    .w_full()
                                    .pt(px(8.0))
                                    .border_t_1()
                                    .border_color(Theme::border_subtle())
                                    .flex()
                                    .items_center()
                                    .gap(px(12.0))
                                    .child(
                                        div()
                                            .flex()
                                            .items_center()
                                            .gap(px(6.0))
                                            .child(
                                                div()
                                                    .size(px(6.0))
                                                    .rounded_full()
                                                    .bg(alpha(Theme::surface_overlay(), 0.6)),
                                            )
                                            .child(bar(1.0, 12.0, 0.4).w(px(48.0))),
                                    )
                                    .child(
                                        div()
                                            .flex()
                                            .items_center()
                                            .gap(px(6.0))
                                            .child(
                                                div()
                                                    .size(px(6.0))
                                                    .rounded_full()
                                                    .bg(alpha(Theme::surface_overlay(), 0.6)),
                                            )
                                            .child(bar(1.0, 12.0, 0.4).w(px(56.0))),
                                    ),
                            ),
                    ),
            )
            .child(crate::ui::raised_edge(12.0))
    }

    /// One discoverable-guild card (React `DiscoveryGuildCard`): banner/splash, LIVE badge,
    /// "member" badge, avatar, name + marks, description, category chip, member/online counts.
    fn discover_card(&mut self, guild: &DiscoveryGuild, card_width:f32, window: &gpui::Window, cx: &mut Context<Self>) -> AnyElement {
        let is_member = self
            .data()
            .map(|data| data.guilds.iter().any(|g| g.id == guild.id))
            .unwrap_or(false);
        let image = guild.discovery_splash_url.as_deref().or(guild.banner_url.as_deref());
        let is_live = guild.is_creator && guild.is_live;

        // Banner (React `h-26` = 104px) with a soft accent gradient fallback behind the image.
        let banner_image = image.and_then(|url| {
            self.images
                .get_responsive_cover(url, card_width.round().max(1.0) as u32, 104, cx)
                .map(|rendered| (url.to_owned(), rendered))
        });
        // Crop to the responsive card ratio before painting so top corner radii stay on the visible image.
        let banner = div()
            .w_full()
            .h(px(104.0))
            .relative()
            .overflow_hidden()
            .rounded_tl(px(12.0))
            .rounded_tr(px(12.0))
            .bg(gpui::linear_gradient(
                135.0,
                gpui::linear_color_stop(alpha(Theme::accent_primary(), 0.15), 0.0),
                gpui::linear_color_stop(alpha(Theme::surface_raised(), 0.5), 1.0),
            ))
            .children(banner_image.map(|(url, rendered)| {
                crate::media::picture(rendered, format!("discover-banner-{url}"))
                    .absolute()
                    .inset_0()
                    .size_full()
                    .object_fit(gpui::ObjectFit::Cover)
                    .rounded_tl(px(12.0))
                    .rounded_tr(px(12.0))
            }))
            .children(is_live.then(|| {
                div()
                    .absolute()
                    .top(px(8.0))
                    .left(px(8.0))
                    .flex()
                    .items_center()
                    .gap(px(6.0))
                    .px(px(8.0))
                    .py(px(4.0))
                    .rounded(px(6.0))
                    .bg(Theme::status_error())
                    .child(div().size(px(6.0)).rounded_full().bg(crate::theme::tw::white()))
                    .child(
                        div()
                            .text_size(px(11.0))
                            .font(crate::theme::inter(FontWeight::MEDIUM))
                            .text_color(crate::theme::tw::white())
                            .child(s(crate::i18n::tr("creatorPanel.liveBadge"))),
                    )
            }))
            .children(is_member.then(|| {
                div()
                    .absolute()
                    .top(px(8.0))
                    .right(px(8.0))
                    .flex()
                    .items_center()
                    .gap(px(6.0))
                    .px(px(10.0))
                    .py(px(4.0))
                    .rounded(px(8.0))
                    .bg(Theme::surface_raised())
                    .border_1()
                    .border_color(Theme::border_subtle())
                    .child(icon(
                        "icons/solar-verified-check-bold.svg",
                        14.0,
                        Theme::accent_primary(),
                    ))
                    .child(
                        div()
                            .text_size(px(11.0))
                            .font(crate::theme::inter(FontWeight::MEDIUM))
                            .text_color(Theme::text_secondary())
                            .child(s(crate::i18n::tr("discover.alreadyMember"))),
                    )
            }));

        // Name row with verified / creator marks.
        let name_row = div()
            .w_full()
            .min_w_0()
            .flex()
            .items_center()
            .gap(px(4.0))
            .child(
                div()
                    .flex_initial()
                    .min_w_0()
                    .truncate()
                    .text_size(px(16.0))
                    .font(crate::theme::inter(FontWeight::SEMIBOLD))
                    .text_color(Theme::text_primary())
                    .child(s(&guild.name)),
            )
            .children(Self::discover_tag(&guild.id, is_member, guild.server_tag.as_ref()))
            .children(guild.is_verified.then(|| {
                icon(
                    "icons/solar-verified-check-bold.svg",
                    18.0,
                    Theme::accent_primary_text(),
                )
            }))
            .children((guild.is_creator).then(|| {
                icon(
                    "icons/solar-clapperboard-play-bold-duotone.svg",
                    18.0,
                    crate::theme::tw::red_400(),
                )
            }));

        // Description (React clamps to 3 lines; a fixed-height block approximates it).
        let description_text = guild.description.as_deref().unwrap_or("");
        let description = div()
            .mt(px(4.0))
            .h(px(48.0))
            .overflow_hidden()
            .text_size(px(12.0))
            .line_height(px(16.0))
            .text_color(Theme::text_tertiary())
            .child(s(description_text));
        // React: a description cut off at three lines shows in full in a HoverCard (openDelay 300, closeDelay 100)
        let clamped = crate::ui::tooltip::wrapped_line_count(
            &window.text_system(),
            description_text,
            12.0,
            FontWeight::NORMAL,
            card_width - 2.0 - 32.0,
        ) > 3;
        let description = crate::ui::HoverCard::new(
            gpui::ElementId::Name(SharedString::from(format!("discover-description-{}", guild.id))),
            description,
        )
        .side(crate::ui::HoverSide::Top)
        .align(crate::ui::HoverAlign::Start)
        .side_offset(8.0)
        .tone(crate::ui::HoverTone::Raised)
        .width(288.0)
        .delays(300, 100)
        .enabled(clamped && !description_text.is_empty())
        .child(
            div()
                .text_size(px(12.0))
                .line_height(px(19.5))
                .text_color(Theme::text_secondary())
                .child(s(description_text)),
        );

        // Always reserve the chip row: servers without a category would otherwise sit ~24px
        // shorter, so the counts row stops lining up across the grid. 20.18 = 10px text line
        // (1.618) + 2px vertical padding.
        let category_chip = div()
            .mt(px(4.0))
            .h(px(20.18))
            .flex()
            .items_center()
            .children(guild.primary_category.as_ref().map(|cat| {
                // Wrapped in a left-aligned row so the chip hugs its text (a flex-col child
                // otherwise stretches to the full card width).
                div()
                    .px(px(6.0))
                    .py(px(2.0))
                    .rounded(px(4.0))
                    .bg(jubbio_ui::chip_bg())
                    .text_size(px(10.0))
                    .font(crate::theme::inter(FontWeight::MEDIUM))
                    .text_color(Theme::text_tertiary())
                    .child(SharedString::from(category_label(cat)))
            }));

        // Member / online counts row.
        let counts = div()
            .mt(px(8.0))
            .w_full()
            .pt(px(8.0))
            .border_t_1()
            .border_color(Theme::border_subtle())
            .flex()
            .items_center()
            .gap(px(6.0))
            .text_size(px(12.0))
            .font(crate::theme::inter(FontWeight::MEDIUM))
            .text_color(Theme::text_tertiary())
            .children((guild.online_count > 0).then(|| {
                div()
                    .flex()
                    .items_center()
                    .gap(px(6.0))
                    .text_color(alpha(Theme::accent_primary_text(), 0.9))
                    .child(
                        div()
                            .size(px(6.0))
                            .rounded_full()
                            .bg(alpha(Theme::accent_primary(), 0.9)),
                    )
                    .child(s(&format!(
                        "{} {}",
                        format_count(guild.online_count),
                        crate::i18n::tr("discover.online")
                    )))
            }))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(6.0))
                    .child(div().size(px(6.0)).rounded_full().bg(Theme::surface_inset()))
                    .child(s(&format!(
                        "{} {}",
                        format_count(guild.member_count),
                        crate::i18n::tr("discover.members")
                    ))),
            );

        let avatar = self.avatar_shaped(guild.avatar_url.as_deref(), &guild.name, 64.0, 16.0, Some(AVATAR_RADIUS), cx);

        let guild_id = guild.id.clone();
        let report_guild = guild.id.clone();
        let report_name = guild.name.clone();
        div()
            .id(SharedString::from(format!("discover-card-{}", guild.id)))
            .on_mouse_down(gpui::MouseButton::Right, cx.listener(move |this, event: &gpui::MouseDownEvent, window, cx| {
                cx.stop_propagation();
                this.show_menu(
                    crate::menus::Owner::DiscoverGuild(report_guild.clone(), report_name.clone()),
                    vec![crate::ui::MenuEntry::item("discover-report", crate::i18n::tr("discover.report"))
                        .icon("icons/solar-flag-bold-duotone.svg").destructive()],
                    Vec::new(), event.position, window, cx,
                );
            }))
            .relative()
            .flex()
            .flex_col()
            .overflow_hidden()
            .rounded(px(12.0))
            .cursor_pointer()
            .bg(alpha(Theme::surface_overlay(), 0.5))
            .child(crate::ui::raised_fill(12.0))
            .child(banner)
            .child(
                div()
                    .px(px(16.0))
                    .pb(px(16.0))
                    .mt(px(-40.0))
                    .flex()
                    .flex_col()
                    .items_start()
                    .gap(px(6.0))
                    // avatar ring: a surface-raised border ring like React's `ring-6 ring-surface-raised`.
                    .child(
                        div()
                            .rounded(px(16.0))
                            .border(px(6.0))
                            .border_color(Theme::surface_raised())
                            .child(avatar),
                    )
                    .child(
                        div()
                            .w_full()
                            .flex()
                            .flex_col()
                            .child(name_row)
                            .child(description)
                            .child(category_chip)
                            .child(counts),
                    ),
            )
            .child(crate::ui::raised_edge(12.0))
            .debug_selector(|| format!("discover-card-{guild_id}"))
            .on_click(cx.listener(move |this, _, _, cx| this.discover_open_guild(guild_id.clone(), cx)))
            .into_any_element()
    }

    fn discover_empty(&self, is_searching: bool, query: &str) -> AnyElement {
        let (title, desc) = if is_searching {
            (
                crate::i18n::tr("discover.noResults").to_owned(),
                crate::i18n::format("discover.noResultsDesc", &[("query", query)]),
            )
        } else {
            (
                crate::i18n::tr("discover.noServers").to_owned(),
                crate::i18n::tr("discover.noServersDesc").to_owned(),
            )
        };
        div().w_full().child(
            crate::ui::EmptyState::new(title)
                .icon(icon("icons/solar-magnifer-bold-duotone.svg", 28.0, Theme::text_muted()))
                .description(desc),
        ).into_any_element()
    }

    fn discover_error(&mut self, message: String, cx: &mut Context<Self>) -> AnyElement {
        div()
            .w_full()
            .py(px(64.0))
            .flex()
            .flex_col()
            .items_center()
            .gap(px(12.0))
            .child(
                div()
                    .text_size(px(16.0))
                    .font(crate::theme::inter(FontWeight::SEMIBOLD))
                    .text_color(Theme::text_secondary())
                    .child(s(crate::i18n::tr("discover.errorTitle"))),
            )
            .child(
                div()
                    .max_w(px(360.0))
                    .text_size(px(13.0))
                    .text_color(Theme::text_muted())
                    .child(s(crate::i18n::tr("discover.errorDesc"))),
            )
            .child(
                div()
                    .text_size(px(11.0))
                    .text_color(alpha(Theme::destructive(), 0.7))
                    .child(s(&message)),
            )
            .child(
                div()
                    .id("discover-retry")
                    .mt(px(4.0))
                    .px(px(16.0))
                    .h(px(36.0))
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded(px(8.0))
                    .cursor_pointer()
                    .bg(alpha(Theme::surface_inset(), 0.6))
                    .hover(|style| style.bg(Theme::interactive_muted()))
                    .text_size(px(13.0))
                    .font(crate::theme::inter(FontWeight::MEDIUM))
                    .text_color(Theme::text_secondary())
                    .child(s(crate::i18n::tr("discover.retry")))
                    .on_click(cx.listener(|this, _, _, cx| this.load_discover_guilds(cx))),
            )
            .into_any_element()
    }
}
