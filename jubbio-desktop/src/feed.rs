//! The live feed page (`components/app/home/LiveFeed.tsx` + `StreamCard.tsx`, `FeaturedCarousel.tsx`,
//! `FeaturedCreatorCard.tsx`; visual reference `jubbio-native/ui/feed_page.slint`).
//!
//! React is the single source of truth; Slint is the layout reference. The page is one scrollable
//! column: a header (title + live-count pill, platform filter tabs), a featured-stream spotlight
//! carousel, the "all streams" grid, and a featured-creators grid. Data comes from the same REST
//! call the web uses (`rest::creators::get_creator_home`), whose `live` and `featured` sections hold
//! the stream and creator lists.
//!
//! Ported (visual + behaviour): the header + live pill, the platform filter tabs, the spotlight
//! carousel with prev/next, the stream grid (thumbnail, live tag, viewer overlay, caption), the
//! empty state, and the featured-creators grid.
//! The spotlight uses the native WebView host for the platform player and chat. Images use the
//! shared avatar/thumbnail cache; non-member guilds open the join/application preview.
use crate::home::{Fetch, HomeView};
use crate::rest::creators::{FeaturedCreator, LiveCreator};
use crate::theme::{alpha, Theme};
use crate::ui::icon;
use gpui::{div, prelude::*, px, AnyElement, Context, FontWeight, ScrollHandle, SharedString, Window};

/// A stream row mapped from the `live` section (React `mapToStreamCard`).
#[derive(Clone)]
pub struct Stream {
    pub guild_id: String,
    pub creator_name: String,
    pub creator_avatar: Option<String>,
    pub title: String,
    pub category: String,
    pub platform: String,
    pub viewer_count: i64,
    pub channel: String,
    pub thumbnail: Option<String>,
}

impl Stream {
    fn from_live(c: LiveCreator) -> Self {
        let viewers = if c.viewer_count > 0 {
            c.viewer_count
        } else {
            c.member_count
        };
        Self {
            guild_id: c.guild_id,
            creator_name: c.name,
            creator_avatar: c.avatar_url.filter(|url| !url.is_empty()),
            title: c.stream_title.unwrap_or_default(),
            // The backend does not store a category yet (React defaults to "Gaming").
            category: "Gaming".to_owned(),
            platform: c
                .stream_platform
                .filter(|p| !p.is_empty())
                .unwrap_or_else(|| "twitch".to_owned()),
            viewer_count: viewers,
            channel: c.stream_channel.unwrap_or_default(),
            thumbnail: c.stream_thumbnail_url.filter(|url| !url.is_empty()),
        }
    }
}

/// A featured creator mapped from the `featured` section.
#[derive(Clone)]
pub struct Creator {
    pub guild_id: String,
    pub name: String,
    pub avatar: Option<String>,
    pub platform: Option<String>,
    pub is_live: bool,
    pub member_count: i64,
}

impl Creator {
    fn from_featured(c: FeaturedCreator) -> Self {
        Self {
            guild_id: c.guild_id,
            name: c.name,
            avatar: c.avatar_url.filter(|url| !url.is_empty()),
            platform: c.stream_platform.filter(|p| !p.is_empty()),
            is_live: c.is_live,
            member_count: c.member_count,
        }
    }
}

/// The loaded feed payload: the live streams and the featured creators.
#[derive(Clone, Default)]
pub struct FeedData {
    pub streams: Vec<Stream>,
    pub creators: Vec<Creator>,
}

/// Open state of the feed page: the loaded data, the active platform filter (`None` = all), the
/// carousel index and the scroll handle for the thin overlay scrollbar.
pub struct FeedState {
    wheel_task: Option<gpui::Task<()>>,
    pub data: Fetch<FeedData>,
    /// Platform filter: `None` means "all" (React `platform === 'all'`).
    pub platform: Option<String>,
    /// The spotlight carousel index (React `current`).
    pub carousel: usize,
    pub scroll: ScrollHandle,
    epoch: u64,
}

impl Default for FeedState {
    fn default() -> Self {
        Self {
            wheel_task: None,
            data: Fetch::Loading,
            platform: None,
            carousel: 0,
            scroll: ScrollHandle::new(),
            epoch: 0,
        }
    }
}

fn s(text: &str) -> SharedString {
    SharedString::from(text.to_owned())
}

/// Brand colour for a platform (React `platformIcons[*].color`, Slint `PlatformIcons.color`).
fn platform_color(platform: &str) -> gpui::Rgba {
    match platform {
        "kick" => gpui::rgb(0x53FC18),
        "youtube" => gpui::rgb(0xFF0000),
        _ => gpui::rgb(0x9146FF),
    }
}

/// Brand icon asset for a platform (Slint `PlatformIcons.icon`).
fn platform_icon(platform: &str) -> &'static str {
    match platform {
        "kick" => "icons/simple-kick.svg",
        "youtube" => "icons/simple-youtube.svg",
        _ => "icons/simple-twitch.svg",
    }
}

/// Compact viewer count (React `formatViewers`): 1.5M / 1.5K / plain.
fn format_viewers(count: i64) -> String {
    if count >= 1_000_000 {
        format!("{:.1}M", count as f64 / 1_000_000.0)
    } else if count >= 1_000 {
        format!("{:.1}K", count as f64 / 1_000.0)
    } else {
        count.to_string()
    }
}

/// A stable hue [0,360) from a name (React `FeaturedCreatorCard` `hueOf`), so each creator keeps the
/// same banner colour.
fn hue_of(name: &str) -> u32 {
    let mut hash: u32 = 0;
    for ch in name.chars() {
        // JS `for...of` iterates code points, but charCodeAt(0) hashes the first UTF-16 unit.
        let first = if ch as u32 > 0xffff {
            0xd800 + ((ch as u32 - 0x10000) >> 10)
        } else {
            ch as u32
        };
        hash = hash.wrapping_mul(31).wrapping_add(first);
    }
    hash % 360
}

/// A soft HSL banner colour (React `hsl(h s% l%)` mixed toward the surface). Approximated directly
/// in RGB, then blended with the raised surface at the same ratios React's `color-mix` uses.
fn banner_color(hue: u32, lightness: f32, mix_pct: f32) -> gpui::Rgba {
    let base = hsl_to_rgb(hue as f32, 0.55, lightness);
    crate::theme::mix(Theme::surface_raised(), base, mix_pct)
}

