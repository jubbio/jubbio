//! The emoji section of the picker (web `EmojiSection.tsx`): a 48px category sidebar, the search row
//! with the skin tone button, a virtualised grid of collapsible categories (recently used, the
//! servers' emojis, the nine Twemoji categories) and the preview bar.
use super::{prefs, sprites, sprites::SpriteEmoji};
use crate::{
    home::HomeView,
    input::{Edited, TextInput},
    theme::{alpha, Theme},
    ui::icon,
};
use gpui::{
    div, img, point, prelude::*, px, AnyElement, Bounds, Context, Corner, ElementId, Entity, FontWeight,
    Pixels, ScrollHandle, SharedString, Window,
};

use std::collections::HashSet;

const COLS: usize = 8;
const ROW_HEIGHT: f32 = 46.75;
const HEADER_HEIGHT: f32 = 36.0;
const DISPLAY_SIZE: f32 = 32.0;

const SKIN_TONES: [(&str, &str, u32); 6] = [
    ("", "chat.skinToneDefault", 0xFFCC4D),
    ("1F3FB", "chat.skinToneLight", 0xFADCBC),
    ("1F3FC", "chat.skinToneMediumLight", 0xE0BB95),
    ("1F3FD", "chat.skinToneMedium", 0xBF8F68),
    ("1F3FE", "chat.skinToneMediumDark", 0x9B643D),
    ("1F3FF", "chat.skinToneDark", 0x594539),
];

#[derive(Clone)]
pub(super) struct GuildEmojiItem {
    pub id: String,
    pub name: String,
    pub image_url: String,
    pub animated: bool,
    pub available: bool,
}

impl GuildEmojiItem {
    fn format(&self) -> String {
        format!("{}{}:{}>", if self.animated { "<a:" } else { "<:" }, self.name, self.id)
    }
}

struct GuildGroup {
    id: String,
    name: String,
    icon: Option<String>,
    emojis: Vec<GuildEmojiItem>,
}

#[derive(Clone)]
enum Hovered {
    Sprite(&'static SpriteEmoji),
    Guild { emoji: GuildEmojiItem, guild: Option<(String, Option<String>)> },
}

enum Row {
    Header { key: String, name: String, guild: Option<(Option<String>, String)> },
    Sprites(Vec<&'static SpriteEmoji>),
    Guild { emojis: Vec<GuildEmojiItem>, guild: Option<String> },
}

pub(crate) struct EmojiSection {
    pub search: Entity<TextInput>,
    pub query: String,
    active_category: String,
    skin_tone: String,
    collapsed: HashSet<String>,
    hovered: Option<Hovered>,
    scroll: ScrollHandle,
    sidebar_scroll: ScrollHandle,
    skin_open: bool,
    pending_scroll: Option<String>,
    recent: Vec<String>,
    recent_guild: Vec<String>,
    last_sidebar_target: String,
}

impl EmojiSection {
    pub(super) fn new(cx: &mut Context<HomeView>) -> Self {
        let prefs = prefs::load();
        let search = cx.new(|cx| {
            TextInput::new(crate::i18n::tr("chat.searchEmoji"), false, cx)
                .with_text_size(13.0)
                .with_colors(Theme::text_secondary(), Theme::text_muted())
                .with_placeholder_alpha(1.0)
        });
        cx.subscribe(&search, |this, input, _: &Edited, cx| {
            let text = input.read(cx).text().to_owned();
            if let Some(picker) = this.message_ui.emoji_picker.as_mut() {
                if picker.section.query != text {
                    picker.section.query = text;
                    picker.section.scroll.set_offset(point(px(0.0), px(0.0)));
                    cx.notify();
                }
            }
        })
        .detach();
        Self {
            search,
            query: String::new(),
            active_category: "recent".to_owned(),
            skin_tone: prefs.skin_tone,
            collapsed: prefs.collapsed,
            hovered: None,
            scroll: ScrollHandle::new(),
            sidebar_scroll: ScrollHandle::new(),
            skin_open: false,
            pending_scroll: None,
            recent: prefs.recent,
            recent_guild: prefs.recent_guild,
            last_sidebar_target: String::new(),
        }
    }
}

fn guild_item(id: &str, row: &serde_json::Value) -> Option<GuildEmojiItem> {
    let name = row["name"].as_str()?.to_owned();
    let animated = row["animated"].as_bool().unwrap_or(false);
    Some(GuildEmojiItem {
        id: id.to_owned(),
        image_url: row["image_url"]
            .as_str()
            .filter(|url| !url.is_empty())
            .map(str::to_owned)
            .unwrap_or_else(|| crate::chat::emoji::guild_emoji_url(id, animated)),
        name,
        animated,
        available: row["available"].as_bool().unwrap_or(true),
    })
}

impl HomeView {
    /// Web `ensureGuildEmojis` for the current server and every other one (3 at a time).
    pub(super) fn load_guild_emojis_for_picker(&mut self, current: Option<String>, cx: &mut Context<Self>) {
        let Some(data) = self.data() else { return };
        let session = data.session.clone();
        let mut ids: Vec<String> = current.into_iter().collect();
        for guild in &data.guilds {
            if !ids.contains(&guild.id) {
                ids.push(guild.id.clone());
            }
        }
        ids.retain(|id| !self.stores.guild_emojis.contains_key(id));
        if ids.is_empty() {
            return;
        }
        let queue = std::sync::Arc::new(std::sync::Mutex::new(ids));
        for _ in 0..3 {
            let (queue, session) = (queue.clone(), session.clone());
            let work = cx.background_spawn(async move {
                let Ok(api) = crate::app_api::AppApi::for_session(session, 0) else { return Vec::new() };
                let mut loaded = Vec::new();
                loop {
                    let Some(id) = queue.lock().ok().and_then(|mut queue| queue.pop()) else { break };
                    if let Ok(emojis) = crate::rest::emojis::list_guild_emojis(&api, &id) {
                        loaded.push((id, emojis));
                    }
                }
                loaded
            });
            cx.spawn(async move |this, cx| {
                let loaded = work.await;
                let _ = this.update(cx, |this, cx| {
                    for (guild, emojis) in loaded {
                        let entry = this.stores.guild_emojis.entry(guild).or_default();
                        for emoji in emojis {
                            if let Ok(value) = serde_json::to_value(&emoji) {
                                entry.insert(emoji.id.clone(), value);
                            }
                        }
                    }
                    cx.notify();
                });
            })
            .detach();
        }
    }

