//! The App Store page (React `StorePage.tsx` / `StoreContent`). Ported to match the React layout:
//! a hero band (title + highlight + subtitle, with a "Jubbio Developers" dev-server card on the
//! right) and a CONTENT-TYPE filter bar on top (`all` / `bot` / `gui` / `theme`), then either the
//! rich home layout (hero featured card, a featured carousel, top charts, staff picks, newly added,
//! all apps) when nothing is filtered, or a flat results grid while searching / filtering. When the
//! `bot` content type is active a secondary category nav (`store.categories`) shows below the hero.
//!
//! React is the single source of truth; the Slint client is the secondary reference. //! `StoreBuiltinApps` shows the admin-marked official apps
//! (`is_official` + `gui_enabled`) and `StoreThemes` the built-in themes. Clicking an app card opens its detail sub-page
//! (`store_detail.rs`, React `StoreAppDetailPage`) via `open_store_detail`.
use crate::home::{Fetch, HomeView};
use crate::input::{Submit, TextInput};
use crate::rest::developer::{GetPublicApplicationsParams, GetPublicApplicationsParamsType, PublicApplication};
use crate::theme::{alpha, Theme};
use crate::ui::{icon, ScrollMetrics};
use gpui::{
    div, prelude::*, px, AnyElement, Context, Entity, FontWeight, ScrollHandle,
    SharedString, Window,
};

/// Jubbio Developer Server id (React `DEV_SERVER_ID`).
const DEV_SERVER_ID: &str = "529364362352140288";

/// Grid-card banner width/height. The web's flat `h-20` strip looked cropped on wide cells.
const CARD_BANNER_RATIO: f32 = 5.0 / 2.0;
const GRID_GAP: f32 = 16.0;
const COLUMNS: usize = 4;
/// How far from the bottom (px) the grid triggers the next page.
const LOAD_MORE_THRESHOLD: f32 = 400.0;

/// React `CONTENT_TYPES`: the top filter bar tabs (content type, not category). key + i18n label.
const CONTENT_TYPES: &[(&str, &str, &str)] = &[
    ("all", "store.types.all", "icons/solar-widget-bold-duotone.svg"),
    ("bot", "store.types.bot", "icons/solar-bot-bold-duotone.svg"),
    ("gui", "store.types.gui", "icons/solar-window-frame-bold-duotone.svg"),
    ("theme", "store.types.theme", "icons/solar-palette-bold-duotone.svg"),
];

/// React `CATEGORIES`: the bot subcategory nav shown when content type is `bot`.
const CATEGORIES: &[(&str, &str, &str)] = &[
    ("all", "store.categories.all", "icons/solar-stars-bold-duotone.svg"),
    (
        "moderation",
        "store.categories.moderation",
        "icons/solar-shield-bold-duotone.svg",
    ),
    // `solar:music-note` has no duotone asset bundled; headphones is the closest music glyph.
    (
        "music",
        "store.categories.music",
        "icons/solar-headphones-round-bold-duotone.svg",
    ),
    ("games", "store.categories.games", "icons/solar-gamepad-bold.svg"),
    (
        "utility",
        "store.categories.utility",
        "icons/solar-settings-bold-duotone.svg",
    ),
    (
        "social",
        "store.categories.social",
        "icons/solar-chat-round-bold-duotone.svg",
    ),
];

/// Open state of the store page.
pub struct StoreState {
    /// The public applications currently displayed and their paging cursor.
    pub apps: Fetch<Vec<PublicApplication>>,
    /// React `officialApps`: official GUI apps split off the fetched pages (shown in the "Jubbio
    /// apps" section, never in the community grid).
    pub official_apps: Vec<PublicApplication>,
    pub next_cursor: Option<String>,
    pub loading_more: bool,
    /// React `contentType`: the active top-bar tab (`all` / `bot` / `gui` / `theme`).
    pub content_type: String,
    /// React `activeCategory`: the bot subcategory (`all` = no tag). Only meaningful for `bot`.
    pub category: String,
    /// The submitted search query (empty = not searching).
    pub query: String,
    /// The search text input (Submit runs the search).
    pub search: Entity<TextInput>,
    /// React `searchExpanded`: the bar shows only a search ICON until clicked.
    pub search_expanded: bool,
    pub search_closing: bool,
    /// The filter bar's category region width measured last frame (canvas prepaint); drives the
    /// visible/overflow split for the "Daha fazla" dropdown.
    pub cat_bar_width: f32,
    pub scroll: ScrollHandle,
    /// The featured carousel's horizontal offset in px (0 = start, grows positive as it scrolls
    /// right). Driven manually by the wheel + drag so the page never scrolls instead.
    pub featured_offset: f32,
    /// The carousel viewport width measured last frame (canvas prepaint) to clamp the offset.
    pub featured_viewport: f32,
    /// In-flight carousel drag: the mouse x where the grab started and the offset at that moment.
    pub featured_drag: Option<(f32, f32)>,
    /// Bumped on every scope change / first load so a late page response is dropped.
    pub epoch: u64,
    /// React `StoreThemes` `saving`: the theme whose apply request is in flight.
    pub theme_saving: Option<String>,
    dev_server_request: Option<gpui::Task<()>>,
}

fn s(text: impl Into<String>) -> SharedString {
    SharedString::from(text.into())
}

pub(crate) fn store_name_row(app: &PublicApplication, scope: &str, label: gpui::Div) -> gpui::Div {
    store_name_row_sized(app, scope, label, 14.0)
}

fn store_name_row_sized(app: &PublicApplication, scope: &str, label: gpui::Div, mark_size: f32) -> gpui::Div {
    div().w_full().min_w_0().flex().items_center().gap(px(if scope == "hero" { 6.0 } else { 4.0 }))
        .child(label.min_w_0().truncate())
        .when(app.bot.is_some() && app.bot_verified == Some(true), |row| {
            row.child(crate::ui::user_badges::verified_bot_mark(&format!("store-{scope}-{}", app.id), mark_size))
        })
}

pub(crate) fn store_content_column(width: f32) -> gpui::Div {
    // A definite width keeps the scroll area's centred flex children from measuring at min-content.
    div().w(px(width)).max_w_full().min_w_0().flex_none().px(px(16.0))
}

pub(crate) fn fetch_store_developer(api: &crate::app_api::AppApi) -> Result<crate::rest::types::discovery::DiscoveryGuild, crate::app_api::ApiError> {
    let guild = crate::rest::guilds::get_guild(api, DEV_SERVER_ID)?;
    if guild.id != DEV_SERVER_ID {
        return Err(crate::app_api::ApiError::local(crate::i18n::tr("common.error")));
    }
    Ok(crate::rest::types::discovery::DiscoveryGuild {
        id: guild.id,
        name: guild.name,
        description: guild.description,
        avatar_url: guild.avatar_url,
        banner_url: guild.banner_url,
        discovery_splash_url: guild.discovery_splash_url.or(guild.splash_url),
        member_count: guild.member_count,
        online_count: guild.online_count,
        is_verified: guild.is_verified,
        preferred_locale: guild.preferred_locale,
        ..Default::default()
    })
}

/// A store i18n label (the `store.*` keys live in the shared catalog).
fn tr(key: &str) -> String {
    crate::i18n::tr_dynamic(key).to_owned()
}

/// Clip a string to at most `max` characters and append `…` when it was cut (the dm_cards.rs
/// approach, for a reliable single-line ellipsis where GPUI's `truncate()` does not clip).
fn clip_ellipsis(text: &str, max: usize) -> String {
    let flat: String = text.replace(['\r', '\n'], " ");
    let short: String = flat.chars().take(max).collect();
    if short.chars().count() < flat.chars().count() {
        format!("{short}…")
    } else {
        short
    }
}

/// Compact count (React `toLocaleString` is approximated by the discover formatter).
fn format_count(count: i64) -> String {
    if count >= 1_000_000 {
        format!("{:.1}M", count as f64 / 1_000_000.0)
    } else if count >= 1_000 {
        format!("{:.1}K", count as f64 / 1_000.0)
    } else {
        count.to_string()
    }
}

/// React `serverCount` label with the count interpolated (fallback "{n} sunucu").
fn server_count_label(count: i64) -> String {
    let label = crate::i18n::format("store.serverCount", &[("count", &count.to_string())]);
    if label == "store.serverCount" {
        format!("{} sunucu", format_count(count))
    } else {
        label
    }
}

/// The display name of an app (React: the GUI name, else the bot display name / username).
/// React: admin-marked GUI apps are official ("Jubbio apps"); everything else is community.
fn split_official(apps: Vec<PublicApplication>) -> (Vec<PublicApplication>, Vec<PublicApplication>) {
    apps.into_iter()
        .partition(|app| app.is_official == Some(true) && app.gui_enabled == Some(true))
}

fn app_name(app: &PublicApplication) -> String {
    if app.gui_enabled == Some(true) {
        return app.name.clone();
    }
    app.bot
        .as_ref()
        .and_then(|bot| {
            bot.display_name
                .clone()
                .filter(|name| !name.is_empty())
                .or_else(|| (!bot.username.is_empty()).then(|| bot.username.clone()))
        })
        .unwrap_or_else(|| app.name.clone())
}

/// The bio/description of an app (React: GUI description, else bot bio / description).
fn app_bio(app: &PublicApplication) -> String {
    if app.gui_enabled == Some(true) {
        return app.description.clone();
    }
    app.bot
        .as_ref()
        .and_then(|bot| bot.bio.clone().filter(|bio| !bio.is_empty()))
        .unwrap_or_else(|| app.description.clone())
}

fn app_avatar_url(app: &PublicApplication) -> Option<String> {
    app.bot
        .as_ref()
        .and_then(|bot| bot.avatar_url.clone())
        .or_else(|| app.avatar_url.clone())
}

fn app_banner_url(app: &PublicApplication) -> Option<String> {
    app.bot.as_ref().and_then(|bot| bot.banner_url.clone())
}

fn app_type_label(app: &PublicApplication) -> String {
    if app.gui_enabled == Some(true) {
        tr("store.types.gui")
    } else {
        tr("store.types.bot")
    }
}

impl HomeView {
    /// Opens the store page and loads it if not already open. Mutually exclusive with the other
    /// body pages, matching `open_discover`.
    pub fn open_store(&mut self, cx: &mut Context<Self>) {
        self.prepare_route(&crate::navigation::Route::Store, cx);
        if self.store.is_none() {
            let search = cx.new(|cx| {
                TextInput::new(
                    crate::i18n::tr("store.searchPlaceholder"),
                    false,
                    cx,
                )
            });
            cx.subscribe(&search, |this, _, _: &Submit, cx| this.store_submit_search(cx))
                .detach();
            self.store = Some(StoreState {
                apps: Fetch::Loading,
                official_apps: Vec::new(),
                next_cursor: None,
                loading_more: false,
                content_type: "all".to_owned(),
                category: "all".to_owned(),
                query: String::new(),
                search,
                search_expanded: false,
                search_closing: false,
                cat_bar_width: 0.0,
                scroll: ScrollHandle::new(),
                featured_offset: 0.0,
                featured_viewport: 0.0,
                featured_drag: None,
                epoch: 0,
                theme_saving: None,
                dev_server_request: None,
            });
            self.load_store_apps(cx);
        }
        self.sync_gateway_subscriptions();
        cx.notify();
    }