fn hsl_to_rgb(h: f32, s: f32, l: f32) -> gpui::Rgba {
    let c = (1.0 - (2.0 * l - 1.0).abs()) * s;
    let hp = h / 60.0;
    let x = c * (1.0 - (hp % 2.0 - 1.0).abs());
    let (r1, g1, b1) = match hp as i32 {
        0 => (c, x, 0.0),
        1 => (x, c, 0.0),
        2 => (0.0, c, x),
        3 => (0.0, x, c),
        4 => (x, 0.0, c),
        _ => (c, 0.0, x),
    };
    let m = l - c / 2.0;
    gpui::Rgba {
        r: r1 + m,
        g: g1 + m,
        b: b1 + m,
        a: 1.0,
    }
}

const MAX_CONTENT_W: f32 = 1680.0;
const H_PAD: f32 = 16.0;

const CARD_GAP: f32 = 16.0;

fn stream_columns(viewport: f32) -> usize {
    if viewport >= 1536.0 {
        5
    } else if viewport >= 1280.0 {
        4
    } else if viewport >= 1024.0 {
        3
    } else if viewport >= 640.0 {
        2
    } else {
        1
    }
}

fn aspect_video<T: gpui::Styled>(mut element: T) -> T {
    element.style().aspect_ratio = Some(16.0 / 9.0);
    element
}

fn focus_ring() -> Vec<gpui::BoxShadow> {
    vec![gpui::BoxShadow {
        color: alpha(Theme::accent_primary(), 0.5).into(),
        offset: gpui::point(px(0.0), px(0.0)),
        blur_radius: px(0.0),
        spread_radius: px(2.0),
    }]
}

impl HomeView {
    fn feed_avatar(
        &mut self,
        url: Option<&str>,
        name: &str,
        size: f32,
        text: f32,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        if let Some(picture) = url.and_then(|url| self.images.get_playing(url, size as u32, true, cx)) {
            return crate::media::picture(picture, format!("feed-avatar-{}-{size}", url.unwrap_or_default()))
                .size(px(size))
                .flex_none()
                .rounded_full()
                .object_fit(gpui::ObjectFit::Fill)
                .into_any_element();
        }
        let initials = String::from_utf16_lossy(&name.encode_utf16().take(2).collect::<Vec<_>>()).to_uppercase();
        div()
            .size(px(size))
            .flex_none()
            .rounded_full()
            .bg(Theme::surface_inset())
            .flex()
            .items_center()
            .justify_center()
            .text_size(px(text))
            .line_height(px(text * 1.5))
            .font(crate::theme::inter(if text >= 16.0 {
                FontWeight::BOLD
            } else {
                FontWeight::SEMIBOLD
            }))
            .text_color(Theme::text_primary())
            .child(initials)
            .into_any_element()
    }
    fn feed_skeleton(&self, viewport_height: f32) -> AnyElement {
        let columns = stream_columns(self.viewport_w);
        div()
            .w_full()
            .flex()
            .flex_col()
            .gap(px(32.0))
            .child(
                div()
                    .w_full()
                    .h(px((self.feed_content_width() * 9.0 / 16.0).min(viewport_height * 0.6)))
                    .rounded(px(16.0))
                    .bg(alpha(Theme::surface_overlay(), 0.7)),
            )
            .child(
                div()
                    .w_full()
                    .grid()
                    .grid_cols(columns as u16)
                    .gap_x(px(16.0))
                    .gap_y(px(24.0))
                    .children((0..4).map(|_| {
                        div()
                            .w_full()
                            .flex_none()
                            .flex()
                            .flex_col()
                            .child(
                                div()
                                    .w_full()
                                    .map(aspect_video)
                                    .rounded(px(12.0))
                                    .bg(alpha(Theme::surface_overlay(), 0.7)),
                            )
                            .child(
                                div()
                                    .mt(px(10.0))
                                    .flex()
                                    .gap(px(10.0))
                                    .child(
                                        div()
                                            .size(px(36.0))
                                            .flex_none()
                                            .rounded_full()
                                            .bg(alpha(Theme::surface_overlay(), 0.7)),
                                    )
                                    .child(
                                        div()
                                            .flex_1()
                                            .pt(px(4.0))
                                            .flex()
                                            .flex_col()
                                            .gap(px(8.0))
                                            .child(
                                                div()
                                                    .w(gpui::relative(0.75))
                                                    .h(px(12.0))
                                                    .rounded(px(4.0))
                                                    .bg(alpha(Theme::surface_overlay(), 0.7)),
                                            )
                                            .child(
                                                div()
                                                    .w(gpui::relative(0.5))
                                                    .h(px(10.0))
                                                    .rounded(px(4.0))
                                                    .bg(alpha(Theme::surface_overlay(), 0.5)),
                                            ),
                                    ),
                            )
                    })),
            )
            .into_any_element()
    }
    fn feed_content_width(&self) -> f32 {
        (self.viewport_w - self.panel_width(self.viewport_w, self.nav_vertical(), false))
            .min(MAX_CONTENT_W)
            .max(64.0)
            - 32.0
    }
    pub(crate) fn feed_native_visible(&self) -> bool {
        self.feed.is_some() && self.native_surface_clear()
    }

    /// True when no dialog, menu or page covers the window, so a native player view may show.
    pub(crate) fn native_surface_clear(&self) -> bool {
        self.gallery.is_none()
            && !self.changelog_open()
            && self.store_oauth.is_none()
            && self.profile_modal.is_none()
            && self.guild_preview.as_ref().is_none_or(|state| {
                state.direct_join && matches!(state.phase, crate::guild_preview::PreviewPhase::Preview)
            })
            && self.create_server.is_none()
            && self.create_group.is_none()
            && self.start_chat.is_none()
            && self.characters.as_ref().is_none_or(|state| !state.characters_open)
            && !self.settings_open()
            && self.server_settings.is_none()
            && self.channel_settings.is_none()
            && self.category_settings.is_none()
            && self.server.as_ref().is_none_or(|state| state.channel_topic_open_for.is_none())
            && self.report.is_none()
            && self.forward.is_none()
            && self.pending_external_url.is_none()
            // menus and popovers do not hide the player: it cuts their rectangles out of its window
            // (`jubbio_ui::occluder`)
    }