    pub(crate) fn has_nexus(&self) -> bool {
        let Some(subscription) = &self.stores.subscription else { return false };
        let slug = subscription["plan"]["slug"]
            .as_str()
            .or_else(|| subscription["plan_id"].as_str())
            .or_else(|| subscription["planId"].as_str())
            .unwrap_or("");
        if slug == "free" {
            return false;
        }
        match subscription["status"].as_str() {
            Some("active") => true,
            Some("cancelled") => subscription["current_period_end"]
                .as_str()
                .or_else(|| subscription["currentPeriodEnd"].as_str())
                .and_then(|end| chrono::DateTime::parse_from_rfc3339(end).ok())
                .is_some_and(|end| end > chrono::Utc::now()),
            _ => false,
        }
    }

    fn picker_guild_groups(&self, current: Option<&str>) -> Vec<GuildGroup> {
        let Some(data) = self.data() else { return Vec::new() };
        let group = |guild: &crate::app_api::GuildSummary| -> Option<GuildGroup> {
            let map = self.stores.guild_emojis.get(&guild.id)?;
            let mut emojis: Vec<GuildEmojiItem> = map.iter().filter_map(|(id, row)| guild_item(id, row)).collect();
            if emojis.is_empty() {
                return None;
            }
            emojis.sort_by(|a, b| a.name.cmp(&b.name));
            Some(GuildGroup { id: guild.id.clone(), name: guild.name.clone(), icon: guild.avatar_url.clone(), emojis })
        };
        let mut groups = Vec::new();
        if let Some(current) = current.and_then(|id| data.guilds.iter().find(|g| g.id == id)) {
            groups.extend(group(current));
        }
        for guild in &data.guilds {
            if Some(guild.id.as_str()) != current {
                groups.extend(group(guild));
            }
        }
        groups
    }