    /// Loads the first page for the current content type / category / search
    /// (React `fetchApplications`). The `theme` tab fetches nothing.
    fn load_store_apps(&mut self, cx: &mut Context<Self>) {
        let Some(session) = self.data().map(|data| data.session.clone()) else {
            return;
        };
        let (content_type, category, query) = {
            let Some(state) = self.store.as_mut() else { return };
            state.epoch = crate::navigation::next_request_epoch();
            state.next_cursor = None;
            state.loading_more = false;
            if state.content_type == "theme" {
                // React: the theme tab renders StoreThemes only; no applications fetch.
                state.apps = Fetch::Ready(Vec::new());
                cx.notify();
                return;
            }
            state.apps = Fetch::Loading;
            (state.content_type.clone(), state.category.clone(), state.query.clone())
        };
        let epoch = self.store.as_ref().map(|s| s.epoch).unwrap_or(0);
        let type_param = match content_type.as_str() {
            "bot" => Some(GetPublicApplicationsParamsType::Bot),
            "gui" => Some(GetPublicApplicationsParamsType::Gui),
            _ => None,
        };
        let work = cx.background_spawn(async move {
            let api = crate::app_api::AppApi::for_session(session, 0)?;
            let params = GetPublicApplicationsParams {
                r#type: type_param,
                limit: Some(24),
                tag: (category != "all").then_some(category),
                search: (!query.is_empty()).then_some(query),
                ..Default::default()
            };
            crate::rest::developer::get_public_applications(&api, Some(&params))
        });
        cx.spawn(async move |this, cx| {
            let result = work.await;
            let _ = this.update(cx, |this, cx| {
                let Some(state) = this.store.as_mut() else { return };
                if state.epoch != epoch {
                    return;
                }
                match result {
                    Ok(response) => {
                        state.next_cursor = response.cursors.next.clone();
                        let (official, community) = split_official(response.applications);
                        state.official_apps = official;
                        state.apps = Fetch::Ready(community);
                    }
                    Err(error) => state.apps = Fetch::Failed(error.message),
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// Appends the next page (React `handleLoadMore`): cursor-based, deduplicated by id.
    fn load_more_store(&mut self, cx: &mut Context<Self>) {
        let Some(session) = self.data().map(|data| data.session.clone()) else {
            return;
        };
        let (content_type, category, query, cursor, epoch) = {
            let Some(state) = self.store.as_mut() else { return };
            if state.loading_more || state.content_type == "theme" {
                return;
            }
            let Some(cursor) = state.next_cursor.clone() else {
                return;
            };
            state.loading_more = true;
            (
                state.content_type.clone(),
                state.category.clone(),
                state.query.clone(),
                cursor,
                state.epoch,
            )
        };
        let type_param = match content_type.as_str() {
            "bot" => Some(GetPublicApplicationsParamsType::Bot),
            "gui" => Some(GetPublicApplicationsParamsType::Gui),
            _ => None,
        };
        let work = cx.background_spawn(async move {
            let api = crate::app_api::AppApi::for_session(session, 0)?;
            let params = GetPublicApplicationsParams {
                r#type: type_param,
                limit: Some(24),
                cursor: Some(cursor),
                tag: (category != "all").then_some(category),
                search: (!query.is_empty()).then_some(query),
                ..Default::default()
            };
            crate::rest::developer::get_public_applications(&api, Some(&params))
        });
        cx.spawn(async move |this, cx| {
            let result = work.await;
            let _ = this.update(cx, |this, cx| {
                let Some(state) = this.store.as_mut() else { return };
                if state.epoch != epoch {
                    return;
                }
                state.loading_more = false;
                if let Ok(response) = result {
                    state.next_cursor = response.cursors.next.clone();
                    let (official, community) = split_official(response.applications);
                    state.official_apps.extend(official);
                    if let Fetch::Ready(existing) = &mut state.apps {
                        for app in community {
                            if !existing.iter().any(|a| a.id == app.id) {
                                existing.push(app);
                            }
                        }
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// React: selecting a top-bar content type resets the bot category to `all` and clears search.
    fn store_select_content_type(&mut self, content_type: &str, cx: &mut Context<Self>) {
        {
            let Some(state) = self.store.as_mut() else { return };
            if state.content_type == content_type && state.category == "all" && state.query.is_empty() {
                return;
            }
            state.content_type = content_type.to_owned();
            state.category = "all".to_owned();
            state.query.clear();
            state.search.update(cx, |input, cx| input.clear(cx));
            state.scroll.set_offset(gpui::point(px(0.0), px(0.0)));
        }
        self.load_store_apps(cx);
    }

    /// A content type picked from the filter bar's "Daha fazla" dropdown.
    pub(crate) fn store_category_picked(&mut self, action: &str, cx: &mut Context<Self>) {
        self.store_select_content_type(action, cx);
    }

    /// React: the bot subcategory nav (only shown while `bot` is active).
    fn store_select_category(&mut self, category: &str, cx: &mut Context<Self>) {
        {
            let Some(state) = self.store.as_mut() else { return };
            if state.category == category {
                return;
            }
            state.category = category.to_owned();
            state.scroll.set_offset(gpui::point(px(0.0), px(0.0)));
        }
        self.load_store_apps(cx);
    }

    fn store_open_search(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(state) = self.store.as_mut() {
            state.search_expanded = true;
            let input = state.search.clone();
            input.read(cx).focus(window);
            cx.notify();
        }
    }

    fn store_close_search(&mut self, cx: &mut Context<Self>) {
        let Some(state) = self.store.as_mut() else { return };
        if state.search_closing {
            return;
        }
        state.search_closing = true;
        let had_query = !state.query.is_empty();
        state.query.clear();
        state.search.update(cx, |input, cx| input.clear(cx));
        cx.notify();
        if had_query {
            self.load_store_apps(cx);
        }
        cx.spawn(async move |this, cx| {
            cx.background_executor()
                .timer(std::time::Duration::from_millis(260))
                .await;
            let _ = this.update(cx, |this, cx| {
                if let Some(state) = this.store.as_mut() {
                    state.search_expanded = false;
                    state.search_closing = false;
                    cx.notify();
                }
            });
        })
        .detach();
    }

    fn store_submit_search(&mut self, cx: &mut Context<Self>) {
        {
            let Some(state) = self.store.as_mut() else { return };
            let text = state.search.read(cx).text().trim().to_owned();
            state.query = text;
            state.scroll.set_offset(gpui::point(px(0.0), px(0.0)));
        }
        self.load_store_apps(cx);
    }

    /// Opens the Jubbio Developers server when the user is a member; otherwise the guild-preview
    /// modal (React `DevServerCard.handleClick`).
    fn store_open_dev_server(&mut self, cx: &mut Context<Self>) {
        if let Some(position) = self
            .data()
            .and_then(|data| data.guilds.iter().position(|g| g.id == DEV_SERVER_ID))
        {
            self.select_by_user(Some(position), cx);
            return;
        }
        let Some(session) = self.data().map(|data| data.session.clone()) else { return };
        let Some(store) = self.store.as_mut() else { return };
        if store.dev_server_request.is_some() {
            return;
        }
        let generation = self.realtime.generation;
        let work = cx.background_spawn(async move {
            let api = crate::app_api::AppApi::for_session(session, 0)?;
            fetch_store_developer(&api)
        });
        store.dev_server_request = Some(cx.spawn(async move |this, cx| {
            let result = work.await;
            let _ = this.update(cx, |this, cx| {
                let Some(store) = this.store.as_mut() else { return };
                store.dev_server_request = None;
                if this.realtime.generation != generation || this.store_detail.is_some() {
                    cx.notify();
                    return;
                }
                match result {
                    Ok(guild) => {
                        if let Some(position) = this.data().and_then(|data| data.guilds.iter().position(|entry| entry.id == guild.id)) {
                            this.select_by_user(Some(position), cx);
                        } else {
                            this.open_guild_preview(guild, cx);
                        }
                    }
                    Err(error) if error.status.is_none() => {
                        this.toast(crate::auth::ToastKind::Error, crate::i18n::tr("common.error"), &error.to_string(), cx);
                    }
                    Err(_) => {} // HTTP feedback is already shown by the gateway client.
                }
                cx.notify();
            });
        }));
        cx.notify();
    }

    // ---- rendering ----

    /// The whole store page content region (fills the full-width body right of the rail).
    pub fn store_page(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        if let Some(state) = self.store.as_ref() {
            crate::scroll_cull::page::begin(&state.scroll, "store");
        }
        // Infinite scroll: if the grid is near its bottom and more pages remain, fetch the next.
        let near_bottom = self
            .store
            .as_ref()
            .map(|state| {
                let m = ScrollMetrics::from_div(&state.scroll);
                m.content > 0.0 && m.scrolled + m.viewport >= m.content - LOAD_MORE_THRESHOLD
            })
            .unwrap_or(false);
        if near_bottom {
            self.load_more_store(cx);
        }

        let content_type = self
            .store
            .as_ref()
            .map(|s| s.content_type.clone())
            .unwrap_or_else(|| "all".to_owned());
        let category = self
            .store
            .as_ref()
            .map(|s| s.category.clone())
            .unwrap_or_else(|| "all".to_owned());
        let query = self.store.as_ref().map(|s| s.query.clone()).unwrap_or_default();
        let (loading, failed, apps) = match self.store.as_ref().map(|state| &state.apps) {
            Some(Fetch::Loading) => (true, None, Vec::new()),
            Some(Fetch::Failed(error)) => (false, Some(error.clone()), Vec::new()),
            Some(Fetch::Ready(apps)) => (false, None, apps.clone()),
            None => (true, None, Vec::new()),
        };
        let loading_more = self.store.as_ref().map(|state| state.loading_more).unwrap_or(false);
        let has_more = self.store.as_ref().and_then(|s| s.next_cursor.clone()).is_some();

        // React `isSearching`: any content-type filter, bot subcategory, or a search query.
        let is_searching = !query.trim().is_empty() || category != "all" || content_type != "all";

        let width = crate::discover::content_column_width(f32::from(window.viewport_size().width), self.nav_vertical());
        let hero = self.store_hero(&content_type, width, window, cx);

        // React: a bot subcategory nav appears below the hero only while `bot` is active.
        let bot_nav = (content_type == "bot").then(|| self.store_bot_categories(&category, cx));

        // React renders the GUI-only sections ABOVE the applications block:
        //   StoreBuiltinApps when content type is `all` or `gui`
        //   StoreThemes     when content type is `theme`, or (`all` and no bot category)
        let needle = query.trim().to_lowercase();
        let official_apps: Vec<PublicApplication> = self.store.as_ref()
            .map(|state| state.official_apps.iter()
                .filter(|app| format!("{} {}", app.name, app.description).to_lowercase().contains(&needle))
                .cloned().collect())
            .unwrap_or_default();
        let show_builtins = (content_type == "all" || content_type == "gui") && !official_apps.is_empty();
        let show_themes = content_type == "theme" || (content_type == "all" && category == "all");
        let builtins = show_builtins.then(|| self.store_builtin_apps(&official_apps, width, cx));
        let themes = show_themes.then(|| self.store_themes_section(cx));

        // The applications block (React: loading / error / search-results / empty / home). The
        // theme tab shows no applications block (only the themes section above).
        let apps_block: Option<AnyElement> = if content_type == "theme" {
            None
        } else if loading {
            Some(Self::store_skeleton_pulse(
                div()
                    .w_full()
                    .flex()
                    .flex_col()
                    .gap(px(GRID_GAP))
                    .child(Self::store_skeleton_row(COLUMNS))
                    .child(Self::store_skeleton_row(COLUMNS))
                    .child(Self::store_skeleton_row(COLUMNS)),
                "store-skeleton-pulse",
            ))
        } else if let Some(message) = failed {
            Some(self.store_error(message, cx))
        } else if is_searching {
            if apps.is_empty() {
                Some(self.store_empty())
            } else {
                let heading = if !query.trim().is_empty() {
                    crate::i18n::format("store.resultsFor", &[("query", query.trim())])
                } else if content_type != "all" {
                    tr(&format!("store.types.{content_type}"))
                } else {
                    CATEGORIES
                        .iter()
                        .find(|(key, _, _)| *key == category)
                        .map(|(_, label, _)| tr(label))
                        .unwrap_or_else(|| tr("store.categories.all"))
                };
                Some(self.store_results_section(heading, None, &apps, COLUMNS, true, loading_more, has_more, window, cx))
            }
        } else if apps.is_empty() {
            // Only show the empty-state when there is nothing else on the page either.
            (!show_builtins && !show_themes).then(|| self.store_empty())
        } else {
            Some(self.store_home(&apps, loading_more, has_more, window, cx))
        };

        let body: AnyElement = div()
            .w_full()
            .flex()
            .flex_col()
            .gap(px(24.0))
            .children(builtins)
            .children(themes)
            .children(apps_block)
            .into_any_element();

        // React reserves pb-28 for the floating user panel, pb-52 while in voice.
        let bottom_pad = if self.voice.status == crate::voice::VoiceStatus::Idle {
            112.0
        } else {
            208.0
        };
        let scroll = self
            .store
            .as_ref()
            .map(|state| state.scroll.clone())
            .unwrap_or_default();
        let column = div()
            .id("store-scroll")
            .size_full()
            .overflow_y_scroll()
            .track_scroll(&scroll)
            .pb(px(bottom_pad))
            .bg(alpha(Theme::surface_raised(), 0.7))
            .flex()
            .flex_col()
            // No `items_center`: the column stretches its children, so the content block gets the full width
            // (a centred child shrink-wrapped to its content and squeezed every card to its minimum).
            .child(hero)
            .child(
                div().w_full().flex().justify_center().child(
                    store_content_column(width)
                        .py(px(24.0))
                        .flex()
                        .flex_col()
                        .gap(px(24.0))
                        .children(bot_nav)
                        .child(body),
                ),
            );

        div()
            .flex_1()
            .min_w_0()
            .h_full()
            .relative()
            .bg(alpha(Theme::surface_raised(), 0.95))
            .child(column)
            .child(crate::ui::scrollbar::div_scrollbar("store-scrollbar", &scroll))
            .child(self.floating_user_panel(cx))
            .into_any_element()
    }

    /// The hero band: the content-type filter bar on top, then the big title + subtitle on the left
    /// with the dev-server card on the right. React wraps this in `bg-black/40`.
    fn store_hero(&mut self, content_type: &str, width: f32, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let filter_bar = self.store_filter_bar(content_type, window, cx);
        let stacked = width < 768.0;

        let title = div()
            .flex()
            .flex_col()
            .gap(px(12.0))
            .when(!stacked, |title| title.flex_1().min_w_0())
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
                            .child(s(tr("store.heroTitle")))
                            .child(
                                div()
                                    .text_color(Theme::accent_primary())
                                    .child(s(tr("store.heroTitleHighlight"))),
                            ),
                    ),
            )
            .child(
                div()
                    .max_w(px(512.0))
                    .text_size(px(18.0))
                    .text_color(Theme::text_muted())
                    .child(s(tr(
                        "store.heroSubtitle",
                    ))),
            );

        let dev_card = self.store_dev_card(stacked, cx);

        let hero_row = store_content_column(width)
            .pt(px(16.0))
            .flex()
            .when(stacked, |row| row.flex_col().gap(px(24.0)))
            .when(!stacked, |row| row.items_center().justify_between().gap(px(48.0)))
            .child(title)
            .child(dev_card);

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
            .child(store_content_column(width).child(filter_bar))
            .child(hero_row)
            .into_any_element()
    }

    /// The store filter bar (shared `ui::filter_bar`): the CONTENT_TYPES tabs (React `CONTENT_TYPES`
    /// = all / bot / gui / theme), plus the icon→expanding search. Overflow uses the discover "Daha
    /// fazla" dropdown instead of a horizontal scroll, so the sliding pill always tracks a visible
    /// tab.
    fn store_filter_bar(&mut self, content_type: &str, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        use crate::ui::filter_bar::{FilterBar, FilterCategory, FilterSearch, Overflow};

        let tabs: Vec<FilterCategory> = CONTENT_TYPES
            .iter()
            .filter(|(key, _, _)| *key != "all")
            .map(|(key, label_key, icon_path)| {
                let key = (*key).to_owned();
                let click_key = key.clone();
                FilterCategory {
                    key: SharedString::from(key.clone()),
                    label: SharedString::from(tr(label_key)),
                    icon: Some(*icon_path),
                    count: None,
                    active: content_type == key,
                    on_click: Box::new(
                        cx.listener(move |this, _, _, cx| this.store_select_content_type(&click_key, cx)),
                    ),
                }
            })
            .collect();

        let all_active = content_type == "all";
        let search_input = self.store.as_ref().map(|state| state.search.clone());
        let search_expanded = self.store.as_ref().map(|s| s.search_expanded).unwrap_or(false);
        let search_closing = self.store.as_ref().map(|s| s.search_closing).unwrap_or(false);
        let bar_width = self.store.as_ref().map(|s| s.cat_bar_width).unwrap_or(0.0);

        let view = cx.entity();
        // The "Daha fazla" trigger for tabs that do not fit, same element as discover's bar.
        let more = move |overflow: &[FilterCategory]| -> Option<AnyElement> {
            if overflow.is_empty() {
                return None;
            }
            let selected = overflow.iter().any(|cat| cat.active);
            let entries: Vec<crate::ui::MenuEntry> = overflow
                .iter()
                .map(|cat| crate::ui::MenuEntry::item(cat.key.to_string(), cat.label.to_string()))
                .collect();
            Some(
                div()
                    .id("store-tab-more")
                    .flex_none()
                    .flex()
                    .items_center()
                    .gap(px(4.0))
                    .h(px(40.0))
                    .px(px(12.0))
                    .rounded(px(12.0))
                    .cursor_pointer()
                    .when(selected, |b| b.bg(alpha(Theme::surface_inset(), 0.6)))
                    .when(!selected, |b| {
                        b.hover(|style| style.bg(alpha(Theme::surface_inset(), 0.3)))
                    })
                    .child(
                        div()
                            .text_size(px(14.0))
                            .font(crate::theme::inter(FontWeight::MEDIUM))
                            .text_color(if selected {
                                Theme::text_primary()
                            } else {
                                Theme::text_tertiary()
                            })
                            .child(tr("discover.categoriesMore")),
                    )
                    .child(icon("icons/lucide-chevron-down.svg", 16.0, Theme::text_tertiary()))
                    .child(crate::ui::anchor::probe("store-tab-more"))
                    .on_click(
                        move |event: &gpui::ClickEvent, window: &mut Window, cx: &mut gpui::App| {
                            let at = match crate::ui::anchor::bounds("store-tab-more") {
                                Some(b) => gpui::point(
                                    b.left() + b.size.width / 2.0 - px(crate::ui::Menu::WIDTH / 2.0),
                                    b.bottom() + px(4.0),
                                ),
                                None => event.position(),
                            };
                            let entries = entries.clone();
                            view.update(cx, |this, cx| {
                                this.show_menu(
                                    crate::menus::Owner::StoreCategory,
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
        FilterBar {
            id_prefix: "store",
            all_label: SharedString::from(tr("store.types.all")),
            all_active,
            on_all: Box::new(cx.listener(|this, _, _, cx| this.store_select_content_type("all", cx))),
            categories: tabs,
            overflow: Overflow::Dropdown {
                region_w: bar_width,
                measure: Box::new(move |w, cx| {
                    measure_view.update(cx, |this, cx| {
                        if let Some(state) = this.store.as_mut() {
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
                on_open: Box::new(cx.listener(|this, _, window, cx| this.store_open_search(window, cx))),
                on_close: Box::new(cx.listener(|this, _, _, cx| this.store_close_search(cx))),
            },
        }
        .render(window)
    }

    /// The bot subcategory nav (React: shown under the hero only while `bot` is the content type).
    /// A horizontal row of pill buttons, the active one filled.
    fn store_bot_categories(&mut self, active_category: &str, cx: &mut Context<Self>) -> AnyElement {
        let mut nav = div()
            .w_full()
            .flex()
            .items_center()
            .gap(px(4.0))
            .overflow_x_hidden()
            .pb(px(12.0))
            .border_b_1()
            .border_color(Theme::border_default());
        for (key, label_key, icon_path) in CATEGORIES {
            let key = (*key).to_owned();
            let is_active = active_category == key;
            let click_key = key.clone();
            nav = nav.child(
                div()
                    .id(SharedString::from(format!("store-cat-{key}")))
                    .flex_none()
                    .flex()
                    .items_center()
                    .gap(px(8.0))
                    .rounded(px(8.0))
                    .px(px(12.0))
                    .py(px(10.0))
                    .cursor_pointer()
                    .text_size(px(14.0))
                    .font(crate::theme::inter(FontWeight::MEDIUM))
                    .when(is_active, |b| {
                        b.bg(Theme::surface_overlay()).text_color(Theme::text_primary())
                    })
                    .when(!is_active, |b| {
                        b.text_color(Theme::text_muted()).hover(|style| {
                            style
                                .bg(alpha(Theme::surface_overlay(), 0.6))
                                .text_color(Theme::text_primary())
                        })
                    })
                    .child(icon(
                        icon_path,
                        16.0,
                        if is_active {
                            Theme::text_primary()
                        } else {
                            Theme::text_muted()
                        },
                    ))
                    .child(s(tr(label_key)))
                    .on_click(cx.listener(move |this, _, _, cx| this.store_select_category(&click_key, cx))),
            );
        }
        nav.into_any_element()
    }

    /// The "Jubbio Developers" dev-server card (React `DevServerCard`).
    fn store_dev_card(&mut self, stacked: bool, cx: &mut Context<Self>) -> AnyElement {
        let loading = self.store.as_ref().is_some_and(|store| store.dev_server_request.is_some());
        div()
            .flex()
            .flex_col()
            .gap(px(10.0))
            .flex_none()
            .child(
                div()
                    .id("store-dev-card")
                    .flex()
                    .items_center()
                    .gap(px(12.0))
                    .pl(px(10.0))
                    .pr(px(16.0))
                    .py(px(8.0))
                    .when(!stacked, |card| card.min_w(px(280.0)))
                    .relative()
                    .rounded(px(8.0))
                    .cursor_pointer()
                    .when(loading, |card| card.opacity(0.65))
                    .bg(alpha(Theme::surface_overlay(), 0.5))
                    .hover(|style| style.bg(alpha(Theme::surface_overlay(), 0.7)))
                    .child(crate::ui::raised_fill(8.0))
                    .child(
                        div()
                            .flex_none()
                            .size(px(40.0))
                            .flex()
                            .items_center()
                            .justify_center()
                            .rounded(px(12.0))
                            .bg(alpha(Theme::accent_primary(), 0.15))
                            // React uses `solar:code-bold-duotone`; no code glyph is bundled, so
                            // the widget (app) duotone stands in for "build a bot & app".
                            .child(icon(
                                "icons/solar-widget-bold-duotone.svg",
                                20.0,
                                Theme::accent_primary_text(),
                            )),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .flex_col()
                            .items_start()
                            .child(
                                div()
                                    .w_full()
                                    .truncate()
                                    .text_size(px(14.0))
                                    .line_height(px(18.0))
                                    .font(crate::theme::inter(FontWeight::SEMIBOLD))
                                    .text_color(Theme::text_primary())
                                    .child(s(tr("store.devCardTitle"))),
                            )
                            .child(
                                div()
                                    .text_size(px(12.0))
                                    .line_height(px(16.0))
                                    .text_color(Theme::text_muted())
                                    .child(s(tr(
                                        "store.devCardSubtitle",
                                    ))),
                            ),
                    )
                    .child(crate::ui::raised_edge(8.0))
                    .on_click(cx.listener(|this, _, _, cx| this.store_open_dev_server(cx))),
            )
            .into_any_element()
    }

    /// The rich home layout (React, when not searching): hero featured card, a featured carousel,
    /// top charts, staff picks, newly added, and all apps.
    fn store_home(
        &mut self,
        apps: &[PublicApplication],
        loading_more: bool,
        has_more: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let mut column = div().w_full().flex().flex_col().gap(px(32.0));

        // React derived slices.
        let hero_app = apps.first().cloned();
        let featured: Vec<PublicApplication> = apps.iter().skip(1).take(4).cloned().collect();
        let top: Vec<PublicApplication> = apps.iter().take(10).cloned().collect();
        let staff: Vec<PublicApplication> = apps.iter().skip(2).take(3).cloned().collect();
        let new_apps: Vec<PublicApplication> = apps.iter().rev().take(4).cloned().collect();

        // Hero featured card (React `HeroCard`, app of the week).
        if let Some(hero) = hero_app {
            column = column.child({
            let block = crate::scroll_cull::page::cull(window, cx, "store-home-hero");
            let compact = f32::from(window.viewport_size().width) < 640.0;
            let body = block.visible.then(|| self.store_hero_card(&hero, compact, cx));
            block.wrap(body)
        });
        }

        // Featured carousel (React `CarouselSection` of `FeaturedCard`).
        if !featured.is_empty() {
            column = column.child({
            let block = crate::scroll_cull::page::cull(window, cx, "store-home-featured");
            let body = block.visible.then(|| self.store_carousel_section(
                    tr("store.featured"),
                    "icons/solar-medal-ribbons-star-bold-duotone.svg",
                    Theme::accent_primary_text(),
                    &featured,
                    cx,
                ));
            block.wrap(body)
        });
        }

        // Top charts (React `TopChartsSection`, two ranked columns).
        if top.len() >= 5 {
            column = column.child({
            let block = crate::scroll_cull::page::cull(window, cx, "store-home-top");
            let body = block.visible.then(|| self.store_top_charts(&top, cx));
            block.wrap(body)
        });
        }

        // Staff picks (React `StaffPicksSection`, 3 pink-tinted cards).
        if staff.len() >= 3 {
            column = column.child({
            let block = crate::scroll_cull::page::cull(window, cx, "store-home-staff");
            let body = block.visible.then(|| self.store_staff_picks(&staff, cx));
            block.wrap(body)
        });
        }

        // Newly added (React `newApps`, a 4-wide grid).
        if !new_apps.is_empty() {
            column = column.child(self.store_results_section(
                tr("store.newlyAdded"),
                Some(("icons/solar-clock-circle-bold-duotone.svg", Theme::status_info())),
                &new_apps,
                4,
                false,
                false,
                false,
                window,
                cx,
            ));
        }

        // All apps (React `allApps`, the full grid with load-more).
        column = column.child(self.store_results_section(
            tr("store.allApps"),
            Some(("icons/solar-widget-bold-duotone.svg", Theme::text_tertiary())),
            apps,
            COLUMNS,
            false,
            loading_more,
            has_more,
            window,
            cx,
        ));

        column.into_any_element()
    }

    /// A titled grid section (React `allApps` / `newApps` / search results). `title_icon` draws a
    /// leading icon; `no_header` omits the heading. The grid is flex rows (vendored GPUI's Taffy
    /// grid does not lay cards out), padded to `columns`. A load-more footer is added when asked.
    #[allow(clippy::too_many_arguments)]
    fn store_results_section(
        &mut self,
        title: String,
        title_icon: Option<(&'static str, gpui::Rgba)>,
        apps: &[PublicApplication],
        columns: usize,
        no_header: bool,
        loading_more: bool,
        has_more: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let title_for_key = title.clone();
        let mut section = div().w_full().flex().flex_col().gap(px(GRID_GAP));

        if !no_header {
            let mut header = div().mb(px(4.0)).flex().items_center().gap(px(8.0));
            if let Some((path, color)) = title_icon {
                header = header.child(icon(path, 16.0, color));
            }
            header = header.child(
                div()
                    .text_size(px(16.0))
                    .font(crate::theme::inter(FontWeight::SEMIBOLD))
                    .text_color(Theme::text_secondary())
                    .child(s(title)),
            );
            section = section.child(header);
        }

        // Only the rows near the viewport are built (see `scroll_cull`); the others are spacers of their last height.
        let key = format!("store-{title_key}", title_key = title_for_key);
        for (index, chunk) in apps.chunks(columns).enumerate() {
            let block = crate::scroll_cull::page::cull(window, cx, &format!("{key}-row-{index}"));
            let body = block.visible.then(|| {
                let mut row = div().w_full().flex().gap(px(GRID_GAP));
                for app in chunk {
                    row = row.child(div().flex_1().min_w_0().child(self.store_card(app, cx)));
                }
                for _ in chunk.len()..columns {
                    row = row.child(div().flex_1().min_w_0());
                }
                row.into_any_element()
            });
            section = section.child(block.wrap(body));
        }

        let footer: Option<AnyElement> = if loading_more {
            // Match the grid with a full skeleton row instead of a spinner while the next page loads.
            Some(Self::store_skeleton_pulse(
                div()
                    .w_full()
                    .mt(px(8.0))
                    .child(Self::store_skeleton_row(columns)),
                "store-more-skeleton-pulse",
            ))
        } else if has_more {
            Some(
                div().w_full().mt(px(8.0)).flex().items_center().justify_center().child(
                    div()
                        .id("store-load-more")
                        .min_w(px(150.0))
                        .h(px(40.0))
                        .px(px(20.0))
                        .flex()
                        .items_center()
                        .justify_center()
                        .gap(px(8.0))
                        .relative()
                        .rounded_full()
                        .cursor_pointer()
                        // Web: an outline `Button` under `.dev-ui` (raised gradient + edge, `rounded-full`).
                        .bg(crate::ui::raised_active_bg())
                        .hover(|style| style.bg(crate::ui::raised_hover_bg()))
                        .child(
                            div()
                                .text_size(px(13.0))
                                .font(crate::theme::inter(FontWeight::MEDIUM))
                                .text_color(Theme::text_secondary())
                                .child(s(tr("store.loadMore"))),
                        )
                        .child(crate::ui::raised_edge(20.0).active())
                        .on_click(cx.listener(|this, _, _, cx| this.load_more_store(cx))),
                )
                .into_any_element(),
            )
        } else {
            None
        };

        section.children(footer).into_any_element()
    }

    /// React HeroCard uses the same breakpoint for the banner, avatar, title and install action.
    fn store_hero_card(&mut self, app: &PublicApplication, compact: bool, cx: &mut Context<Self>) -> AnyElement {
        let radius = px(24.0);
        let avatar_size = if compact { 64.0 } else { 80.0 };
        let title_size = if compact { 20.0 } else { 24.0 };
        let name = app_name(app);
        let bio = app_bio(app);
        let avatar_url = app_avatar_url(app);
        let banner_url = app_banner_url(app);
        let app_id = app.id.clone();
        let banner_image = banner_url.as_deref().and_then(|url| {
            self.images
                .get_cover(url, 1152, 260, cx)
                .map(|rendered| (url.to_owned(), rendered))
        });
        let avatar = if let Some(url) = avatar_url.as_deref().filter(|url| !url.is_empty()) {
            self.avatar_shaped(Some(url), &name, avatar_size, 16.0, Some(16.0), cx)
        } else {
            let glyph = if app.gui_enabled == Some(true) {
                "icons/solar-widget-bold-duotone.svg"
            } else {
                "icons/solar-bot-bold-duotone.svg"
            };
            div().size_full().rounded(px(16.0)).bg(Theme::surface_inset())
                .flex().items_center().justify_center()
                .child(icon(glyph, 32.0, Theme::text_secondary()))
                .into_any_element()
        };
        let count_text = server_count_label(app.guild_count);
        let add = (!compact).then(|| {
            let id = app_id.clone();
            let gui = app.gui_enabled == Some(true);
            jubbio_ui::focus::tabbable(crate::ui::Button::frame("bot-install"))
                .debug_selector(|| "store-hero-add".into())
                .flex_none()
                .h(px(44.0))
                .px(px(16.0))
                .gap(px(12.0))
                .rounded(px(12.0))
                .cursor_pointer()
                .bg(Theme::accent_primary())
                .hover(|style| style.bg(alpha(Theme::accent_primary(), 0.9)))
                .text_color(Theme::text_on_accent())
                .text_size(px(14.0))
                .font(crate::theme::inter(FontWeight::SEMIBOLD))
                .child(icon("icons/lucide-plus.svg", 20.0, Theme::text_on_accent()))
                .child(s(tr("store.add")))
                .on_click(cx.listener(move |this, _, window, cx| {
                    cx.stop_propagation();
                    if gui {
                        this.open_store_detail(id.clone(), cx);
                    } else {
                        this.bot_install_menu(id.clone(), None, window, cx);
                    }
                }))
        });

        div()
            .id(SharedString::from(format!("store-hero-{}", app.id)))
            .relative()
            .w_full()
            .h(px(if compact { 220.0 } else { 260.0 }))
            .rounded(radius)
            .overflow_hidden()
            .cursor_pointer()
            // Base accent gradient (React `from-accent-primary/30 via-surface-overlay to-surface-raised`).
            .bg(gpui::linear_gradient(
                135.0,
                gpui::linear_color_stop(alpha(Theme::accent_primary(), 0.3), 0.0),
                gpui::linear_color_stop(Theme::surface_raised(), 1.0),
            ))
            // Banner image at 50% opacity. Fill (not Cover) so the corner radius lands on the
            // visible box — see the discover banner note on vendored GPUI's Cover+radius behavior.
            .children(banner_image.map(|(url, rendered)| {
                crate::media::picture(rendered, format!("store-hero-banner-{url}"))
                    .absolute()
                    .inset_0()
                    .size_full()
                    .object_fit(gpui::ObjectFit::Fill)
                    .rounded_tl(radius)
                    .rounded_tr(radius)
                    .rounded_bl(radius)
                    .rounded_br(radius)
                    .opacity(0.5)
            }))
            // Dark bottom-up gradient scrim (React `from-black/95 via-black/50 to-transparent`).
            .child(div().absolute().inset_0().rounded(radius).bg(gpui::linear_gradient(
                0.0,
                gpui::linear_color_stop(alpha(crate::theme::tw::black(), 0.95), 0.0),
                gpui::linear_color_stop(alpha(crate::theme::tw::black(), 0.0), 1.0),
            )))
            // App-of-the-week badge (top-left).
            .child(
                div()
                    .absolute()
                    .top(px(16.0))
                    .left(px(16.0))
                    .flex()
                    .items_center()
                    .gap(px(6.0))
                    .px(px(12.0))
                    .py(px(6.0))
                    .rounded_full()
                    .bg(Theme::accent_primary())
                    .child(icon(
                        "icons/solar-crown-bold-duotone.svg",
                        14.0,
                        Theme::text_on_accent(),
                    ))
                    .child(
                        div()
                            .text_size(px(12.0))
                            .font(crate::theme::inter(FontWeight::BOLD))
                            .text_color(Theme::text_on_accent())
                            .line_height(px(16.0))
                            .child(s(tr("store.appOfTheWeek").to_uppercase())),
                    ),
            )
            // Bottom content.
            .child(
                div()
                    .absolute()
                    .bottom_0()
                    .left_0()
                    .right_0()
                    .p(px(20.0))
                    .flex()
                    .items_end()
                    .gap(px(16.0))
                    .child(
                        div()
                            .relative()
                            .flex_none()
                            .size(px(avatar_size))
                            .child(avatar)
                            .child(div().absolute().inset(px(-2.0)).rounded(px(18.0))
                                .border(px(2.0)).border_color(Theme::border_default())),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .flex_col()
                            .gap(px(4.0))
                            .child(
                                store_name_row_sized(app, "hero", div()
                                    .text_size(px(title_size))
                                    .line_height(px(title_size + 8.0))
                                    .font(crate::theme::inter(FontWeight::BOLD))
                                    .text_color(Theme::text_primary())
                                    .child(s(name)), title_size),
                            )
                            .children((!bio.is_empty()).then(|| {
                                div()
                                    .w_full()
                                    .min_w_0()
                                    .whitespace_normal()
                                    .line_clamp(2)
                                    .text_size(px(14.0))
                                    .line_height(px(20.0))
                                    .text_color(alpha(Theme::text_primary(), 0.7))
                                    .child(s(bio))
                            }))
                            .child(
                                div()
                                    .mt(px(4.0))
                                    .flex()
                                    .items_center()
                                    .gap(px(4.0))
                                    .text_size(px(14.0))
                                    .line_height(px(20.0))
                                    .text_color(alpha(Theme::text_primary(), 0.6))
                                    .child(icon(
                                        "icons/solar-users-group-rounded-bold-duotone.svg",
                                        16.0,
                                        alpha(Theme::text_primary(), 0.6),
                                    ))
                                    .child(s(count_text)),
                            ),
                    )
                    .children(add),
            )
            .on_click(cx.listener(move |this, _, _, cx| {
                this.open_store_detail(app_id.clone(), cx);
            }))
            .into_any_element()
    }

    /// A horizontal carousel section (React `CarouselSection` of `FeaturedCard`): a titled header
    /// with a "view all" link and a horizontally scrolling row of 360px featured cards.
    fn store_carousel_section(
        &mut self,
        title: String,
        icon_path: &'static str,
        icon_color: gpui::Rgba,
        apps: &[PublicApplication],
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let header = div()
            .w_full()
            .flex()
            .items_center()
            .justify_between()
            .mb(px(12.0))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.0))
                    .child(icon(icon_path, 16.0, icon_color))
                    .child(
                        div()
                            .text_size(px(16.0))
                            .font(crate::theme::inter(FontWeight::SEMIBOLD))
                            .text_color(Theme::text_secondary())
                            .child(s(title)),
                    ),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(2.0))
                    .text_size(px(12.0))
                    .font(crate::theme::inter(FontWeight::MEDIUM))
                    .text_color(Theme::accent_primary_text())
                    .child(s(tr("store.viewAll")))
                    .child(icon(
                        "icons/lucide-chevron-right.svg",
                        12.0,
                        Theme::accent_primary_text(),
                    )),
            );

        const CARD_W: f32 = 360.0;
        const CARD_GAP: f32 = 12.0;
        let count = apps.len() as f32;
        let content_w = (count * CARD_W + (count - 1.0).max(0.0) * CARD_GAP).max(0.0);

        let offset = self.store.as_ref().map(|s| s.featured_offset).unwrap_or(0.0);
        let viewport = self.store.as_ref().map(|s| s.featured_viewport).unwrap_or(0.0);
        let max_offset = (content_w - viewport).max(0.0);
        let dragging = self.store.as_ref().map(|s| s.featured_drag.is_some()).unwrap_or(false);
        let offset = offset.clamp(0.0, max_offset);

        // The inner strip holds the cards and is shifted left by the current offset.
        let mut strip = div().flex().gap(px(CARD_GAP)).ml(px(-offset));
        for (index, app) in apps.iter().enumerate() {
            strip = strip.child(self.store_featured_card(app, index, cx));
        }

        // A zero-height canvas measures the viewport width into state (discover filter-bar
        // pattern), so the wheel/drag can clamp against the real visible width next frame. The
        // canvas prepaint gives only `&mut App`, so capture the view entity and update it.
        let entity = cx.entity();
        let measure = gpui::canvas(
            move |bounds, _window, cx: &mut gpui::App| {
                let width = f32::from(bounds.size.width);
                entity.update(cx, |this: &mut Self, _| {
                    if let Some(state) = this.store.as_mut() {
                        state.featured_viewport = width;
                    }
                });
            },
            |_, _, _, _| {},
        )
        .absolute()
        .size_full();

        // The clipping viewport. NO `occlude()`: that would swallow the wheel so the page could
        // The carousel is a plain `overflow_hidden` clip (NOT `overflow_scroll`) and has NO
        // scroll-wheel handler at all, so the mouse wheel is never intercepted here: it bubbles
        // straight to the store page's vertical scroll. The carousel is
        // slid ONLY by click-and-drag (the mouse handlers below), never by the wheel.
        let viewport_el = div()
            .id("store-featured-row")
            .relative()
            .w_full()
            .overflow_hidden()
            .pb(px(8.0))
            .child(measure)
            .on_mouse_down(
                gpui::MouseButton::Left,
                cx.listener(|this, event: &gpui::MouseDownEvent, _window, cx| {
                    if let Some(state) = this.store.as_mut() {
                        state.featured_drag = Some((f32::from(event.position.x), state.featured_offset));
                        cx.notify();
                    }
                }),
            )
            .on_mouse_move(cx.listener(move |this, event: &gpui::MouseMoveEvent, _window, cx| {
                let Some(state) = this.store.as_mut() else { return };
                let Some((start_x, start_offset)) = state.featured_drag else {
                    return;
                };
                if !event.dragging() {
                    state.featured_drag = None;
                    cx.notify();
                    return;
                }
                let dx = f32::from(event.position.x) - start_x;
                let max = (content_w - state.featured_viewport).max(0.0);
                // Dragging right (positive dx) reveals earlier cards → offset decreases.
                state.featured_offset = (start_offset - dx).clamp(0.0, max);
                cx.stop_propagation();
                cx.notify();
            }))
            .on_mouse_up(
                gpui::MouseButton::Left,
                cx.listener(|this, _event: &gpui::MouseUpEvent, _window, cx| {
                    if let Some(state) = this.store.as_mut() {
                        if state.featured_drag.take().is_some() {
                            cx.notify();
                        }
                    }
                }),
            )
            .when(dragging, |b| b.cursor(gpui::CursorStyle::ClosedHand))
            .child(strip);

        div()
            .w_full()
            .flex()
            .flex_col()
            .child(header)
            .child(viewport_el)
            .into_any_element()
    }

    /// A featured carousel card (React `FeaturedCard`): a 360x180 banner card with a rotating badge
    /// (editor's choice / popular / new), the app avatar + name + bio + server count, and a round
    /// add button.
    fn store_featured_card(&mut self, app: &PublicApplication, index: usize, cx: &mut Context<Self>) -> AnyElement {
        let name = app_name(app);
        let bio = app_bio(app);
        let avatar_url = app_avatar_url(app);
        let banner_url = app_banner_url(app);
        let app_id = app.id.clone();
        let banner_image = banner_url.as_deref().and_then(|url| {
            self.images
                .get_cover(url, 360, 180, cx)
                .map(|rendered| (url.to_owned(), rendered))
        });
        let avatar = self.avatar_shaped(avatar_url.as_deref(), &name, 48.0, 12.0, Some(12.0), cx);

        // React `badges` (rotated by index): label key + icon + bg/fg colors.
        let (badge_label, badge_icon, badge_bg, badge_fg): (String, &'static str, gpui::Rgba, gpui::Rgba) =
            match index % 3 {
                0 => (
                    tr("store.badges.editorsChoice"),
                    "icons/solar-medal-ribbons-star-bold-duotone.svg",
                    Theme::accent_primary(),
                    Theme::text_on_accent(),
                ),
                1 => (
                    tr("store.badges.popular"),
                    "icons/solar-fire-bold-duotone.svg",
                    gpui::rgb(0xf97316), // orange-500
                    crate::theme::tw::white(),
                ),
                _ => (
                    tr("store.badges.new"),
                    "icons/solar-stars-bold-duotone.svg",
                    gpui::rgb(0x3b82f6), // blue-500
                    crate::theme::tw::white(),
                ),
            };

        div()
            .id(SharedString::from(format!("store-featured-{}", app.id)))
            .flex_none()
            .relative()
            .w(px(360.0))
            .h(px(180.0))
            .rounded(px(16.0))
            .overflow_hidden()
            .cursor_pointer()
            .bg(gpui::linear_gradient(
                135.0,
                gpui::linear_color_stop(Theme::surface_inset(), 0.0),
                gpui::linear_color_stop(Theme::surface_raised(), 1.0),
            ))
            .children(banner_image.map(|(url, rendered)| {
                // Fill (not Cover) + the image's OWN rounded corners on ALL FOUR corners (the card
                // is fully rounded). Vendored GPUI applies the radius to the img's paint box, which
                // equals the element box only under Fill; give each corner explicitly so the bottom
                // corners clip too, not just the top (same per-corner fix as the discover banner).
                crate::media::picture(rendered, format!("store-featured-banner-{url}"))
                    .absolute()
                    .inset_0()
                    .size_full()
                    .object_fit(gpui::ObjectFit::Fill)
                    .rounded_tl(px(16.0))
                    .rounded_tr(px(16.0))
                    .rounded_bl(px(16.0))
                    .rounded_br(px(16.0))
                    .opacity(0.6)
            }))
            .child(
                // Dark bottom-up scrim; round its corners too or it paints square bottom corners
                // over the rounded banner image.
                div().absolute().inset_0().rounded(px(16.0)).bg(gpui::linear_gradient(
                    0.0,
                    gpui::linear_color_stop(alpha(crate::theme::tw::black(), 0.9), 0.0),
                    gpui::linear_color_stop(alpha(crate::theme::tw::black(), 0.0), 1.0),
                )),
            )
            .child(
                div()
                    .absolute()
                    .top(px(12.0))
                    .left(px(12.0))
                    .flex()
                    .items_center()
                    .gap(px(4.0))
                    .px(px(8.0))
                    .py(px(4.0))
                    .rounded_full()
                    .bg(badge_bg)
                    .child(icon(badge_icon, 12.0, badge_fg))
                    .child(
                        div()
                            .text_size(px(10.0))
                            .font(crate::theme::inter(FontWeight::BOLD))
                            .text_color(badge_fg)
                            .child(s(badge_label)),
                    ),
            )
            .child(
                div()
                    .absolute()
                    .bottom_0()
                    .left_0()
                    .right_0()
                    .p(px(16.0))
                    .flex()
                    .items_end()
                    .gap(px(12.0))
                    .child(
                        div()
                            .rounded(px(12.0))
                            .border(px(2.0))
                            .border_color(Theme::border_default())
                            .child(avatar),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .flex_col()
                            .child(
                                store_name_row(app, "featured", div()
                                    .text_size(px(16.0))
                                    .font(crate::theme::inter(FontWeight::BOLD))
                                    .text_color(Theme::text_primary())
                                    .child(s(name))),
                            )
                            .children((!bio.is_empty()).then(|| {
                                // Single line + ellipsis. The DM-card approach (dm_cards.rs): clip
                                // the string by CHARACTER COUNT and append `…` ourselves, then
                                // render with explicit overflow_hidden + whitespace_nowrap +
                                // text_ellipsis on a definite-width (`w_full`) block — this vendored
                                // GPUI's `.truncate()` alone does not reliably ellipsize here.
                                let one_line = clip_ellipsis(&bio, 42);
                                div()
                                    .w_full()
                                    .overflow_hidden()
                                    .whitespace_nowrap()
                                    .text_ellipsis()
                                    .text_size(px(12.0))
                                    .line_height(px(16.0))
                                    .text_color(alpha(Theme::text_primary(), 0.7))
                                    .child(s(one_line))
                            }))
                            .child(
                                div()
                                    .mt(px(4.0))
                                    .flex()
                                    .items_center()
                                    .gap(px(4.0))
                                    .text_size(px(12.0))
                                    .line_height(px(14.0))
                                    .text_color(alpha(Theme::text_primary(), 0.6))
                                    .child(icon(
                                        "icons/solar-users-group-rounded-bold-duotone.svg",
                                        12.0,
                                        alpha(Theme::text_primary(), 0.6),
                                    ))
                                    .child(s(format_count(app.guild_count))),
                            ),
                    ),
            )
            .children(Self::store_install_shortcut(app, false, cx))
            .on_click(cx.listener(move |this, _, _, cx| {
                this.open_store_detail(app_id.clone(), cx);
            }))
            .into_any_element()
    }

    /// Top charts (React `TopChartsSection`): a header, then two ranked columns of compact list
    /// rows inside a bordered surface.
    fn store_top_charts(&mut self, apps: &[PublicApplication], cx: &mut Context<Self>) -> AnyElement {
        let header = div()
            .w_full()
            .flex()
            .items_center()
            .justify_between()
            .mb(px(12.0))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.0))
                    .child(icon(
                        "icons/solar-graph-up-bold-duotone.svg",
                        16.0,
                        Theme::accent_primary_text(),
                    ))
                    .child(
                        div()
                            .text_size(px(16.0))
                            .font(crate::theme::inter(FontWeight::SEMIBOLD))
                            .text_color(Theme::text_secondary())
                            .child(s(tr("store.topCharts"))),
                    ),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(2.0))
                    .text_size(px(12.0))
                    .font(crate::theme::inter(FontWeight::MEDIUM))
                    .text_color(Theme::accent_primary_text())
                    .child(s(tr("store.viewAll")))
                    .child(icon(
                        "icons/lucide-chevron-right.svg",
                        12.0,
                        Theme::accent_primary_text(),
                    )),
            );

        let mut left = div().flex_1().min_w_0().flex().flex_col().gap(px(2.0));
        let mut right = div().flex_1().min_w_0().flex().flex_col().gap(px(2.0));
        for (i, app) in apps.iter().enumerate() {
            let row = self.store_list_card(app, i + 1, cx);
            if i < 5 {
                left = left.child(row);
            } else {
                right = right.child(row);
            }
        }

        div()
            .w_full()
            .flex()
            .flex_col()
            .child(header)
            .child(
                div()
                    .w_full()
                    .relative()
                    .flex()
                    .gap(px(4.0))
                    .rounded(px(16.0))
                    .bg(alpha(Theme::surface_raised(), 0.5))
                    .p(px(8.0))
                    .child(crate::ui::raised_fill(16.0))
                    .child(left)
                    .child(right)
                    .child(crate::ui::raised_edge(16.0)),
            )
            .into_any_element()
    }

    /// A compact ranked list row (React `ListCard` with a rank): rank number, avatar, name, server
    /// count.
    fn store_install_shortcut(app: &PublicApplication, inline: bool, cx: &mut Context<Self>) -> Option<AnyElement> {
        if app.gui_enabled == Some(true) { return None; }
        let id = app.id.clone();
        Some(div().id("bot-install").size(px(32.)).rounded_full().flex_none()
            .when(!inline, |d| d.absolute().right(px(10.)).top(px(10.)))
            .bg(Theme::surface_overlay()).flex().items_center().justify_center()
            .cursor_pointer().hover(|d| d.bg(Theme::interactive_hover()))
            .child(icon("icons/solar-add-circle-bold-duotone.svg", 20., Theme::accent_primary_text()))
            .on_click(cx.listener(move |this, _, window, cx| {
                cx.stop_propagation();
                this.bot_install_menu(id.clone(), None, window, cx);
            })).into_any_element())
    }

    fn store_list_card(&mut self, app: &PublicApplication, rank: usize, cx: &mut Context<Self>) -> AnyElement {
        let name = app_name(app);
        let avatar_url = app_avatar_url(app);
        let avatar = self.avatar_shaped(avatar_url.as_deref(), &name, 44.0, 12.0, Some(12.0), cx);
        let rank_color = if rank <= 3 {
            Theme::accent_primary_text()
        } else {
            Theme::text_muted()
        };
        let app_id = app.id.clone();

        div()
            .id(SharedString::from(format!("store-list-{}", app.id)))
            .flex()
            .items_center()
            .gap(px(12.0))
            .p(px(10.0))
            .rounded(px(12.0))
            .cursor_pointer()
            .hover(|style| style.bg(Theme::interactive_hover()))
            .child(
                div()
                    .w(px(24.0))
                    .flex()
                    .justify_center()
                    .text_size(px(18.0))
                    .font(crate::theme::inter(FontWeight::BOLD))
                    .text_color(rank_color)
                    .child(s(rank.to_string())),
            )
            .child(div().flex_none().child(avatar))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .child(
                        store_name_row(app, "charts", div()
                            .text_size(px(14.0))
                            .font(crate::theme::inter(FontWeight::SEMIBOLD))
                            .text_color(Theme::text_primary())
                            .child(s(name))),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(2.0))
                            .text_size(px(10.0))
                            .text_color(Theme::text_muted())
                            .child(icon(
                                "icons/solar-users-group-rounded-bold-duotone.svg",
                                10.0,
                                Theme::text_muted(),
                            ))
                            .child(s(format_count(app.guild_count))),
                    ),
            )
            .children(Self::store_install_shortcut(app, true, cx))
            .on_click(cx.listener(move |this, _, _, cx| {
                this.open_store_detail(app_id.clone(), cx);
            }))
            .into_any_element()
    }

    /// Staff picks (React `StaffPicksSection`): a header and three pink-tinted cards, each with the
    /// avatar + name + server count and a clamped bio.
    fn store_staff_picks(&mut self, apps: &[PublicApplication], cx: &mut Context<Self>) -> AnyElement {
        let pink: gpui::Rgba = gpui::rgb(0xec4899); // pink-500
        let header = div().w_full().flex().items_center().mb(px(12.0)).child(
            div()
                .flex()
                .items_center()
                .gap(px(8.0))
                .child(icon("icons/solar-heart-bold-duotone.svg", 16.0, gpui::rgb(0xf472b6)))
                .child(
                    div()
                        .text_size(px(16.0))
                        .font(crate::theme::inter(FontWeight::SEMIBOLD))
                        .text_color(Theme::text_secondary())
                        .child(s(tr("store.staffPicks"))),
                ),
        );

        let mut row = div().w_full().flex().gap(px(12.0));
        for app in apps.iter().take(3) {
            let name = app_name(app);
            let bio = app_bio(app);
            let avatar_url = app_avatar_url(app);
            let avatar = self.avatar_shaped(avatar_url.as_deref(), &name, 48.0, 12.0, Some(12.0), cx);
            let count_text = format_count(app.guild_count);
            let app_id = app.id.clone();
            row = row.child(
                div()
                    .id(SharedString::from(format!("store-staff-{}", app.id)))
                    .group(SharedString::from(format!("store-staff-{}", app.id)))
                    .relative()
                    .flex_1()
                    .min_w_0()
                    .p(px(16.0))
                    .rounded(px(16.0))
                    .cursor_pointer()
                    .bg(gpui::linear_gradient(
                        135.0,
                        gpui::linear_color_stop(alpha(pink, 0.1), 0.0),
                        gpui::linear_color_stop(alpha(Theme::surface_raised(), 0.5), 1.0),
                    ))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(12.0))
                            .mb(px(12.0))
                            .child(div().flex_none().child(avatar))
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .flex()
                                    .flex_col()
                                    .child(
                                        store_name_row(app, "staff", div()
                                            .text_size(px(14.0))
                                            .line_height(px(18.0))
                                            .font(crate::theme::inter(FontWeight::SEMIBOLD))
                                            .text_color(Theme::text_primary())
                                            .child(s(name))),
                                    )
                                    .child(
                                        div()
                                            .mt(px(1.0))
                                            .flex()
                                            .items_center()
                                            .gap(px(6.0))
                                            .text_size(px(12.0))
                                            .line_height(px(14.0))
                                            .text_color(Theme::text_tertiary())
                                            .child(icon(
                                                "icons/solar-users-group-rounded-bold-duotone.svg",
                                                12.0,
                                                Theme::text_muted(),
                                            ))
                                            .child(s(count_text)),
                                    ),
                            ),
                    )
                    .children((!bio.is_empty()).then(|| {
                        div()
                            .w_full()
                            .min_w_0()
                            .whitespace_normal()
                            .h(px(32.0))
                            .overflow_hidden()
                            .text_size(px(12.0))
                            .line_height(px(16.0))
                            .text_color(Theme::text_tertiary())
                            .child(s(bio))
                    }))
                    .child(
                        crate::ui::raised_edge(16.0)
                            .tint(pink)
                            .hover_group(SharedString::from(format!("store-staff-{}", app.id))),
                    )
                    .children(Self::store_install_shortcut(app, false, cx))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.open_store_detail(app_id.clone(), cx);
                    })),
            );
        }

        div()
            .w_full()
            .flex()
            .flex_col()
            .child(header)
            .child(row)
            .into_any_element()
    }

    /// One application card (React `GridAppCard`): banner, floating avatar, type chip, name, server
    /// count, and a clamped bio.
    /// Loading placeholder that mirrors the real store card (banner, avatar ring, type/name/counts,
    /// two bio lines) so the grid does not jump when the apps arrive.
    fn store_skeleton_row(columns: usize) -> gpui::Div {
        let mut row = div().w_full().flex().gap(px(GRID_GAP));
        for _ in 0..columns {
            row = row.child(div().flex_1().min_w_0().child(Self::store_skeleton_card()));
        }
        row
    }

    /// React `animate-pulse` on CardSkeleton: 2s triangle wave between full and half opacity.
    /// One animation wraps the whole block, so the 12 cards pulse together instead of 12 timers.
    fn store_skeleton_pulse(el: gpui::Div, id: &'static str) -> AnyElement {
        gpui::paint_animation(
            gpui::ElementId::Name(id.into()),
            el,
            gpui::PaintAnimation::Pulse { duration: std::time::Duration::from_millis(2000), min_opacity: 0.5 },
        )
        .into_any_element()
    }

    fn store_skeleton_card() -> gpui::Div {
        let bar = move |w: f32, h: f32, opacity: f32| {
            div()
                .w(px(w))
                .h(px(h))
                .rounded(px(4.0))
                .bg(alpha(Theme::surface_overlay(), opacity))
        };
        let mut skeleton_banner = div()
            .w_full()
            .rounded_tl(px(16.0))
            .rounded_tr(px(16.0))
            .bg(alpha(Theme::surface_overlay(), 0.5));
        skeleton_banner.style().aspect_ratio = Some(CARD_BANNER_RATIO);
        div()
            .relative()
            .flex()
            .flex_col()
            .overflow_hidden()
            .rounded(px(16.0))
            .bg(alpha(Theme::surface_overlay(), 0.4))
            .child(crate::ui::raised_fill(16.0))
            .child(skeleton_banner)
            .child(
                div()
                    .w_full()
                    .min_w_0()
                    .px(px(12.0))
                    .pb(px(12.0))
                    .mt(px(-28.0))
                    .flex()
                    .flex_col()
                    .items_start()
                    .gap(px(6.0))
                    .child(
                        div()
                            .rounded(px(16.0))
                            .border(px(4.0))
                            .border_color(alpha(Theme::surface_overlay(), 0.9))
                            .child(
                                div()
                                    .size(px(56.0))
                                    .rounded(px(16.0))
                                    .bg(alpha(Theme::surface_overlay(), 0.7)),
                            ),
                    )
                    .child(
                        div()
                            .w_full()
                            .flex()
                            .flex_col()
                            .child(bar(40.0, 16.0, 0.4))
                            .child(bar(128.0, 18.0, 0.5))
                            .child(div().mt(px(2.0)).child(bar(72.0, 16.0, 0.4)))
                            .child(
                                div()
                                    .mt(px(6.0))
                                    .h(px(32.0))
                                    .w_full()
                                    .flex()
                                    .flex_col()
                                    .gap(px(4.0))
                                    .child(
                                        div()
                                            .w(gpui::relative(1.0))
                                            .h(px(12.0))
                                            .rounded(px(4.0))
                                            .bg(alpha(Theme::surface_overlay(), 0.4)),
                                    )
                                    .child(
                                        div()
                                            .w(gpui::relative(5.0 / 6.0))
                                            .h(px(12.0))
                                            .rounded(px(4.0))
                                            .bg(alpha(Theme::surface_overlay(), 0.4)),
                                    ),
                            ),
                    ),
            )
            .child(crate::ui::raised_edge(16.0))
    }

    fn store_card(&mut self, app: &PublicApplication, cx: &mut Context<Self>) -> AnyElement {
        let name = app_name(app);
        let bio = app_bio(app);
        let avatar_url = app_avatar_url(app);
        let banner_url = app_banner_url(app);

        // Banner with an accent gradient fallback behind the image. The height tracks the card
        // width (`CARD_BANNER_RATIO`) — the web's flat `h-20` strip looked cropped once the card
        // grew past its 268px web cell. Fill (not Cover) so the top-corner radius lands on the
        // visible box (vendored GPUI Cover+radius bug).
        let banner_image = banner_url.as_deref().and_then(|url| {
            self.images
                .get_cover(url, 280, (280.0 / CARD_BANNER_RATIO) as u32, cx)
                .map(|rendered| (url.to_owned(), rendered))
        });
        let mut banner = div()
            .w_full()
            .relative()
            .overflow_hidden()
            .rounded_tl(px(16.0))
            .rounded_tr(px(16.0))
            .bg(gpui::linear_gradient(
                135.0,
                gpui::linear_color_stop(alpha(Theme::accent_primary(), 0.2), 0.0),
                gpui::linear_color_stop(Theme::surface_overlay(), 1.0),
            ))
            .children(banner_image.map(|(url, rendered)| {
                crate::media::picture(rendered, format!("store-banner-{url}"))
                    .absolute()
                    .inset_0()
                    .size_full()
                    .object_fit(gpui::ObjectFit::Fill)
                    .rounded_tl(px(16.0))
                    .rounded_tr(px(16.0))
            }))
            // Dark top gradient scrim (React `from-surface-raised/90`).
            .child(
                div()
                    .absolute()
                    .inset_0()
                    .rounded_tl(px(16.0))
                    .rounded_tr(px(16.0))
                    .bg(gpui::linear_gradient(
                        0.0,
                        gpui::linear_color_stop(alpha(Theme::surface_raised(), 0.9), 0.0),
                        gpui::linear_color_stop(alpha(Theme::surface_raised(), 0.0), 1.0),
                    )),
            );
        banner.style().aspect_ratio = Some(CARD_BANNER_RATIO);

        let avatar = self.avatar_shaped(avatar_url.as_deref(), &name, 56.0, 16.0, Some(16.0), cx);
        let type_label = app_type_label(app);
        let count_text = server_count_label(app.guild_count);

        let app_id = app.id.clone();
        div()
            .id(SharedString::from(format!("store-card-{}", app.id)))
            // The card takes exactly its grid cell: its text wraps inside it instead of widening it.
            .w_full()
            .min_w_0()
            .relative()
            .flex()
            .flex_col()
            .overflow_hidden()
            .rounded(px(16.0))
            .cursor_pointer()
            .bg(alpha(Theme::surface_overlay(), 0.4))
            .child(crate::ui::raised_fill(16.0))
            .child(banner)
            .child(
                div()
                    .px(px(12.0))
                    .pb(px(12.0))
                    .mt(px(-28.0))
                    .flex()
                    .flex_col()
                    .items_start()
                    .gap(px(6.0))
                    .child(
                        div()
                            .rounded(px(16.0))
                            .border(px(4.0))
                            .border_color(alpha(Theme::surface_overlay(), 0.9))
                            .child(avatar),
                    )
                    .child(
                        div()
                            .w_full()
                            .min_w_0()
                            .flex()
                            .flex_col()
                            .child(
                                div()
                                    .text_size(px(10.0))
                                    .font(crate::theme::inter(FontWeight::MEDIUM))
                                    .text_color(Theme::text_muted())
                                    .child(s(type_label)),
                            )
                            .child(
                                store_name_row(app, "grid", div()
                                    .text_size(px(14.0))
                                    .line_height(px(18.0))
                                    .font(crate::theme::inter(FontWeight::SEMIBOLD))
                                    .text_color(Theme::text_primary())
                                    .child(s(name))),
                            )
                            .child(
                                div()
                                    .mt(px(2.0))
                                    .flex()
                                    .items_center()
                                    .gap(px(4.0))
                                    .text_size(px(10.0))
                                    .text_color(Theme::text_muted())
                                    .child(icon(
                                        "icons/solar-users-group-rounded-bold-duotone.svg",
                                        10.0,
                                        Theme::text_muted(),
                                    ))
                                    .child(s(count_text)),
                            )
                            .children((!bio.is_empty()).then(|| {
                                div()
                                    .w_full()
                                    .min_w_0()
                                    .whitespace_normal()
                                    .mt(px(6.0))
                                    .h(px(32.0))
                                    .overflow_hidden()
                                    .text_size(px(12.0))
                                    .line_height(px(16.0))
                                    .text_color(Theme::text_tertiary())
                                    .child(s(bio))
                            })),
                    ),
            )
            .child(crate::ui::raised_edge(16.0))
            .children(Self::store_install_shortcut(app, false, cx))
            .on_click(cx.listener(move |this, _, _, cx| {
                this.open_store_detail(app_id.clone(), cx);
            }))
            .into_any_element()
    }

    /// The official Jubbio apps section (React `StoreBuiltinApps`): a titled section with one
    /// clickable card per admin-marked app (`is_official` GUI apps): avatar (or a widget glyph),
    /// "Jubbio" + name, a "ready" chip and the description. A click opens the app's detail page.
    fn store_builtin_apps(&mut self, apps: &[PublicApplication], width: f32, cx: &mut Context<Self>) -> AnyElement {
        let header = div()
            .mb(px(16.0))
            .flex()
            .flex_col()
            .gap(px(4.0))
            .child(
                div()
                    .text_size(px(16.0))
                    .font(crate::theme::inter(FontWeight::SEMIBOLD))
                    .text_color(Theme::text_primary())
                    .child(s(tr("store.builtins.title"))),
            )
            .child(div().text_size(px(14.0)).text_color(Theme::text_muted()).child(s(tr(
                "store.builtins.subtitle",
            ))));

        // React grid: 1 column, sm:2, lg:3.
        let columns = if width >= 860.0 { 3 } else if width >= 560.0 { 2 } else { 1 };
        let mut grid = div().w_full().flex().flex_col().gap(px(16.0));
        for chunk in apps.chunks(columns) {
            let mut row = div().w_full().flex().gap(px(16.0));
            for app in chunk {
                row = row.child(self.store_official_card(app, cx));
            }
            // Keep the last row's cards the same width as the others.
            for _ in chunk.len()..columns {
                row = row.child(div().flex_1().min_w_0());
            }
            grid = grid.child(row);
        }

        div()
            .w_full()
            .flex()
            .flex_col()
            .child(header)
            .child(grid)
            .into_any_element()
    }

    fn store_official_card(&mut self, app: &PublicApplication, cx: &mut Context<Self>) -> AnyElement {
        let tile: AnyElement = match app.avatar_url.as_deref().filter(|url| !url.is_empty()) {
            Some(url) => self.avatar_shaped(Some(url), &app.name, 56.0, 12.0, Some(12.0), cx).into_any_element(),
            None => div()
                .size(px(56.0))
                .rounded(px(12.0))
                .bg(Theme::surface_inset())
                .flex()
                .items_center()
                .justify_center()
                .child(icon("icons/solar-widget-bold-duotone.svg", 32.0, Theme::accent_primary()))
                .into_any_element(),
        };
        let app_id = app.id.clone();
        let name = app.name.clone();
        div()
            .id(SharedString::from(format!("store-official-{}", app.id)))
            .relative()
            .flex_1()
            .min_w_0()
            .flex()
            .flex_col()
            .rounded(px(16.0))
            .overflow_hidden()
            .cursor_pointer()
            .bg(Theme::surface_raised())
            .child(crate::ui::raised_fill(16.0))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(16.0))
                    .p(px(20.0))
                    .bg(alpha(Theme::surface_overlay(), 0.4))
                    .child(div().flex_none().child(tile))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .flex_col()
                            .child(div().text_size(px(12.0)).text_color(Theme::text_muted()).child(s("Jubbio")))
                            .child(
                                div()
                                    .mt(px(4.0))
                                    .w_full()
                                    .truncate()
                                    .text_size(px(16.0))
                                    .font(crate::theme::inter(FontWeight::SEMIBOLD))
                                    .text_color(Theme::text_primary())
                                    .child(s(name)),
                            ),
                    )
                    .child(
                        div()
                            .flex_none()
                            .rounded(px(6.0))
                            .bg(alpha(Theme::accent_primary(), 0.1))
                            .px(px(8.0))
                            .py(px(4.0))
                            .text_size(px(11.0))
                            .font(crate::theme::inter(FontWeight::MEDIUM))
                            .text_color(Theme::accent_primary_text())
                            .child(s(tr("store.builtins.ready"))),
                    ),
            )
            .child(
                div().flex_1().flex().flex_col().p(px(20.0)).child(
                    div()
                        .w_full()
                        .min_w_0()
                        .whitespace_normal()
                        .text_size(px(14.0))
                        .line_height(px(20.0))
                        .text_color(Theme::text_secondary())
                        .child(s(app.description.clone())),
                ),
            )
            .child(crate::ui::raised_edge(16.0))
            .on_click(cx.listener(move |this, _, _, cx| {
                this.open_store_detail(app_id.clone(), cx);
            }))
            .into_any_element()
    }

    /// The themes section (React `StoreThemes`): a titled section with three theme preview cards
    /// (dark / dark_v2 / light), each a mini window-chrome swatch built from the theme's palette,
    /// then the name/description and an apply button. Apply persists via the settings API.
    fn store_themes_section(&mut self, cx: &mut Context<Self>) -> AnyElement {
        // React `STORE_THEMES`: id + 4 palette colors (bg, surface, inset, accent).
        let themes: &[(&str, [u32; 4])] = &[
            ("dark", [0x131315, 0x202024, 0x2b2b30, 0xa0ed16]),
            ("dark_v2", [0x151922, 0x202633, 0x2c3545, 0xa0ed16]),
            ("light", [0xf7f7f8, 0xffffff, 0xe3e4e8, 0x76b900]),
        ];

        let header = div()
            .mb(px(16.0))
            .flex()
            .flex_col()
            .gap(px(4.0))
            .child(
                div()
                    .text_size(px(16.0))
                    .font(crate::theme::inter(FontWeight::SEMIBOLD))
                    .text_color(Theme::text_primary())
                    .child(s(tr("store.types.theme"))),
            )
            .child(div().text_size(px(14.0)).text_color(Theme::text_muted()).child(s(tr(
                "store.themes.description",
            ))));

        // React: `current` is the saved `appearance.theme`; its card shows "in use" and every button waits while one saves.
        let current = self.data().and_then(|data| data.me.settings.pointer("/appearance/theme").and_then(|v| v.as_str()).map(str::to_owned))
            .unwrap_or_else(|| "dark".to_owned());
        let saving = self.store.as_ref().and_then(|state| state.theme_saving.clone());
        let mut row = div().w_full().flex().gap(px(16.0));
        for (id, colors) in themes {
            let active = current == *id;
            let label = if saving.as_deref() == Some(*id) {
                tr("store.loading")
            } else if active {
                tr("store.themes.active")
            } else {
                tr("store.themes.apply")
            };
            let entity = cx.entity();
            let [c0, c1, c2, c3] = *colors;
            let name = tr(&format!("store.themes.{id}.name"));
            let desc = tr(&format!("store.themes.{id}.description"));
            let theme_id = (*id).to_owned();

            // Mini window-chrome preview (React swatch): a bg frame with a thin rail, a mid column,
            // and a content column, colored from the palette.
            let preview = div()
                .w_full()
                .flex_none()
                .rounded_tl(px(15.0))
                .rounded_tr(px(15.0))
                .overflow_hidden()
                .flex()
                .h(px(144.0))
                .gap(px(8.0))
                .p(px(16.0))
                .bg(gpui::rgb(c0))
                .child(
                    // Narrow rail with 3 pills (first = accent).
                    div()
                        .w(px(36.0))
                        .rounded(px(8.0))
                        .p(px(8.0))
                        .flex()
                        .flex_col()
                        .gap(px(8.0))
                        .bg(gpui::rgb(c1))
                        .children((0..3).map(|i| {
                            div()
                                .h(px(20.0))
                                .rounded(px(6.0))
                                .bg(gpui::rgb(if i == 0 { c3 } else { c2 }))
                        })),
                )
                .child(
                    // Mid column with 4 bars.
                    div()
                        .w(px(80.0))
                        .rounded(px(8.0))
                        .p(px(8.0))
                        .flex()
                        .flex_col()
                        .gap(px(8.0))
                        .bg(gpui::rgb(c1))
                        .children((0..4).map(|_| div().h(px(8.0)).rounded(px(4.0)).bg(gpui::rgb(c2)))),
                )
                .child(
                    // Content column: an accent header bar then 3 bars.
                    div()
                        .flex_1()
                        .rounded(px(8.0))
                        .p(px(12.0))
                        .flex()
                        .flex_col()
                        .gap(px(12.0))
                        .bg(gpui::rgb(c1))
                        .child(div().h(px(8.0)).w(px(80.0)).rounded(px(4.0)).bg(gpui::rgb(c3)))
                        .children((0..3).map(|_| div().h(px(8.0)).rounded(px(4.0)).bg(gpui::rgb(c2)))),
                );

            row = row.child(
                div()
                    .relative()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .rounded(px(16.0))
                    .overflow_hidden()
                    .bg(Theme::surface_raised())
                    .child(crate::ui::raised_fill(16.0))
                    .child(preview)
                    .child(
                        div()
                            .p(px(16.0))
                            .flex()
                            .flex_col()
                            .child(
                                div()
                                    .font(crate::theme::inter(FontWeight::SEMIBOLD))
                                    .text_color(Theme::text_primary())
                                    .child(s(name)),
                            )
                            .child(
                                div()
                                    .mt(px(4.0))
                                    .mb(px(16.0))
                                    .text_size(px(14.0))
                                    .text_color(Theme::text_muted())
                                    .child(s(desc)),
                            )
                            .child({
                                let button = crate::ui::Button::new(SharedString::from(format!("store-theme-{id}")), s(label))
                                    .variant(if active { crate::ui::ButtonVariant::Secondary } else { crate::ui::ButtonVariant::Outline })
                                    .raised()
                                    .full_width()
                                    .disabled(saving.is_some() || active)
                                    .on_click(move |_, _, cx| entity.update(cx, |this, cx| this.store_apply_theme(&theme_id, cx)));
                                if active { button.icon("icons/lucide-check.svg") } else { button }
                            }),
                    )
                    .child(crate::ui::raised_edge(16.0)),
            );
        }

        div()
            .w_full()
            .flex()
            .flex_col()
            .child(header)
            .child(row)
            .into_any_element()
    }

    /// Persists a theme choice (React `StoreThemes.apply` → `settingsAPI.updateAppearanceSettings`).
    /// After the save it applies the theme at once and mirrors it into `me.settings` (React `setAppearance(changes)`),
    /// then toasts `store.themes.applied`; a failed save toasts `appearance.saveFailed` and changes nothing.
    fn store_apply_theme(&mut self, theme_id: &str, cx: &mut Context<Self>) {
        let Some(session) = self.data().map(|data| data.session.clone()) else {
            return;
        };
        let Some(state) = self.store.as_mut() else { return };
        if state.theme_saving.is_some() {
            return;
        }
        state.theme_saving = Some(theme_id.to_owned());
        cx.notify();
        let theme = theme_id.to_owned();
        let color_mode = if theme == "light" { "light" } else { "dark" };
        let patch = crate::rest::settings_model::AppearanceSettingsPatch {
            theme: Some(theme.clone()),
            accent_color: crate::rest::settings_model::Patch::Set(None),
            color_mode: Some(color_mode.to_owned()),
            color_intensity: Some("vivid".to_owned()),
            ..Default::default()
        };
        let generation = self.realtime.generation;
        let work = cx.background_spawn(async move {
            let api = crate::app_api::AppApi::for_session(session, 0)?;
            crate::rest::settings::update_appearance_settings(&api, patch).map(|_| ())
        });
        cx.spawn(async move |this, cx| {
            let result = work.await;
            let _ = this.update(cx, |this, cx| {
                if this.realtime.generation != generation { return; }
                if let Some(state) = this.store.as_mut() { state.theme_saving = None; }
                match result {
                    Ok(()) => {
                        if let Some(data) = this.data_mut() {
                            let settings = &mut data.me.settings;
                            if !settings.is_object() { *settings = serde_json::json!({}); }
                            if !settings["appearance"].is_object() { settings["appearance"] = serde_json::json!({}); }
                            let appearance = &mut settings["appearance"];
                            appearance["theme"] = theme.clone().into();
                            appearance["accentColor"] = serde_json::Value::Null;
                            appearance["colorMode"] = color_mode.into();
                            appearance["colorIntensity"] = "vivid".into();
                        }
                        crate::theme::apply(&theme, None, color_mode, "vivid", crate::theme::system_is_light(cx.window_appearance()));
                        this.toast(crate::auth::ToastKind::Success, crate::i18n::tr("store.themes.applied"), "", cx);
                    }
                    Err(_) => this.toast(crate::auth::ToastKind::Error, crate::i18n::tr("appearance.saveFailed"), "", cx),
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn store_empty(&self) -> AnyElement {
        div().w_full().child(
            crate::ui::EmptyState::new(tr("store.noCommunityApps"))
                .icon(icon("icons/solar-widget-bold-duotone.svg", 32.0, Theme::text_muted()))
                .description(tr("store.emptyDesc")),
        ).into_any_element()
    }

    fn store_error(&mut self, message: String, cx: &mut Context<Self>) -> AnyElement {
        let _ = message;
        div()
            .w_full()
            .py(px(48.0))
            .flex()
            .flex_col()
            .items_center()
            .gap(px(12.0))
            .child(
                div()
                    .text_size(px(13.0))
                    .text_color(Theme::text_muted())
                    .child(s(tr("store.error"))),
            )
            .child(
                // Web: `<Button variant="outline">` (raised under `.dev-ui`).
                crate::ui::Button::new("store-retry", s(tr("store.retry")))
                    .variant(crate::ui::ButtonVariant::Outline)
                    .raised()
                    .on_click(cx.listener(|this, _, _, cx| this.load_store_apps(cx))),
            )
            .into_any_element()
    }
}