    pub(crate) fn feed_live_event(&mut self, guild: &str, changes: &serde_json::Value, cx: &mut Context<Self>) {
        if let (Some(panel), Some(live)) = (self.stream_panel.as_mut(), changes.get("is_live").and_then(serde_json::Value::as_bool)) {
            panel.set_live(guild, live);
            cx.notify();
        }
        if self.feed.is_none() {
            return;
        }
        match changes.get("is_live").and_then(serde_json::Value::as_bool) {
            Some(true) => self.load_feed(cx),
            Some(false) => {
                if let Some(state) = self.feed.as_mut() {
                    if let Fetch::Ready(data) = &mut state.data {
                        data.streams.retain(|stream| stream.guild_id != guild);
                        for creator in &mut data.creators {
                            if creator.guild_id == guild {
                                creator.is_live = false;
                            }
                        }
                        if state
                            .platform
                            .as_ref()
                            .is_some_and(|platform| !data.streams.iter().any(|s| &s.platform == platform))
                        {
                            state.platform = None;
                        }
                    }
                }
                cx.notify();
            }
            None => {}
        }
    }
    /// Opens the live feed page and loads it if not already loaded.
    pub fn open_feed(&mut self, cx: &mut Context<Self>) {
        self.prepare_route(&crate::navigation::Route::Feed, cx);
        if self.feed.is_none() {
            self.feed = Some(FeedState::default());
            crate::video::stream_scroll::clear();
            let task = cx.spawn(async move |this, cx| loop {
                let delta = crate::video::stream_scroll::next().await;
                if this
                    .update(cx, |this, cx| {
                        if this.feed.is_none() {
                            return false;
                        }
                        if this.feed_native_visible() {
                            if let Some(state) = this.feed.as_ref() {
                                // Eased like a native wheel notch; the vendor step clamps the target.
                                state.scroll.smooth_scroll_by(gpui::point(px(0.0), px(-delta)));
                                cx.notify();
                            }
                        }
                        true
                    })
                    .unwrap_or(false)
                    == false
                {
                    break;
                }
            });
            if let Some(state) = self.feed.as_mut() {
                state.wheel_task = Some(task);
            }
            self.load_feed(cx);
        }
        self.sync_gateway_subscriptions();
        cx.notify();
    }