    pub(super) fn emoji_section(&mut self, width: f32, _height: f32, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let current_guild = self.message_ui.emoji_picker.as_ref().and_then(|p| p.guild.clone());
        let has_nexus = self.has_nexus();
        let groups = self.picker_guild_groups(current_guild.as_deref());
        let hidpi_sheet = self.scale_factor > 1.25;
        let _ = hidpi_sheet;
        let guild_lookup: std::collections::HashMap<String, GuildEmojiItem> = groups
            .iter()
            .flat_map(|g| g.emojis.iter().map(|e| (e.id.clone(), e.clone())))
            .collect();
        let emoji_guild: std::collections::HashMap<String, String> = groups
            .iter()
            .flat_map(|g| g.emojis.iter().map(|e| (e.id.clone(), g.id.clone())))
            .collect();
        let Some(picker) = self.message_ui.emoji_picker.as_mut() else { return div().into_any_element() };
        let allow_guild = true;
        let section = &mut picker.section;

        // ---- rows ----
        let recent_label = crate::i18n::tr("chat.recentlyUsed");
        let recent_sprites: Vec<&'static SpriteEmoji> = section.recent.iter().filter_map(|n| sprites::find_native(n)).collect();
        let recent_guild: Vec<GuildEmojiItem> = if allow_guild {
            section.recent_guild.iter().filter_map(|id| guild_lookup.get(id)).filter(|e| e.available).cloned().collect()
        } else {
            Vec::new()
        };
        let searching = !section.query.trim().is_empty();
        let mut rows: Vec<Row> = Vec::new();
        let mut offsets: Vec<(String, f32)> = Vec::new();
        let mut guild_span: Option<(f32, f32)> = None;
        let mut y = 0.0f32;
        let push_header = |rows: &mut Vec<Row>, y: &mut f32, key: String, name: String, guild: Option<(Option<String>, String)>| {
            rows.push(Row::Header { key, name, guild });
            *y += HEADER_HEIGHT;
        };
        if searching {
            let query = section.query.to_lowercase();
            let sprite_hits = sprites::search(&section.query);
            let guild_hits: Vec<GuildEmojiItem> = groups
                .iter()
                .flat_map(|g| g.emojis.iter())
                .filter(|e| e.name.to_lowercase().contains(&query) && e.available)
                .cloned()
                .collect();
            if !(sprite_hits.is_empty() && guild_hits.is_empty()) {
                offsets.push(("search".to_owned(), 0.0));
                push_header(&mut rows, &mut y, "search".into(), crate::i18n::tr("chat.searchResults").to_owned(), None);
                for chunk in guild_hits.chunks(COLS) {
                    rows.push(Row::Guild { emojis: chunk.to_vec(), guild: None });
                    y += ROW_HEIGHT;
                }
                for chunk in sprite_hits.chunks(COLS) {
                    rows.push(Row::Sprites(chunk.to_vec()));
                    y += ROW_HEIGHT;
                }
            }
        } else {
            if !recent_sprites.is_empty() || !recent_guild.is_empty() {
                offsets.push(("recent".to_owned(), y));
                push_header(&mut rows, &mut y, "recent".into(), recent_label.to_owned(), None);
                if !section.collapsed.contains("recent") {
                    for chunk in recent_guild.chunks(COLS) {
                        rows.push(Row::Guild { emojis: chunk.to_vec(), guild: None });
                        y += ROW_HEIGHT;
                    }
                    for chunk in recent_sprites.chunks(COLS) {
                        rows.push(Row::Sprites(chunk.to_vec()));
                        y += ROW_HEIGHT;
                    }
                }
            }
            for group in &groups {
                let key = format!("guild-{}", group.id);
                let start = y;
                if guild_span.is_none() {
                    guild_span = Some((start, start));
                }
                offsets.push((key.clone(), y));
                push_header(&mut rows, &mut y, key.clone(), group.name.clone(), Some((group.icon.clone(), group.name.chars().next().map(|c| c.to_uppercase().to_string()).unwrap_or_default())));
                if !section.collapsed.contains(&key) {
                    for chunk in group.emojis.chunks(COLS) {
                        rows.push(Row::Guild { emojis: chunk.to_vec(), guild: Some(group.id.clone()) });
                        y += ROW_HEIGHT;
                    }
                }
                if let Some(span) = guild_span.as_mut() {
                    span.1 = y;
                }
            }
            for category in sprites::categories() {
                offsets.push((category.key.to_owned(), y));
                push_header(&mut rows, &mut y, category.key.to_owned(), crate::i18n::tr(category.name).to_owned(), None);
                if !section.collapsed.contains(category.key) {
                    for chunk in category.emojis.chunks(COLS) {
                        rows.push(Row::Sprites(chunk.iter().collect()));
                        y += ROW_HEIGHT;
                    }
                }
            }
        }
        let total_height = y;

        // ---- scroll bookkeeping ----
        if let Some(key) = section.pending_scroll.take() {
            if let Some((_, offset)) = offsets.iter().find(|(k, _)| *k == key) {
                section.scroll.set_offset(point(px(0.0), px(-*offset)));
                section.active_category = key;
            }
        }
        let scroll_top = (-f32::from(section.scroll.offset().y)).max(0.0);
        if !searching {
            let mut current = "recent".to_owned();
            for (key, offset) in &offsets {
                if *offset <= scroll_top + 2.0 {
                    current = key.clone();
                } else {
                    break;
                }
            }
            section.active_category = current;
        }
        // Keep the active category button visible in the sidebar (web `scrollIntoView`).
        if !searching && section.last_sidebar_target != section.active_category {
            section.last_sidebar_target = section.active_category.clone();
        }
        let viewport_h = {
            let h = f32::from(section.scroll.bounds().size.height);
            if h > 1.0 { h } else { 300.0 }
        };
        let first = scroll_top - 5.0 * ROW_HEIGHT;
        let last = scroll_top + viewport_h + 5.0 * ROW_HEIGHT;

        let skin = section.skin_tone.clone();
        let active_category = section.active_category.clone();
        let collapsed = section.collapsed.clone();
        let hovered = section.hovered.clone();
        let search_input = section.search.clone();
        let scroll = section.scroll.clone();
        let sidebar_scroll = section.sidebar_scroll.clone();
        let skin_open = section.skin_open;
        let searching_empty = searching && rows.is_empty();

        let cell_w = (width - 2.0 - 48.0 - 1.0 - 12.0 - 4.0) / COLS as f32;

        // ---- sprite helper ----
        let sprite_el = |emoji: &SpriteEmoji, tone: &str, size: f32| -> AnyElement {
            let (x, y) = emoji.position(tone);
            match sprites::cell(x, y) {
                Some(image) => img(image).size(px(size)).into_any_element(),
                None => div().size(px(size)).into_any_element(),
            }
        };

        // ---- grid ----
        let mut grid = div().relative().w_full().h(px(total_height));
        if let Some((start, end)) = guild_span.filter(|(s, e)| *s >= 0.0 && e > s) {
            grid = grid.child(
                div()
                    .absolute()
                    .left(px(-4.0))
                    .right(px(-4.0))
                    .top(px(start - 4.0))
                    .h(px(end - start + 8.0))
                    .rounded(px(8.0))
                    .bg(alpha(Theme::accent_subtle(), 0.3)),
            );
        }
        let mut row_top = 0.0f32;
        for (index, row) in rows.iter().enumerate() {
            let height = if matches!(row, Row::Header { .. }) { HEADER_HEIGHT } else { ROW_HEIGHT };
            let top = row_top;
            row_top += height;
            if top + height < first || top > last {
                continue;
            }
            let line = div().absolute().left_0().top(px(top)).w_full().h(px(height));
            let element: AnyElement = match row {
                Row::Header { key, name, guild } => {
                    let is_collapsed = collapsed.contains(key);
                    let toggle = key.clone();
                    let lock = guild.is_some() && !has_nexus && Some(key.as_str()) != current_guild.as_ref().map(|id| format!("guild-{id}")).as_deref();
                    let mut head = div()
                        .id(ElementId::Name(SharedString::from(format!("emoji-head-{index}"))))
                        .w_full()
                        .h_full()
                        .flex()
                        .items_start()
                        .gap(px(8.0))
                        .pt(px(if is_collapsed { 6.0 } else { 12.0 }))
                        .pb(px(if is_collapsed { 6.0 } else { 4.0 }))
                        .cursor_pointer()
                        .child(
                            icon("icons/lucide-chevron-right.svg", 14.0, Theme::text_muted())
                                .mt(px(3.0))
                                .when(!is_collapsed, |i| i.with_transformation(gpui::Transformation::rotate(gpui::radians(std::f32::consts::FRAC_PI_2)))),
                        );
                    if let Some((icon_url, initial)) = guild {
                        let icon_el = match icon_url.as_deref().and_then(|url| self.images.get(url, 20, cx)) {
                            Some(image) => img(image).size(px(20.0)).rounded_full().into_any_element(),
                            None => div()
                                .size(px(20.0))
                                .flex_none()
                                .rounded_full()
                                .bg(Theme::surface_inset())
                                .flex()
                                .items_center()
                                .justify_center()
                                .text_size(px(10.0))
                                .text_color(Theme::text_secondary())
                                .child(SharedString::from(initial.clone()))
                                .into_any_element(),
                        };
                        head = head.child(icon_el);
                    }
                    head = head.child(
                        div()
                            .min_w_0()
                            .truncate()
                            .text_size(px(14.0))
                            .line_height(px(20.0))
                            .font(crate::theme::inter(FontWeight::MEDIUM))
                            .text_color(Theme::text_secondary())
                            .child(SharedString::from(name.clone())),
                    );
                    if lock {
                        head = head.child(
                            div()
                                .id(ElementId::Name(SharedString::from(format!("emoji-nexus-{index}"))))
                                .flex()
                                .items_center()
                                .gap(px(4.0))
                                .px(px(6.0))
                                .py(px(2.0))
                                .rounded_full()
                                .border_1()
                                .border_color(Theme::accent_border())
                                .bg(Theme::accent_subtle())
                                .text_size(px(10.0))
                                .font(crate::theme::inter(FontWeight::SEMIBOLD))
                                .text_color(Theme::accent_primary_text())
                                .child(icon("icons/solar-lock-bold-duotone.svg", 10.0, Theme::accent_primary_text()))
                                .child(crate::i18n::tr("appearance.unlockWithNexus"))
                                .on_click(cx.listener(|this, _, _, cx| {
                                    cx.stop_propagation();
                                    this.close_emoji_picker(cx);
                                    this.open_nexus_by_user(cx);
                                })),
                        );
                    }
                    head.on_click(cx.listener(move |this, _, _, cx| this.emoji_toggle_category(&toggle, cx))).into_any_element()
                }
                Row::Sprites(emojis) => {
                    let mut grid_row = div().flex().w_full();
                    for (i, emoji) in emojis.iter().copied().enumerate() {
                        let tone = skin.clone();
                        let (hover_emoji, click_emoji) = (emoji, emoji);
                        grid_row = grid_row.child(
                            div()
                                .id(ElementId::Name(SharedString::from(format!("emoji-{index}-{i}"))))
                                .size(px(cell_w))
                                .flex_none()
                                .flex()
                                .items_center()
                                .justify_center()
                                .rounded(px(6.0))
                                .cursor_pointer()
                                .hover(|s| s.bg(alpha(Theme::surface_inset(), 0.4)))
                                .child(sprite_el(emoji, &tone, DISPLAY_SIZE))
                                .on_hover(cx.listener(move |this, over: &bool, _, cx| {
                                    this.emoji_hover(over.then(|| Hovered::Sprite(hover_emoji)), cx)
                                }))
                                .on_click(cx.listener(move |this, _, _, cx| this.emoji_pick_sprite(click_emoji, cx))),
                        );
                    }
                    grid_row.into_any_element()
                }
                Row::Guild { emojis, guild } => {
                    let mut grid_row = div().flex().w_full().px(px(2.0));
                    for (i, emoji) in emojis.iter().enumerate() {
                        let owner = guild.clone().or_else(|| emoji_guild.get(&emoji.id).cloned());
                        let locked = !has_nexus && owner.is_some() && owner != current_guild;
                        let image = self.images.get(&emoji.image_url, 32, cx);
                        let (hover_emoji, click_emoji) = (emoji.clone(), emoji.clone());
                        let owner_info = owner.as_ref().and_then(|id| groups.iter().find(|g| g.id == *id)).map(|g| (g.name.clone(), g.icon.clone()));
                        grid_row = grid_row.child(
                            div()
                                .id(ElementId::Name(SharedString::from(format!("emoji-guild-{index}-{i}"))))
                                .size(px(cell_w - 4.0 / COLS as f32))
                                .flex_none()
                                .flex()
                                .items_center()
                                .justify_center()
                                .rounded(px(6.0))
                                .when(locked || !emoji.available, |d| d.opacity(if locked { 0.4 } else { 0.5 }))
                                .when(locked || emoji.available, |d| d.cursor_pointer().hover(|s| s.bg(alpha(Theme::surface_inset(), 0.4))))
                                .children(image.map(|image| img(image).size(px(32.0))))
                                .on_hover(cx.listener(move |this, over: &bool, _, cx| {
                                    this.emoji_hover(over.then(|| Hovered::Guild { emoji: hover_emoji.clone(), guild: owner_info.clone() }), cx)
                                }))
                                .on_click(cx.listener(move |this, _, _, cx| this.emoji_pick_guild(&click_emoji, locked, cx))),
                        );
                    }
                    grid_row.into_any_element()
                }
            };
            grid = grid.child(line.child(element));
        }

        // ---- sidebar ----
        let category_button = |id: String, key: String, active: bool, inner: AnyElement, cx: &mut Context<Self>| {
            div()
                .id(ElementId::Name(SharedString::from(id)))
                .w(px(48.0))
                .h(px(36.0))
                .flex_none()
                .flex()
                .items_center()
                .justify_center()
                .border_l_2()
                .border_color(if active { alpha(Theme::accent_primary(), 0.7) } else { gpui::transparent_black().into() })
                .cursor_pointer()
                .when(active, |d| d.bg(Theme::accent_subtle()))
                .when(!active, |d| d.hover(|s| s.bg(alpha(Theme::surface_inset(), 0.4))))
                .child(inner)
                .on_click(cx.listener(move |this, _, _, cx| this.emoji_scroll_to_category(&key, cx)))
        };
        let mut sidebar = div()
            .id("emoji-sidebar")
            .w(px(48.0))
            .h_full()
            .flex_none()
            .flex()
            .flex_col()
            .pb(px(8.0))
            .overflow_y_scroll()
            .track_scroll(&sidebar_scroll)
            .bg(alpha(Theme::surface_base(), 0.5))
            .border_r_1()
            .border_color(Theme::border_default());
        if !recent_sprites.is_empty() || !recent_guild.is_empty() {
            sidebar = sidebar.child(category_button(
                "emoji-cat-recent".into(),
                "recent".into(),
                active_category == "recent",
                div().text_size(px(18.0)).child("🕒").into_any_element(),
                cx,
            ));
        }
        for group in &groups {
            let key = format!("guild-{}", group.id);
            let face = match group.icon.as_deref().and_then(|url| self.images.get(url, 20, cx)) {
                Some(image) => img(image).size(px(20.0)).rounded_full().into_any_element(),
                None => div()
                    .size(px(20.0))
                    .rounded_full()
                    .bg(Theme::surface_inset())
                    .flex()
                    .items_center()
                    .justify_center()
                    .text_size(px(10.0))
                    .text_color(Theme::text_secondary())
                    .child(SharedString::from(group.name.chars().next().map(|c| c.to_uppercase().to_string()).unwrap_or_default()))
                    .into_any_element(),
            };
            sidebar = sidebar.child(category_button(format!("emoji-cat-{key}"), key.clone(), active_category == key, face, cx));
        }
        for category in sprites::categories() {
            let label = category.emojis.iter().find(|e| e.native == category.label);
            let face = match label {
                Some(emoji) => sprite_el(emoji, "", 22.0),
                None => div().text_size(px(18.0)).child(category.label).into_any_element(),
            };
            sidebar = sidebar.child(category_button(
                format!("emoji-cat-{}", category.key),
                category.key.to_owned(),
                active_category == category.key,
                face,
                cx,
            ));
        }

        // ---- search row ----
        let focused = search_input.read(cx).is_focused(window);
        let wave = sprites::find_native("👋");
        let skin_button = div()
            .id("emoji-skin-btn")
            .relative()
            .size(px(36.0))
            .flex_none()
            .flex()
            .items_center()
            .justify_center()
            .rounded(px(6.0))
            .border_1()
            .border_color(gpui::transparent_black())
            .bg(Theme::surface_overlay())
            .cursor_pointer()
            .hover(|s| s.border_color(Theme::border_default()))
            .child(match wave {
                Some(wave) => sprite_el(wave, &skin, 22.0),
                None => div().text_size(px(18.0)).child("👋").into_any_element(),
            })
            .child(crate::ui::anchor::surface_probe("emoji-skin-btn"))
            .on_click(cx.listener(|this, _, _, cx| {
                if let Some(picker) = this.message_ui.emoji_picker.as_mut() {
                    picker.section.skin_open = !picker.section.skin_open;
                    cx.notify();
                }
            }));
        let search_row = div()
            .flex_none()
            .p(px(12.0))
            .border_b_1()
            .border_color(Theme::border_default())
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.0))
                    .child(
                        div()
                            .flex_1()
                            .h(px(36.0))
                            .px(px(10.0))
                            .flex()
                            .items_center()
                            .gap(px(8.0))
                            .rounded(px(8.0))
                            .border_1()
                            .border_color(if focused { alpha(Theme::accent_primary(), 0.25) } else { Theme::border_subtle() })
                            .bg(alpha(Theme::surface_inset(), if focused { 0.4 } else { 0.3 }))
                            .child(icon("icons/solar-magnifer-bold-duotone.svg", 16.0, if focused { Theme::text_secondary() } else { Theme::text_muted() }))
                            .child(div().flex_1().min_w_0().child(search_input.clone())),
                    )
                    .child(skin_button),
            );