    /// Fetches the creator-home payload on a background thread and parses the `live` / `featured`
    /// sections (React `getCreatorHome` + `sectionData`).
    fn load_feed(&mut self, cx: &mut Context<Self>) {
        let Some(session) = self.data().map(|data| data.session.clone()) else {
            return;
        };
        if let Some(state) = self.feed.as_mut() {
            if !matches!(state.data, Fetch::Ready(_)) {
                state.data = Fetch::Loading;
            }
            state.epoch = crate::navigation::next_request_epoch();
        }
        let Some(epoch) = self.feed.as_ref().map(|state| state.epoch) else {
            return;
        };
        let work = cx.background_spawn(async move {
            let api = crate::app_api::AppApi::for_session(session, 0)?;
            let response = crate::rest::creators::get_creator_home(&api)?;
            Ok::<FeedData, crate::app_api::ApiError>(parse_feed(&response))
        });
        cx.spawn(async move |this, cx| {
            let result = work.await;
            let _ = this.update(cx, |this, cx| {
                let Some(state) = this.feed.as_mut().filter(|state| state.epoch == epoch) else {
                    return;
                };
                match result {
                    Ok(data) => {
                        if state
                            .platform
                            .as_ref()
                            .is_some_and(|p| !data.streams.iter().any(|s| &s.platform == p))
                        {
                            state.platform = None;
                        }
                        state.data = Fetch::Ready(data);
                    }
                    Err(error) if !matches!(state.data, Fetch::Ready(_)) => state.data = Fetch::Failed(error.message),
                    Err(_) => {}
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn feed_set_platform(&mut self, platform: Option<String>, cx: &mut Context<Self>) {
        if let Some(state) = self.feed.as_mut() {
            state.platform = platform;

            cx.notify();
        }
    }

    fn feed_carousel_step(&mut self, len: usize, forward: bool, cx: &mut Context<Self>) {
        if len == 0 {
            return;
        }
        if let Some(state) = self.feed.as_mut() {
            state.carousel = if forward {
                (state.carousel + 1) % len
            } else {
                (state.carousel + len - 1) % len
            };
            cx.notify();
        }
    }

    /// Opens an existing guild or its join/application preview for a non-member.

    pub(crate) fn feed_open_guild(&mut self, guild_id: String, cx: &mut Context<Self>) {
        if self.guild_preview.as_ref().is_some_and(|state| state.loading) {
            return;
        }
        let position = self
            .data()
            .and_then(|data| data.guilds.iter().position(|guild| guild.id == guild_id));
        if let Some(position) = position {
            self.select_by_user(Some(position), cx);
        } else {
            let guild = self.feed.as_ref().and_then(|state| {
                if let Fetch::Ready(data) = &state.data {
                    data.streams
                        .iter()
                        .find(|s| s.guild_id == guild_id)
                        .map(|s| (s.creator_name.clone(), s.creator_avatar.clone(), true))
                        .or_else(|| {
                            data.creators
                                .iter()
                                .find(|c| c.guild_id == guild_id)
                                .map(|c| (c.name.clone(), c.avatar.clone(), c.is_live))
                        })
                } else {
                    None
                }
            });
            if let Some((name, avatar_url, is_live)) = guild {
                self.open_guild_preview(
                    crate::rest::types::discovery::DiscoveryGuild {
                        id: guild_id,
                        name,
                        avatar_url,
                        is_live,
                        is_creator: true,
                        ..Default::default()
                    },
                    cx,
                );
                if let Some(state) = self.guild_preview.as_mut() {
                    state.direct_join = true;
                }
                self.guild_preview_join(cx);
            }
        }
    }

    // ---- rendering ----

    /// The whole feed page content region (fills the space right of the home sidebar).
    pub fn feed_page(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let (loading, failed, data) = match self.feed.as_ref().map(|state| &state.data) {
            Some(Fetch::Loading) => (true, None, None),
            Some(Fetch::Failed(error)) => (false, Some(error.clone()), None),
            Some(Fetch::Ready(data)) => (false, None, Some(data.clone())),
            None => (true, None, None),
        };
        let platform = self.feed.as_ref().and_then(|state| state.platform.clone());
        let carousel = self.feed.as_ref().map(|state| state.carousel).unwrap_or(0);

        // The platforms present across all streams (React `platforms`).
        let all_platforms: Vec<String> = data
            .as_ref()
            .map(|data| {
                let mut seen: Vec<String> = Vec::new();
                for stream in &data.streams {
                    if !seen.contains(&stream.platform) {
                        seen.push(stream.platform.clone());
                    }
                }
                seen
            })
            .unwrap_or_default();

        // Filtered streams for the active platform (React `filteredStreams`).
        let filtered: Vec<Stream> = data
            .as_ref()
            .map(|data| match &platform {
                None => data.streams.clone(),
                Some(p) => data.streams.iter().filter(|s| &s.platform == p).cloned().collect(),
            })
            .unwrap_or_default();

        let total_streams = data.as_ref().map(|data| data.streams.len()).unwrap_or(0);
        if loading || filtered.is_empty() {
            crate::video::hide_stream();
        }
        let creators = data.as_ref().map(|data| data.creators.clone()).unwrap_or_default();

        let header = self.feed_header(total_streams, &all_platforms, platform.as_deref(), loading, cx);

        let body: AnyElement = if loading {
            self.feed_skeleton(f32::from(_window.viewport_size().height))
        } else if let Some(message) = failed {
            div()
                .w_full()
                .px(px(H_PAD))
                .py(px(16.0))
                .flex()
                .flex_col()
                .gap(px(12.0))
                .child(
                    div()
                        .text_size(px(13.0))
                        .text_color(Theme::destructive())
                        .child(s(&message)),
                )
                .child(
                    div()
                        .id("feed-retry")
                        .w(px(100.0))
                        .h(px(36.0))
                        .flex()
                        .items_center()
                        .justify_center()
                        .rounded(px(8.0))
                        .cursor_pointer()
                        .bg(alpha(Theme::surface_inset(), 0.6))
                        .hover(|style| style.bg(Theme::interactive_muted()))
                        .text_size(px(12.0))
                        .line_height(px(16.0))
                        .font(crate::theme::inter(FontWeight::MEDIUM))
                        .text_color(Theme::text_secondary())
                        .child(s(crate::i18n::tr("common.retry")))
                        .on_click(cx.listener(|this, _, _, cx| this.load_feed(cx))),
                )
                .into_any_element()
        } else if !filtered.is_empty() {
            let carousel_index = carousel.min(filtered.len().saturating_sub(1));
            let spotlight: Vec<Stream> = filtered.iter().take(5).cloned().collect();
            div()
                .w_full()
                .flex()
                .flex_col()
                .gap(px(32.0))
                .child(self.feed_carousel(&spotlight, carousel_index.min(spotlight.len().saturating_sub(1)), cx))
                .child(self.feed_stream_grid(&filtered, cx))
                .into_any_element()
        } else {
            self.feed_empty(total_streams > 0, cx)
        };

        let featured_section = (!loading && !creators.is_empty()).then(|| self.feed_creators(&creators, cx));

        let scroll = self.feed.as_ref().map(|state| state.scroll.clone()).unwrap_or_default();
        let column = div()
            .id("feed-scroll")
            .size_full()
            .overflow_y_scroll()
            .track_scroll(&scroll)
            .flex()
            .flex_col()
            .items_center()
            .child(
                div()
                    .w_full()
                    .max_w(px(MAX_CONTENT_W))
                    .px(px(H_PAD))
                    .pt(px(16.0))
                    .pb(px(40.0))
                    .flex()
                    .flex_col()
                    .gap(px(32.0))
                    .child(header)
                    .child(body)
                    .children(featured_section),
            );

        div()
            .flex_1()
            .min_w_0()
            .h_full()
            .relative()
            .bg(Theme::surface_base())
            .child(column)
            .child(crate::ui::scrollbar::div_scrollbar("feed-scrollbar", &scroll))
            .into_any_element()
    }

    /// The header row: title + live-count pill on the left, platform filter tabs on the right.
    fn feed_header(
        &mut self,
        stream_count: usize,
        platforms: &[String],
        active: Option<&str>,
        loading: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let title = div()
            .text_size(px(20.0))
            .line_height(px(28.0))
            .font(crate::theme::inter(FontWeight::SEMIBOLD))
            .text_color(Theme::text_primary())
            .child(s(crate::i18n::tr("home.liveNow")));

        let count_pill = (!loading && stream_count > 0).then(|| {
            div()
                .flex()
                .items_center()
                .gap(px(6.0))
                .h(px(24.0))
                .px(px(10.0))
                .rounded_full()
                .bg(Theme::surface_overlay())
                .child(div().size(px(8.0)).rounded_full().bg(Theme::status_error()))
                .child(
                    div()
                        .text_size(px(12.0))
                        .line_height(px(16.0))
                        .font(crate::theme::tabular(crate::theme::inter(FontWeight::MEDIUM)))
                        .text_color(Theme::text_secondary())
                        .child(s(&stream_count.to_string())),
                )
        });

        let left = div()
            .flex()
            .items_center()
            .gap(px(12.0))
            .child(title)
            .children(count_pill);

        // Platform filter tabs (React `role=tablist`), only when more than one platform is present.
        let tabs = (platforms.len() > 1).then(|| {
            // ("all", then each platform). `None` selects all.
            let mut options: Vec<Option<String>> = vec![None];
            options.extend(platforms.iter().map(|p| Some(p.clone())));
            let buttons: Vec<AnyElement> = options
                .into_iter()
                .map(|option| {
                    let is_active = active == option.as_deref();
                    let label = match &option {
                        None => crate::i18n::tr("home.filterAll").to_owned(),
                        Some(p) => {
                            let mut chars = p.chars();
                            match chars.next() {
                                Some(first) => first.to_uppercase().collect::<String>() + chars.as_str(),
                                None => p.clone(),
                            }
                        }
                    };
                    let id_suffix = option.as_deref().unwrap_or("all").to_owned();
                    let click_option = option.clone();
                    div()
                        .id(SharedString::from(format!("feed-tab-{id_suffix}")))
                        .h(px(28.0))
                        .px(px(12.0))
                        .flex()
                        .items_center()
                        .gap(px(6.0))
                        .rounded_full()
                        .cursor_pointer()
                        .when(is_active, |b| b.bg(Theme::surface_raised()))
                        .when(!is_active, |b| {
                            b.hover(|style| style.bg(alpha(Theme::surface_raised(), 0.5)))
                        })
                        .children(option.as_ref().map(|p| icon(platform_icon(p), 12.0, platform_color(p))))
                        .child(
                            div()
                                .text_size(px(12.0))
                                .line_height(px(16.0))
                                .font(crate::theme::inter(FontWeight::MEDIUM))
                                .text_color(if is_active {
                                    Theme::text_primary()
                                } else {
                                    Theme::text_tertiary()
                                })
                                .child(s(&label)),
                        )
                        .on_click(cx.listener(move |this, _, _, cx| this.feed_set_platform(click_option.clone(), cx)))
                        .into_any_element()
                })
                .collect();
            div()
                .flex()
                .items_center()
                .gap(px(4.0))
                .p(px(4.0))
                .rounded_full()
                .bg(Theme::surface_overlay())
                .children(buttons)
        });

        div()
            .w_full()
            .flex()
            .items_center()
            .justify_between()
            .flex_wrap()
            .gap(px(12.0))
            .child(left)
            .children(tabs)
            .into_any_element()
    }

    /// The spotlight carousel (React `FeaturedCarousel`): native player/chat plus creator info.

    /// Prev/next navigation replaces the active source without creating a player per card.
    fn feed_carousel(&mut self, streams: &[Stream], index: usize, cx: &mut Context<Self>) -> AnyElement {
        let Some(active) = streams.get(index) else {
            return div().into_any_element();
        };
        let len = streams.len();
        let platform = active.platform.clone();

        let avatar = self.feed_avatar(active.creator_avatar.as_deref(), &active.creator_name, 40.0, 12.0, cx);

        let title_text = if active.title.is_empty() {
            active.creator_name.clone()
        } else {
            active.title.clone()
        };
        let info_text = div()
            .flex_1()
            .min_w_0()
            .flex()
            .flex_col()
            .child(
                div()
                    .w_full()
                    .text_size(px(14.0))
                    .line_height(px(20.0))
                    .font(crate::theme::inter(FontWeight::SEMIBOLD))
                    .text_color(Theme::text_primary())
                    .truncate()
                    .child(s(&title_text)),
            )
            .child(
                div()
                    .mt(px(2.0))
                    .flex()
                    .items_center()
                    .gap(px(8.0))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .text_size(px(12.0))
                            .line_height(px(16.0))
                            .text_color(Theme::text_tertiary())
                            .truncate()
                            .child(s(&active.creator_name)),
                    )
                    .child(
                        div()
                            .text_size(px(12.0))
                            .line_height(px(16.0))
                            .text_color(alpha(Theme::text_muted(), 0.5))
                            .child("·"),
                    )
                    .child(icon(platform_icon(&platform), 12.0, platform_color(&platform)))
                    .child(
                        div()
                            .text_size(px(12.0))
                            .line_height(px(16.0))
                            .text_color(Theme::text_tertiary())
                            .child(s(&capitalize(&platform))),
                    ),
            );

        let viewers_pill = div()
            .flex_none()
            .flex()
            .items_center()
            .gap(px(6.0))
            .h(px(24.0))
            .px(px(10.0))
            .rounded_full()
            .bg(Theme::surface_overlay())
            .child(div().size(px(6.0)).rounded_full().bg(Theme::status_error()))
            .child(
                div()
                    .text_size(px(12.0))
                    .line_height(px(16.0))
                    .font(crate::theme::inter(FontWeight::MEDIUM))
                    .text_color(Theme::text_secondary())
                    .child(s(&format!(
                        "{} {}",
                        format_viewers(active.viewer_count),
                        crate::i18n::tr("home.viewers")
                    ))),
            );

        let nav = (len > 1).then(|| {
            let total = len;
            div()
                .flex_none()
                .flex()
                .items_center()
                .gap(px(4.0))
                .child(
                    div()
                        .id("feed-carousel-prev")
                        .size(px(32.0))
                        .flex()
                        .items_center()
                        .justify_center()
                        .rounded_full()
                        .cursor_pointer()
                        .hover(|style| style.bg(Theme::surface_overlay()))
                        .child(icon("icons/lucide-chevron-left.svg", 16.0, Theme::text_secondary()))
                        .on_click(cx.listener(move |this, _, _, cx| this.feed_carousel_step(total, false, cx))),
                )
                .child(
                    div()
                        .min_w(px(32.0))
                        .text_size(px(12.0))
                        .line_height(px(16.0))
                        .font(crate::theme::tabular(crate::theme::inter(FontWeight::NORMAL)))
                        .text_color(Theme::text_muted())
                        .text_center()
                        .child(s(&format!("{}/{}", index + 1, len))),
                )
                .child(
                    div()
                        .id("feed-carousel-next")
                        .size(px(32.0))
                        .flex()
                        .items_center()
                        .justify_center()
                        .rounded_full()
                        .cursor_pointer()
                        .hover(|style| style.bg(Theme::surface_overlay()))
                        .child(icon("icons/lucide-chevron-right.svg", 16.0, Theme::text_secondary()))
                        .on_click(cx.listener(move |this, _, _, cx| this.feed_carousel_step(total, true, cx))),
                )
        });

        let source = crate::stream_embed::StreamEmbed::source(
            &active.platform,
            &active.channel,
            true,
            crate::i18n::tr("home.chat"),
        );
        let show_chat = self.viewport_w >= 1280.0
            // The sidebar can consume much of a wide window; keep at least 480px for the player.
            && self.feed_content_width() >= 480.0 + 360.0 + 12.0
            && source
                .as_deref()
                .and_then(crate::stream_embed::StreamEmbed::parse)
                .and_then(|s| s.chat_url())
                .is_some();
        let visible = self.feed_native_visible();
        if source.is_none() || !visible {
            crate::video::hide_stream();
        }
        let scroll = self.feed.as_ref().map(|s| s.scroll.clone()).unwrap_or_default();
        let player_bounds = std::rc::Rc::new(std::cell::Cell::new(None));
        let chat_bounds = std::rc::Rc::new(std::cell::Cell::new(None));
        let measure_player = player_bounds.clone();
        let measure_chat = chat_bounds.clone();
        let player_card = div()
            .flex_1()
            .min_w_0()
            .rounded(px(16.0))
            .border_1()
            .border_color(Theme::border_subtle())
            .bg(Theme::surface_raised())
            .overflow_hidden()
            .flex()
            .flex_col()
            .child(
                div()
                    .id("feed-carousel-player")
                    .w_full()
                    .map(aspect_video)
                    .flex_none()
                    .relative()
                    .bg(crate::theme::tw::black())
                    .child(
                        gpui::canvas(move |bounds, _, _| measure_player.set(Some(bounds)), |_, _, _, _| {})
                            .absolute()
                            .inset_0(),
                    ),
            )
            .child(
                div()
                    .w_full()
                    .flex_none()
                    .flex()
                    .items_center()
                    .gap(px(12.0))
                    .px(px(16.0))
                    .py(px(12.0))
                    .child(avatar)
                    .child(info_text)
                    .child(viewers_pill)
                    .children(nav),
            );
        let chat = show_chat.then(|| {
            div()
                .w(px(360.0))
                .flex_none()
                // Let the 16:9 player and its info row determine the shared row height.
                // A fixed chat minimum stretches the left card and leaves an empty bottom band.
                .min_h_0()
                .rounded(px(16.0))
                .border_1()
                .border_color(Theme::border_subtle())
                .bg(Theme::surface_raised())
                .overflow_hidden()
                .flex()
                .flex_col()
                .child(
                    div().flex_1().min_h_0().relative().child(
                        gpui::canvas(move |bounds, _, _| measure_chat.set(Some(bounds)), |_, _, _, _| {})
                            .absolute()
                            .inset_0(),
                    ),
                )
        });
        div()
            .w_full()
            .relative()
            .flex()
            .gap(px(12.0))
            .child(player_card)
            .children(chat)
            .children(source.filter(|_| visible).map(|source| {
                gpui::canvas(
                    |_, _, _| {},
                    move |_, _, window, cx| {
                        if let Some(area) = player_bounds.get() {
                            crate::video::place_stream(window, cx, &source, area, scroll.bounds(), chat_bounds.get());
                        }
                    },
                )
                .absolute()
                .inset_0()
            }))
            .into_any_element()
    }
    /// The "all streams" grid (React `.grid` of `StreamCard`): heading + wrapping cards.
    fn feed_stream_grid(&mut self, streams: &[Stream], cx: &mut Context<Self>) -> AnyElement {
        let heading = div()
            .text_size(px(14.0))
            .line_height(px(20.0))
            .font(crate::theme::inter(FontWeight::SEMIBOLD))
            .text_color(Theme::text_secondary())
            .child(s(crate::i18n::tr("home.allStreams")));

        let columns = stream_columns(self.viewport_w);
        let width = (self.feed_content_width() - 16.0 * (columns as f32 - 1.0)) / columns as f32;
        let cards: Vec<AnyElement> = streams
            .iter()
            .map(|stream| self.feed_stream_card(stream, width, cx))
            .collect();

        div()
            .w_full()
            .flex()
            .flex_col()
            .gap(px(16.0))
            .child(heading)
            .child(
                div()
                    .w_full()
                    .grid()
                    .grid_cols(columns as u16)
                    .gap_x(px(CARD_GAP))
                    .gap_y(px(24.0))
                    .children(cards),
            )
            .into_any_element()
    }

    /// One stream card (React `StreamCard`, Slint `StreamCard`): a 16:9 thumbnail area with the live
    /// tag + viewer overlay + bottom gradient, then an avatar + title/creator/platform+category.
    fn feed_stream_card(&mut self, stream: &Stream, width: f32, cx: &mut Context<Self>) -> AnyElement {
        let platform = stream.platform.clone();
        let thumbnail = stream.thumbnail.as_deref().and_then(|url| {
            self.images
                .get_cover(url, width.ceil() as u32, (width * 9.0 / 16.0).ceil() as u32, cx)
        });
        // Fixed card width (width), so the 16:9 thumbnail height is known (no aspect-ratio layout).
        let thumb = div()
            .w_full()
            .map(aspect_video)
            .flex_none()
            .relative()
            .rounded(px(12.0))
            .overflow_hidden()
            .bg(Theme::surface_overlay())
            .border_1()
            .border_color(Theme::border_subtle())
            // Brand fallback remains visible while the real thumbnail loads.
            .child(
                div()
                    .absolute()
                    .inset_0()
                    .bg(alpha(Theme::surface_inset(), 0.6))
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(icon(
                        platform_icon(&platform),
                        40.0,
                        alpha(platform_color(&platform), 0.25),
                    )),
            )
            .children(thumbnail.map(|image| {
                crate::media::picture(image, format!("feed-thumb-{}", stream.guild_id))
                    .absolute()
                    .inset_0()
                    .size_full()
                    .object_fit(gpui::ObjectFit::Fill)
                    .rounded(px(12.0))
            }))
            // Bottom gradient (React `from-black/60`).
            .child(
                div()
                    .absolute()
                    .bottom_0()
                    .left_0()
                    .right_0()
                    .h(px(64.0))
                    .bg(gpui::linear_gradient(
                        0.0,
                        gpui::linear_color_stop(gpui::rgba(0x00000099), 0.0),
                        gpui::linear_color_stop(gpui::rgba(0x00000000), 1.0),
                    )),
            )
            // Live tag.
            .child(
                div()
                    .absolute()
                    .top(px(8.0))
                    .left(px(8.0))
                    .h(px(19.0))
                    .px(px(6.0))
                    .flex()
                    .items_center()
                    .gap(px(4.0))
                    .rounded(px(6.0))
                    .bg(Theme::status_error())
                    .child(div().size(px(6.0)).rounded_full().bg(crate::theme::tw::white()))
                    .child(
                        div()
                            .text_size(px(10.0))
                            .line_height(px(15.0))
                            .font(crate::theme::inter(FontWeight::SEMIBOLD))
                            .text_color(crate::theme::tw::white())
                            .child(s(crate::i18n::tr("creatorPanel.liveBadge"))),
                    ),
            )
            // Viewer overlay.
            .child(
                div()
                    .absolute()
                    .bottom(px(8.0))
                    .left(px(10.0))
                    .flex()
                    .items_center()
                    .gap(px(4.0))
                    .child(icon("icons/solar-eye-bold.svg", 14.0, crate::theme::tw::white()))
                    .child(
                        div()
                            .text_size(px(11.0))
                            .line_height(px(16.5))
                            .font(crate::theme::inter(FontWeight::MEDIUM))
                            .text_color(crate::theme::tw::white())
                            .child(s(&format_viewers(stream.viewer_count))),
                    ),
            );

        let thumb = thumb.child(
            div()
                .absolute()
                .inset_0()
                .rounded(px(12.0))
                .border_1()
                .border_color(Theme::border_subtle())
                .group_hover("feed-stream", |s| s.border_2().border_color(Theme::border_strong())),
        );
        let caption = div()
            .w_full()
            .min_w_0()
            .h(px(54.5))
            .flex_none()
            .relative()
            .child(
                div().absolute().left(px(2.0)).top_0().child(
                    self.feed_avatar(stream.creator_avatar.as_deref(), &stream.creator_name, 36.0, 11.0, cx),
                ),
            )
            .child(
                div()
                    // Same definite left/right geometry as the DM card's text column.
                    .absolute()
                    .left(px(48.0))
                    .right(px(2.0))
                    .top_0()
                    .flex()
                    .flex_col()
                    .child(
                        div()
                            // Like DM previews, give the text a definite block width before
                            // ellipsizing. Otherwise GPUI can clip the natural-width text box.
                            .w_full()
                            .text_size(px(14.0))
                            .line_height(px(20.0))
                            .font(crate::theme::inter(FontWeight::MEDIUM))
                            .text_color(Theme::text_primary())
                            .truncate()
                            .child(s(if stream.title.is_empty() {
                                &stream.creator_name
                            } else {
                                &stream.title
                            })),
                    )
                    .child(
                        div()
                            .w_full()
                            .text_size(px(12.0))
                            .line_height(px(16.0))
                            .text_color(Theme::text_tertiary())
                            .truncate()
                            .child(s(&stream.creator_name)),
                    )
                    .child(
                        div()
                            .mt(px(2.0))
                            .flex()
                            .items_center()
                            .gap(px(6.0))
                            .child(icon(platform_icon(&platform), 12.0, platform_color(&platform)))
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .text_size(px(11.0))
                                    .line_height(px(16.5))
                                    .text_color(Theme::text_muted())
                                    .truncate()
                                    .child(s(&stream.category)),
                            ),
                    ),
            );

        let guild_id = stream.guild_id.clone();
        let keyboard_id = guild_id.clone();
        div()
            .id(SharedString::from(format!("feed-stream-{}", stream.guild_id)))
            .group("feed-stream")
            .min_w_0()
            .rounded(px(12.0))
            .focusable()
            .focus(|s| s.shadow(focus_ring()))
            .tab_index(0)
            .on_key_down(cx.listener(move |this, event: &gpui::KeyDownEvent, _, cx| {
                if matches!(event.keystroke.key.as_str(), "enter" | "space") {
                    cx.stop_propagation();
                    this.feed_open_guild(keyboard_id.clone(), cx);
                }
            }))
            .w_full()
            .flex_none()
            .flex()
            .flex_col()
            .gap(px(10.0))
            .cursor_pointer()
            .child(thumb)
            .child(caption)
            .on_click(cx.listener(move |this, _, _, cx| this.feed_open_guild(guild_id.clone(), cx)))
            .into_any_element()
    }

    /// The empty state (React `.pageEmpty`, Slint `feed-empty.svg`): illustration + title + hint.
    /// `platform_filtered` picks the "no streams on this platform" title over "no live streams".
    fn feed_empty(&mut self, platform_filtered: bool, _cx: &mut Context<Self>) -> AnyElement {
        let title = if platform_filtered {
            crate::i18n::tr("home.noPlatformStreams")
        } else {
            crate::i18n::tr("home.noLiveStreams")
        };
        let art_width = (self.feed_content_width() * 0.64).min(190.0);
        div()
            .w_full()
            .min_h(px(360.0))
            .py(px(24.0))
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .gap(px(10.0))
            // Byte-identical to jubbio-native/ui/icons/feed-empty.svg; keep its original colours.
            .child(
                gpui::img("icons/feed-empty.svg")
                    .w(px(art_width))
                    .h(px(art_width * 150.0 / 220.0))
                    .object_fit(gpui::ObjectFit::Contain),
            )
            .child(
                div()
                    .text_size(px(16.0))
                    .line_height(px(24.0))
                    .font(crate::theme::inter(FontWeight::SEMIBOLD))
                    .text_color(Theme::text_primary())
                    .child(s(title)),
            )
            .child(
                div()
                    .max_w(px(384.0))
                    .text_size(px(14.0))
                    .line_height(px(22.75))
                    .text_color(Theme::text_muted())
                    .text_center()
                    .child(s(crate::i18n::tr("home.checkBackLater"))),
            )
            .into_any_element()
    }

    /// The featured-creators section (React `FeaturedCreatorCard` grid, Slint `CreatorTile`): a
    /// coloured banner (stable hue from the name), the avatar on its edge, name, member count and a
    /// join / open-server CTA.
    fn feed_creators(&mut self, creators: &[Creator], cx: &mut Context<Self>) -> AnyElement {
        let heading = div()
            .w_full()
            .flex()
            .flex_col()
            .gap(px(2.0))
            .child(
                div()
                    .text_size(px(16.0))
                    .line_height(px(24.0))
                    .font(crate::theme::inter(FontWeight::SEMIBOLD))
                    .text_color(Theme::text_primary())
                    .child(s(crate::i18n::tr("home.featuredCreators"))),
            )
            .child(
                div()
                    .text_size(px(12.0))
                    .line_height(px(16.0))
                    .text_color(Theme::text_muted())
                    .child(s(crate::i18n::tr("home.featuredCreatorsDesc"))),
            );

        // Membership is resolved up front so the per-card borrow of `self` does not overlap with a
        // borrow of `self.data()` inside the mapping closure.
        let members: Vec<bool> = creators
            .iter()
            .map(|creator| {
                self.data()
                    .map(|data| data.guilds.iter().any(|guild| guild.id == creator.guild_id))
                    .unwrap_or(false)
            })
            .collect();

        let columns = ((self.feed_content_width() + 16.0) / 226.0).floor().max(1.0);
        let rows = (creators.len() as f32 / columns).ceil().max(1.0);

        let cards: Vec<AnyElement> = creators
            .iter()
            .zip(members)
            .map(|(creator, member)| self.feed_creator_card(creator, member, cx))
            .collect();

        div()
            .w_full()
            .flex()
            .flex_col()
            .gap(px(16.0))
            .child(heading)
            .child(
                div()
                    .w_full()
                    .grid()
                    .grid_cols(columns as u16)
                    .grid_rows(rows as u16)
                    .h(px(rows * 240.0 + (rows - 1.0) * 16.0))
                    .flex_none()
                    .gap_x(px(CARD_GAP))
                    .gap_y(px(16.0))
                    .children(cards),
            )
            .into_any_element()
    }

    fn feed_creator_card(&mut self, creator: &Creator, is_member: bool, cx: &mut Context<Self>) -> AnyElement {
        let hue = hue_of(&creator.name);
        let banner_from = banner_color(hue, 0.52, 0.34);
        let banner_to = banner_color((hue + 40) % 360, 0.46, 0.18);

        let mut banner = div()
            .w_full()
            .h(px(96.0))
            .flex_none()
            .rounded_tl(px(16.0))
            .rounded_tr(px(16.0))
            .relative()
            .bg(gpui::linear_gradient(
                135.0,
                gpui::linear_color_stop(banner_from, 0.0),
                gpui::linear_color_stop(banner_to, 1.0),
            ));
        if creator.is_live {
            banner = banner.child(
                div()
                    .absolute()
                    .top(px(12.0))
                    .left(px(12.0))
                    .h(px(23.0))
                    .px(px(8.0))
                    .flex()
                    .items_center()
                    .gap(px(6.0))
                    .rounded_full()
                    .bg(Theme::status_error())
                    .child(div().size(px(6.0)).rounded_full().bg(crate::theme::tw::white()))
                    .child(
                        div()
                            .text_size(px(10.0))
                            .line_height(px(15.0))
                            .font(crate::theme::inter(FontWeight::BOLD))
                            .text_color(crate::theme::tw::white())
                            .child(s(crate::i18n::tr("creatorPanel.liveBadge"))),
                    ),
            );
        }
        if let Some(platform) = &creator.platform {
            banner = banner.child(
                div()
                    .absolute()
                    .top(px(12.0))
                    .right(px(12.0))
                    .h(px(24.0))
                    .px(px(8.0))
                    .flex()
                    .items_center()
                    .gap(px(6.0))
                    .rounded_full()
                    .bg(alpha(Theme::surface_raised(), 0.8))
                    .child(icon(platform_icon(platform), 12.0, platform_color(platform)))
                    .child(
                        div()
                            .text_size(px(11.0))
                            .line_height(px(16.5))
                            .font(crate::theme::inter(FontWeight::MEDIUM))
                            .text_color(Theme::text_secondary())
                            .child(s(&capitalize(platform))),
                    ),
            );
        }

        // Avatar overlapping the banner edge (React `-mt-9`, Slint avatar at y 64).
        let avatar = div()
            .mt(px(-36.0))
            .flex_none()
            .relative()
            .size(px(64.0))
            .rounded_full()
            .child(self.feed_avatar(creator.avatar.as_deref(), &creator.name, 64.0, 16.0, cx))
            .child(
                div()
                    .absolute()
                    .inset(px(-4.0))
                    .rounded_full()
                    .border_4()
                    .border_color(Theme::surface_raised()),
            );
        let cta_label = if is_member {
            crate::i18n::tr("home.openServer")
        } else {
            crate::i18n::tr("home.joinServer")
        };

        let guild_id = creator.guild_id.clone();
        let keyboard_id = guild_id.clone();
        div()
            .id(SharedString::from(format!("feed-creator-{}", creator.guild_id)))
            // An explicit minimum prevents auto-sized fractional grid rows collapsing in Taffy.
            .min_h(px(240.0))
            .h(px(240.0))
            .focusable()
            .focus(|s| s.shadow(focus_ring()))
            .tab_index(0)
            .on_key_down(cx.listener(move |this, event: &gpui::KeyDownEvent, _, cx| {
                if matches!(event.keystroke.key.as_str(), "enter" | "space") {
                    cx.stop_propagation();
                    this.feed_open_guild(keyboard_id.clone(), cx);
                }
            }))
            .w_full()
            .flex_none()
            .rounded(px(16.0))
            .overflow_hidden()
            .border_1()
            .border_color(Theme::border_subtle())
            .bg(Theme::surface_raised())
            .cursor_pointer()
            .group("feed-creator")
            .hover(|style| style.bg(alpha(Theme::surface_overlay(), 0.5)))
            .flex()
            .flex_col()
            .child(banner)
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .px(px(16.0))
                    .pb(px(16.0))
                    .flex()
                    .flex_col()
                    .child(avatar)
                    .child(
                        div()
                            .w_full()
                            .mt(px(12.0))
                            .text_size(px(14.0))
                            .line_height(px(20.0))
                            .font(crate::theme::inter(FontWeight::SEMIBOLD))
                            .text_color(Theme::text_primary())
                            .truncate()
                            .child(s(&creator.name)),
                    )
                    .child(
                        div()
                            .mt(px(2.0))
                            .flex()
                            .items_center()
                            .gap(px(6.0))
                            .child(icon(
                                "icons/solar-users-group-rounded-bold.svg",
                                14.0,
                                Theme::text_muted(),
                            ))
                            .child(
                                div()
                                    .text_size(px(12.0))
                                    .line_height(px(16.0))
                                    .text_color(Theme::text_muted())
                                    .child(s(&format!(
                                        "{} {}",
                                        format_thousands(creator.member_count),
                                        crate::i18n::tr("home.members")
                                    ))),
                            ),
                    )
                    .child(
                        div()
                            .mt(px(16.0))
                            .h(px(32.0))
                            .w_full()
                            .flex()
                            .items_center()
                            .justify_center()
                            .gap(px(6.0))
                            .rounded(px(8.0))
                            .bg(Theme::surface_overlay())
                            .group_hover("feed-creator", |style| style.bg(Theme::interactive_hover()))
                            .child(
                                div()
                                    .text_size(px(12.0))
                                    .line_height(px(16.0))
                                    .font(crate::theme::inter(FontWeight::MEDIUM))
                                    .text_color(Theme::text_secondary())
                                    .group_hover("feed-creator", |s| s.text_color(Theme::text_primary()))
                                    .child(s(cta_label)),
                            )
                            .child(
                                icon("icons/lucide-arrow-up-right.svg", 14.0, Theme::text_secondary())
                                    .group_hover("feed-creator", |s| s.text_color(Theme::text_primary())),
                            ),
                    ),
            )
            .on_click(cx.listener(move |this, _, _, cx| this.feed_open_guild(guild_id.clone(), cx)))
            .into_any_element()
    }
}

/// Parses the `live` and `featured` sections of the creator-home payload (React `sectionData`).
fn parse_feed(response: &crate::rest::startup::StartupResponse) -> FeedData {
    let streams = response
        .sections
        .get("live")
        .map(|section| {
            serde_json::from_value::<LiveSection>(section.data.clone())
                .map(|s| s.creators.into_iter().map(Stream::from_live).collect())
                .unwrap_or_default()
        })
        .unwrap_or_default();
    let creators = response
        .sections
        .get("featured")
        .map(|section| {
            serde_json::from_value::<FeaturedSection>(section.data.clone())
                .map(|s| s.creators.into_iter().map(Creator::from_featured).collect())
                .unwrap_or_default()
        })
        .unwrap_or_default();
    FeedData { streams, creators }
}

#[derive(serde::Deserialize, Default)]
#[serde(default)]
struct LiveSection {
    creators: Vec<LiveCreator>,
}

#[derive(serde::Deserialize, Default)]
#[serde(default)]
struct FeaturedSection {
    creators: Vec<FeaturedCreator>,
}

/// Capitalizes the first letter (React `capitalize` class on platform labels).
fn capitalize(text: &str) -> String {
    let mut chars = text.chars();
    match chars.next() {
        Some(first) => first.to_uppercase().collect::<String>() + chars.as_str(),
        None => String::new(),
    }
}

/// Thousands-separated integer (React `toLocaleString`), using a plain comma grouping.
fn format_thousands(n: i64) -> String {
    let negative = n < 0;
    let digits = n.abs().to_string();
    let mut out = String::new();
    let len = digits.len();
    for (i, ch) in digits.chars().enumerate() {
        if i > 0 && (len - i) % 3 == 0 {
            out.push(',');
        }
        out.push(ch);
    }
    if negative {
        format!("-{out}")
    } else {
        out
    }
}