        // ---- scroll area ----
        let scroll_area: AnyElement = if searching_empty {
            div()
                .flex_1()
                .flex()
                .items_center()
                .justify_center()
                .text_color(Theme::text_tertiary())
                .child(crate::i18n::tr("chat.emojiNotFound"))
                .into_any_element()
        } else {
            div()
                .relative()
                .flex_1()
                .min_h_0()
                .child(
                    div()
                        .id("emoji-scroll")
                        .size_full()
                        .overflow_y_scroll()
                        .track_scroll(&scroll)
                        .pl(px(12.0))
                        .pr(px(4.0))
                        .child(grid),
                )
                .child(crate::ui::scrollbar::div_scrollbar("emoji-scrollbar", &scroll))
                .into_any_element()
        };

        // ---- preview bar ----
        let mut preview = div()
            .h(px(40.0))
            .flex_none()
            .flex()
            .items_center()
            .gap(px(8.0))
            .px(px(12.0))
            .border_t_1()
            .border_color(Theme::border_default())
            .bg(alpha(Theme::surface_base(), 0.5));
        preview = match &hovered {
            Some(Hovered::Sprite(emoji)) => preview
                .child(sprite_el(emoji, &skin, 28.0))
                .child(
                    div()
                        .ml(px(4.0))
                        .truncate()
                        .text_size(px(16.0))
                        .font(crate::theme::inter(FontWeight::MEDIUM))
                        .text_color(Theme::text_primary())
                        .child(SharedString::from(format!(":{}:", emoji.name))),
                ),
            Some(Hovered::Guild { emoji, guild }) => {
                let picture = self.images.get(&emoji.image_url, 28, cx);
                let mut bar = preview
                    .children(picture.map(|image| img(image).size(px(28.0))))
                    .child(
                        div()
                            .ml(px(4.0))
                            .truncate()
                            .text_size(px(16.0))
                            .font(crate::theme::inter(FontWeight::MEDIUM))
                            .text_color(Theme::text_primary())
                            .child(SharedString::from(format!(":{}:", emoji.name))),
                    );
                if let Some((name, icon_url)) = guild {
                    let face = match icon_url.as_deref().and_then(|url| self.images.get(url, 16, cx)) {
                        Some(image) => img(image).size(px(16.0)).rounded_full().into_any_element(),
                        None => div()
                            .size(px(16.0))
                            .rounded_full()
                            .bg(Theme::surface_inset())
                            .flex()
                            .items_center()
                            .justify_center()
                            .text_size(px(10.0))
                            .text_color(Theme::text_secondary())
                            .child(SharedString::from(name.chars().next().map(|c| c.to_uppercase().to_string()).unwrap_or_default()))
                            .into_any_element(),
                    };
                    bar = bar.child(
                        div()
                            .ml_auto()
                            .flex()
                            .items_center()
                            .gap(px(6.0))
                            .child(face)
                            .child(
                                div()
                                    .max_w(px(100.0))
                                    .truncate()
                                    .text_size(px(12.0))
                                    .text_color(Theme::text_tertiary())
                                    .child(SharedString::from(name.clone())),
                            ),
                    );
                }
                bar
            }
            None => preview.child(
                div()
                    .text_size(px(14.0))
                    .italic()
                    .text_color(Theme::text_muted())
                    .child(crate::i18n::tr("chat.hoverEmoji")),
            ),
        };

        // ---- skin tone popover ----
        let skin_popover = skin_open
            .then(|| crate::ui::anchor::bounds("emoji-skin-btn"))
            .flatten()
            .map(|bounds| {
                let view = cx.entity().downgrade();
                let mut tones = div()
                    .flex()
                    .gap(px(4.0))
                    .p(px(6.0))
                    .rounded(px(6.0))
                    .border_1()
                    .border_color(Theme::border_strong())
                    .bg(Theme::surface_overlay())
                    .shadow_md();
                for (modifier, key, color) in SKIN_TONES {
                    let label = crate::i18n::tr(key);
                    let active = skin == modifier;
                    let face = match wave {
                        Some(wave) => sprite_el(wave, modifier, 24.0),
                        None => div().size(px(20.0)).rounded_full().bg(gpui::rgb(color)).into_any_element(),
                    };
                    tones = tones.child(
                        div()
                            .id(ElementId::Name(SharedString::from(format!("skin-{label}"))))
                            .size(px(32.0))
                            .flex()
                            .items_center()
                            .justify_center()
                            .rounded(px(6.0))
                            .cursor_pointer()
                            .when(active, |d| d.border_2().border_color(alpha(Theme::accent_primary(), 0.7)))
                            .child(face)
                            .on_click(cx.listener(move |this, _, _, cx| this.emoji_set_skin_tone(modifier, cx))),
                    );
                }
                crate::ui::popover(point(bounds.right(), bounds.bottom() + px(4.0)))
                    .anchor(Corner::TopRight)
                    .bare()
                    .on_dismiss(move |window, cx| {
                        if bounds.contains(&window.mouse_position()) {
                            return;
                        }
                        let _ = view.update(cx, |this, cx| {
                            if let Some(picker) = this.message_ui.emoji_picker.as_mut() {
                                picker.section.skin_open = false;
                                cx.notify();
                            }
                        });
                    })
                    .child(tones)
            });

        let _ = (Bounds::<Pixels>::default(),);
        div()
            .size_full()
            .flex()
            .child(sidebar)
            .child(div().flex_1().min_w_0().flex().flex_col().child(search_row).child(scroll_area).child(preview))
            .children(skin_popover)
            .into_any_element()
    }

    fn emoji_hover(&mut self, hovered: Option<Hovered>, cx: &mut Context<Self>) {
        let Some(picker) = self.message_ui.emoji_picker.as_mut() else { return };
        let section = &mut picker.section;
        let placeholder = match &hovered {
            Some(Hovered::Sprite(emoji)) => format!(":{}:", emoji.name),
            Some(Hovered::Guild { emoji, .. }) => format!(":{}:", emoji.name),
            None => crate::i18n::tr("chat.searchEmoji").to_owned(),
        };
        section.hovered = hovered;
        let search = section.search.clone();
        search.update(cx, |input, cx| input.set_placeholder(placeholder, cx));
        cx.notify();
    }

    fn emoji_pick_sprite(&mut self, emoji: &'static SpriteEmoji, cx: &mut Context<Self>) {
        let Some(picker) = self.message_ui.emoji_picker.as_ref() else { return };
        let native = emoji.native_with_tone(&picker.section.skin_tone);
        prefs::add_recent(&native);
        self.emoji_picker_select(native, cx);
    }

    fn emoji_pick_guild(&mut self, emoji: &GuildEmojiItem, locked: bool, cx: &mut Context<Self>) {
        if locked {
            self.close_emoji_picker(cx);
            self.open_nexus_by_user(cx);
            return;
        }
        if !emoji.available {
            return;
        }
        prefs::add_recent_guild(&emoji.id);
        self.emoji_picker_select(emoji.format(), cx);
    }

    fn emoji_set_skin_tone(&mut self, tone: &str, cx: &mut Context<Self>) {
        if let Some(picker) = self.message_ui.emoji_picker.as_mut() {
            picker.section.skin_tone = tone.to_owned();
            picker.section.skin_open = false;
            prefs::save_skin_tone(tone);
            cx.notify();
        }
    }

    fn emoji_toggle_category(&mut self, key: &str, cx: &mut Context<Self>) {
        if let Some(picker) = self.message_ui.emoji_picker.as_mut() {
            let collapsed = &mut picker.section.collapsed;
            if !collapsed.remove(key) {
                collapsed.insert(key.to_owned());
            }
            prefs::save_collapsed(collapsed);
            cx.notify();
        }
    }

    /// Web `scrollToCategory`: expands a collapsed category, then scrolls to it.
    fn emoji_scroll_to_category(&mut self, key: &str, cx: &mut Context<Self>) {
        if let Some(picker) = self.message_ui.emoji_picker.as_mut() {
            let section = &mut picker.section;
            if section.collapsed.remove(key) {
                prefs::save_collapsed(&section.collapsed);
            }
            section.pending_scroll = Some(key.to_owned());
            cx.notify();
        }
    }
}
