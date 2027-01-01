//! The 72px server rail (web `ServerButton`, `GuildFolder`, `SortableServerList`; Slint client
//! `shell.slint` + `server_folders.rs`): servers and folders in the user's order, unread and mention
//! marks, voice badges, tooltips, the right-click menu and open/closed folders (remembered on disk).
use crate::home::{count_badge, initial, HomeView};
use crate::theme::Theme;
use crate::ui::{Menu, MenuEntry, SimpleTooltip};
use gpui::{
    div, img, prelude::*, px, AnyElement, AppContext, Context, ElementId, Entity, FontWeight, MouseButton, ObjectFit,
    Pixels, Point, Rgba, Window,
};
use serde_json::Value;
use std::collections::{HashMap, HashSet};
mod drag;
pub(crate) use drag::RailDrag;
mod menu;
mod tooltip;

// ---- remembering the open folders (localStorage `guild_folder_expanded_states`) ----

fn store_path(user: i64) -> Option<std::path::PathBuf> {
    Some(crate::platform::prefs_dir()?.join(format!("folders-{user}.json")))
}

pub fn load_expanded(user: i64) -> HashSet<String> {
    store_path(user)
        .and_then(|path| std::fs::read_to_string(path).ok())
        .and_then(|text| serde_json::from_str::<Vec<String>>(&text).ok())
        .map(|ids| ids.into_iter().collect())
        .unwrap_or_default()
}

fn save_expanded(user: i64, expanded: &HashSet<String>) {
    let Some(path) = store_path(user) else { return };
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let mut ids: Vec<&String> = expanded.iter().collect();
    ids.sort();
    if let Ok(text) = serde_json::to_string(&ids) {
        let _ = std::fs::write(path, text);
    }
}

// ---- the sorted list ----

struct Entry {
    folder: Option<String>,
    guild: Option<String>,
    position: String,
    children: Vec<String>,
}

fn text_of(value: &Value) -> Option<String> {
    match value {
        Value::String(text) if !text.is_empty() => Some(text.clone()),
        Value::Number(number) => Some(number.to_string()),
        _ => None,
    }
}

// Same fallback as the web READY handler for old snapshots.
fn rail_position(row: &Value) -> String {
    row["position"]
        .as_str()
        .filter(|s| !s.is_empty())
        .unwrap_or("a0")
        .to_owned()
}

/// `buildSidebarGuildList`: folders and free servers mixed by position, missing ones last.
fn sorted_list(stores: &crate::gw_stores::GatewayStores, ids: &[String]) -> Vec<Entry> {
    if stores.guild_positions.is_empty() {
        return ids
            .iter()
            .enumerate()
            .map(|(index, id)| Entry {
                folder: None,
                guild: Some(id.clone()),
                position: format!("a{index}"),
                children: Vec::new(),
            })
            .collect();
    }
    let members: HashSet<&String> = ids.iter().collect();
    let folders = &stores.guild_folders;
    let mut settings: Vec<(String, String, Option<String>)> = Vec::new();
    for row in stores.guild_positions.values() {
        let Some(guild) = text_of(&row["guild_id"]) else {
            continue;
        };
        if !members.contains(&guild) {
            continue;
        }
        let folder = text_of(&row["folder_id"]).filter(|folder| folders.contains_key(folder));
        settings.push((guild, rail_position(row), folder));
    }
    let mut entries: Vec<Entry> = Vec::new();
    for (folder_id, folder) in folders {
        let mut children: Vec<&(String, String, Option<String>)> = settings
            .iter()
            .filter(|setting| setting.2.as_deref() == Some(folder_id.as_str()))
            .collect();
        children.sort_by(|a, b| a.1.cmp(&b.1).then_with(|| a.0.cmp(&b.0)));
        entries.push(Entry {
            folder: Some(folder_id.clone()),
            guild: None,
            position: rail_position(folder),
            children: children.iter().map(|child| child.0.clone()).collect(),
        });
    }
    for (guild, position, folder) in &settings {
        if folder.is_none() {
            entries.push(Entry {
                folder: None,
                guild: Some(guild.clone()),
                position: position.clone(),
                children: Vec::new(),
            });
        }
    }
    // Equal positions are valid. Match the web rail: folders first, then ID, never HashMap order.
    entries.sort_by(|a, b| {
        a.position
            .cmp(&b.position)
            .then_with(|| a.guild.cmp(&b.guild))
            .then_with(|| a.folder.cmp(&b.folder))
    });
    let mut shown: HashSet<String> = entries
        .iter()
        .flat_map(|entry| {
            entry
                .guild
                .iter()
                .chain(entry.children.iter())
                .cloned()
                .collect::<Vec<_>>()
        })
        .collect();
    for id in ids {
        if shown.insert(id.clone()) {
            entries.push(Entry {
                folder: None,
                guild: Some(id.clone()),
                position: String::new(),
                children: Vec::new(),
            });
        }
    }
    entries
}

#[cfg(test)]
#[test]
fn tied_rail_positions_preserve_folders_previews_and_free_servers() {
    use serde_json::json;

    let ids: Vec<_> = (1..=6).map(|i| i.to_string()).collect();
    for reversed in [false, true] {
        let mut stores = crate::gw_stores::GatewayStores::default();
        let mut folders = [("90", json!({})), ("91", json!({"position": "a0"}))];
        let mut settings = [
            ("1", Some("91"), "a0"),
            ("2", Some("90"), "a0"),
            ("3", Some("90"), "a0"),
            ("4", None, ""),
            ("5", None, "a0"),
            ("6", None, "Zz"),
        ];
        if reversed {
            folders.reverse();
            settings.reverse();
        }
        for (id, folder) in folders {
            stores.guild_folders.insert(id.into(), folder);
        }
        for (id, folder, position) in settings {
            stores.guild_positions.insert(
                id.into(),
                json!({"guild_id": id, "folder_id": folder, "position": position}),
            );
        }

        let entries = sorted_list(&stores, &ids);
        let order: Vec<_> = entries
            .iter()
            .map(|e| e.folder.as_deref().or(e.guild.as_deref()).unwrap())
            .collect();
        assert_eq!(order, ["6", "90", "91", "4", "5"]);
        assert_eq!(entries[1].children, ["2", "3"]);
        assert_eq!(entries[2].children, ["1"]);
    }
}

// ---- rows ----

/// The marks of a server: unread messages, mentions and the voice badge (0 none, 1 voice, 2 video, 3 screen).
#[derive(Clone, Copy, Default)]
pub(crate) struct Marks {
    unread: bool,
    mentions: u64,
    voice: i32,
}

pub(crate) enum Row {
    Home {
        mentions: u64,
    },
    Server {
        index: usize,
        tint: Option<Rgba>,
        marks: Marks,
        name: String,
        avatar: Option<String>,
        tip: Vec<String>,
    },
    Folder {
        id: String,
        color: Rgba,
        expanded: bool,
        previews: Vec<(Option<String>, String)>,
        marks: Marks,
        tip: Vec<String>,
    },
}

fn color_of(folder: &Value) -> Rgba {
    gpui::rgb(
        folder["color"]
            .as_i64()
            .map_or(0x6366f1, |value| (value & 0xffffff) as u32),
    )
}

fn voice_badge(users: &[&Value]) -> i32 {
    if users.is_empty() {
        0
    } else if users.iter().any(|user| user["is_streaming"].as_bool() == Some(true)) {
        3
    } else if users
        .iter()
        .any(|user| user["is_video_enabled"].as_bool() == Some(true))
    {
        2
    } else {
        1
    }
}

impl HomeView {
    fn marks_of(&self, guild: &str) -> Marks {
        let read = self.display_unread().guild(guild);
        // A muted server hides its unread count; its mentions still count.
        let muted = self
            .display_stores()
            .guild_notifications
            .get(guild)
            .is_some_and(|row| row["muted"].as_bool() == Some(true));
        let users = self.visible_voice_users(guild);
        Marks {
            unread: !muted && read.unread > 0,
            mentions: read.mentions,
            voice: voice_badge(&users),
        }
    }

    fn server_tip(&self, index: usize) -> Vec<String> {
        let Some(guild) = self.display_guilds().get(index) else {
            return Vec::new();
        };
        let mut lines = vec![guild.name.clone()];
        if let Some(count) = guild.member_count.filter(|count| *count > 0) {
            let short = if count >= 1_000_000 {
                format!("{:.1}M", count as f64 / 1_000_000.0)
            } else if count >= 1_000 {
                format!("{:.1}K", count as f64 / 1_000.0)
            } else {
                count.to_string()
            };
            lines.push(format!("{short} {}", crate::i18n::tr("discover.members")));
        }
        let people = self.stores.voice_states.get(&guild.id).map_or(0, |map| map.len());
        if people > 0 {
            lines.push(format!("♪ {people}"));
        }
        lines
    }

    fn rail_entries(&self) -> Vec<Entry> {
        let mut seen = HashSet::new();
        let ids: Vec<_> = self.display_guilds().iter().map(|guild| guild.id.clone())
            .filter(|id| !id.trim().is_empty() && seen.insert(id.clone())).collect();
        sorted_list(self.display_stores(), &ids)
    }

    /// The rows with the folders open as `expanded` says (the overlay keeps its own open folders).
    pub(crate) fn rail_rows_with(&self, expanded_folders: &HashSet<String>) -> Vec<Row> {
        let guilds = self.display_guilds();
        let index_of: HashMap<&str, usize> = guilds
            .iter()
            .enumerate()
            .map(|(index, guild)| (guild.id.as_str(), index))
            .collect();
        let mut rows = vec![Row::Home {
            mentions: self.display_unread().direct(),
        }];
        let stores = self.display_stores();
        let folders = &stores.guild_folders;
        let mut entries = self.rail_entries();
        self.rail_drag.project(&mut entries);
        for entry in entries {
            if let Some(guild) = &entry.guild {
                if let Some(&index) = index_of.get(guild.as_str()) {
                    let guild = &guilds[index];
                    rows.push(Row::Server {
                        index,
                        tint: None,
                        marks: self.marks_of(&guild.id),
                        name: guild.name.clone(),
                        avatar: guild.avatar_url.clone(),
                        tip: self.server_tip(index),
                    });
                }
                continue;
            }
            let Some(folder_id) = &entry.folder else { continue };
            let folder = folders.get(folder_id).cloned().unwrap_or(Value::Null);
            let color = color_of(&folder);
            let expanded = expanded_folders.contains(folder_id);
            let members: Vec<usize> = entry
                .children
                .iter()
                .filter_map(|child| index_of.get(child.as_str()).copied())
                .collect();
            let mut total = Marks::default();
            for &child in &members {
                let marks = self.marks_of(&guilds[child].id);
                total.unread |= marks.unread;
                total.mentions += marks.mentions;
                total.voice = total.voice.max(marks.voice);
            }
            let name = folder["name"].as_str().unwrap_or_default().to_owned();
            let previews = members
                .iter()
                .take(4)
                .map(|&child| (guilds[child].avatar_url.clone(), guilds[child].name.clone()))
                .collect();
            // Open folders show their servers instead of a badge.
            let shown = if expanded { Marks::default() } else { total };
            rows.push(Row::Folder {
                id: folder_id.clone(),
                color,
                expanded,
                previews,
                marks: shown,
                tip: vec![name],
            });
            if expanded {
                for &child in &members {
                    let guild = &guilds[child];
                    rows.push(Row::Server {
                        index: child,
                        tint: Some(color),
                        marks: self.marks_of(&guild.id),
                        name: guild.name.clone(),
                        avatar: guild.avatar_url.clone(),
                        tip: self.server_tip(child),
                    });
                }
            }
        }
        rows
    }

    fn toggle_folder(&mut self, id: &str, cx: &mut Context<Self>) {
        if !self.expanded.remove(id) {
            self.expanded.insert(id.to_owned());
        }
        if let Some(user) = self.data().filter(|_| self.bench.is_none()).map(|data| data.me.id) {
            save_expanded(user, &self.expanded);
        }
        self.refresh_rail(cx);
    }

    /// The tiles of the navigation in order: home, servers and folders. An open folder's tile and its
    /// servers share one tinted group. `horizontal` lays them out for the bottom bar.
    fn rail_items(&mut self, horizontal: bool, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let rows = self.rail_rows_with(self.display_expanded());
        let target = self.rail_drag.begin_layout(horizontal);
        let mut out: Vec<AnyElement> = Vec::new();
        let mut rows = rows.into_iter().enumerate().peekable();
        while let Some((slot, row)) = rows.next() {
            let (id, tile) = match row {
                Row::Home { mentions } => {
                    out.push(self.tile(slot, None, "J".into(), None, Marks { mentions, ..Default::default() },
                        vec![crate::i18n::tr("nav.home").to_owned()], horizontal, cx));
                    continue;
                }
                Row::Server { index, marks, name, avatar, tip, .. } => {
                    let id = self.display_guilds()[index].id.clone();
                    let tile = self.tile(slot, Some(index), name, avatar, marks, tip, horizontal, cx);
                    let tile = self.rail_drag.sortable(&id, false, None, tile, cx);
                    (id, tile)
                }
                Row::Folder { id, color, expanded, previews, marks, tip } => {
                    let tile = self.folder_tile(slot, &id, color, expanded, previews, marks, tip, horizontal, cx);
                    let mut tile = self.rail_drag.sortable(&id, true, None, tile, cx);
                    if expanded {
                        let moving = self.rail_drag.moving(&id);
                        let mut children = Vec::new();
                        while let Some((slot, Row::Server { index, name, avatar, marks, tip, .. })) =
                            rows.next_if(|(_, row)| matches!(row, Row::Server { tint: Some(_), .. }))
                        {
                            if moving { continue; }
                            let guild = self.display_guilds()[index].id.clone();
                            let child = self.tile(slot, Some(index), name, avatar, marks, tip, horizontal, cx);
                            children.push(self.rail_drag.sortable(&guild, false, Some(&id), child, cx));
                        }
                        if !moving {
                            let frame = div().flex_none().flex().items_center().gap(px(6.0))
                                .rounded(px(12.0)).bg(Rgba { a: 0.125, ..color }).child(tile).children(children);
                            tile = if horizontal {
                                frame.h(px(52.0)).px(px(4.0))
                            } else {
                                frame.w(px(52.0)).py(px(4.0)).flex_col()
                            }.into_any_element();
                        }
                    }
                    (id, tile)
                }
            };
            drag::push_item(&mut out, tile, &id, target.as_ref(), horizontal);
        }
        out
    }

    /// The conversations with unread messages as tiles (UnreadDMCard).
    fn unread_dm_tiles(&mut self, horizontal: bool, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let unread: Vec<(usize, String, Option<String>, u64, String)> = self
            .display_dms()
            .iter()
            .enumerate()
            .filter_map(|(index, dm)| {
                let count = self.display_unread().channel(&dm.channel_id).unread;
                (count > 0).then(|| {
                    let avatar = if dm.is_group {
                        dm.icon.clone()
                    } else {
                        dm.participant.as_ref().and_then(|user| user.avatar_url.clone())
                    };
                    (index, crate::home::dm_title(dm), avatar, count, dm.channel_id.clone())
                })
            })
            .collect();
        let (cell_w, cell_h, tile_x, tile_y) = if horizontal {
            (44.0, 64.0, 0.0, 10.0)
        } else {
            (72.0, 44.0, 14.0, 0.0)
        };
        let mut tiles = Vec::new();
        for (index, name, avatar, count, channel) in unread {
            let k = 1.0_f32;
            let playing = crate::ui::gif::hovered(&format!("nav-dm-{index}"));
            let face = match avatar
                .as_deref()
                .and_then(|url| self.images.get_playing(url, 44, playing, cx))
            {
                Some(picture) => crate::media::picture(picture, format!("dm-pic-{index}"))
                    .size_full()
                    .object_fit(ObjectFit::Cover)
                    .rounded(px(12.0 * k))
                    .into_any_element(),
                None => div()
                    .size_full()
                    .flex()
                    .items_center()
                    .justify_center()
                    .text_size(px(14.0 * k))
                    .font(crate::theme::inter(FontWeight::MEDIUM))
                    .child(initial(&name))
                    .into_any_element(),
            };
            tiles.push(
                div()
                    .id(ElementId::Integer(20_000 + index as u64))
                    .relative()
                    .w(px(cell_w))
                    .h(px(cell_h))
                    .flex_none()
                    .child(
                        div()
                            .id(ElementId::Name(format!("dm-face-{index}").into()))
                            .absolute()
                            .left(px(tile_x + 22.0 * (1.0 - k)))
                            .top(px(tile_y + 22.0 * (1.0 - k)))
                            .size(px(44.0 * k))
                            .overflow_hidden()
                            .rounded(px(12.0 * k))
                            .bg(Theme::surface_inset())
                            .hover(|style| style.bg(Theme::interactive_active()))
                            .cursor_pointer()
                            .child(face),
                    )
                    .child(
                        div()
                            .absolute()
                            .left(px(tile_x + 28.0))
                            .top(px(tile_y - 4.0))
                            .child(count_badge(count, Theme::surface_raised())),
                    )
                    .simple_tooltip_at(
                        format!("nav-dm-{index}"),
                        [name],
                        if horizontal {
                            crate::ui::Side::Top
                        } else {
                            crate::ui::Side::Right
                        },
                    )
                    .press_scale(true)
                    .when(self.startup_shell(), |tile| {
                        tile.child(self.startup_target(crate::navigation::Route::Dm(channel.clone()), cx))
                    })
                    .on_mouse_down(MouseButton::Right, cx.listener(move |this, event: &gpui::MouseDownEvent, window, cx| {
                        cx.stop_propagation();
                        this.open_dm_card_menu(&channel, event.position, window, cx);
                    }))
                    .on_click(cx.listener(move |this, _, _, cx| this.open_dm_by_user(index, cx)))
                    .into_any_element(),
            );
        }
        tiles
    }

    /// `NavTile`: a 44px rounded tile with an icon (accent when active). Used for discover, store and
    /// create server.
    #[allow(clippy::too_many_arguments)]
    fn nav_tile(
        &self,
        id: &'static str,
        icon_path: &'static str,
        active_icon_path: &'static str,
        active: bool,
        label: &'static str,
        horizontal: bool,
        on_click: impl Fn(&mut Self, &mut Window, &mut Context<Self>) + 'static,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let (cell_w, cell_h, tile_x, tile_y) = if horizontal {
            (44.0, 64.0, 0.0, 10.0)
        } else {
            (72.0, 44.0, 14.0, 0.0)
        };
        let k = 1.0_f32;
        div()
            .id(id)
            .relative()
            .w(px(cell_w))
            .h(px(cell_h))
            .flex_none()
            .child(
                div()
                    .id(ElementId::Name(format!("nav-face-{id}").into()))
                    .absolute()
                    .left(px(tile_x + 22.0 * (1.0 - k)))
                    .top(px(tile_y + 22.0 * (1.0 - k)))
                    .size(px(44.0 * k))
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded(px(12.0 * k))
                    .cursor_pointer()
                    .bg(if active {
                        Theme::accent_primary()
                    } else {
                        Theme::surface_inset()
                    })
                    .when(!active, |t| {
                        t.hover(|s| s.bg(Theme::interactive_active()))
                    })
                    .children(match id {
                        "nav-discover" => self.tour_probe(crate::app_tour::Target::Discover),
                        "nav-create-server" if self.data().is_some_and(|data| data.guilds.is_empty()) =>
                            self.tour_probe(crate::app_tour::Target::Servers),
                        _ => None,
                    })
                    .child(crate::ui::icon(
                        if active { active_icon_path } else { icon_path },
                        24.0 * k,
                        if active {
                            Theme::on_accent_button()
                        } else {
                            Theme::text_primary()
                        },
                    )),
            )
            .simple_tooltip_at(
                format!("nav-{id}"),
                [label],
                if horizontal {
                    crate::ui::Side::Top
                } else {
                    crate::ui::Side::Right
                },
            )
            .press_scale(true)
            .on_click(cx.listener(move |this, _, window, cx| on_click(this, window, cx)))
            .into_any_element()
    }

    /// Between home and the servers: unread conversations, discover, store and create server.
    fn nav_extras(&mut self, horizontal: bool, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let mut out = self.unread_dm_tiles(horizontal, cx);
        out.push(self.nav_tile(
            "nav-discover",
            "icons/solar-compass-line-duotone.svg",
            "icons/solar-compass-bold-duotone.svg",
            self.discover.is_some(),
            crate::i18n::tr("nav.discover"),
            horizontal,
            |this, _, cx| this.open_discover_by_user(cx),
            cx,
        ));
        out.push(self.nav_tile(
            "nav-store",
            "icons/solar-shop-line-duotone.svg",
            "icons/solar-shop-bold-duotone.svg",
            self.store.is_some(),
            crate::i18n::tr("nav.store"),
            horizontal,
            |this, _, cx| this.open_store_by_user(cx),
            cx,
        ));
        // Create server: opens the add-server dialog (`create_server.rs`).
        out.push(self.nav_tile(
            "nav-create-server",
            "icons/lucide-plus.svg",
            "icons/lucide-plus.svg",
            false,
            crate::i18n::tr("nav.createServer"),
            horizontal,
            |this, _, cx| this.open_create_server(cx),
            cx,
        ));
        out
    }

    /// Vertical navigation: the 72px rail (BottomNavigationBar vertical column).
    pub fn rail(&mut self, cx: &mut Context<Self>) -> impl IntoElement {
        let mut items = self.rail_items(false, cx).into_iter();
        let home = items.next();
        let extras = self.nav_extras(false, cx);
        let rest: Vec<AnyElement> = items.collect();
        div()
            .id("rail")
            .w(px(72.0))
            .h_full()
            .flex_none()
            .flex()
            .flex_col()
            .items_center()
            .gap(px(6.0))
            .pt(px(6.0))
            // BottomNavigationBar: pb-28 / pb-52 keeps the final server clear of the floating HUD.
            .pb(px(if self.voice.status == crate::voice::VoiceStatus::Joined {
                208.0
            } else {
                112.0
            }))
            .bg(Theme::surface_base())
            .overflow_y_scroll()
            .track_scroll(&self.rail_scroll)
            .children(home)
            .children(extras)
            .when(!rest.is_empty(), |column| {
                column.child(
                    div()
                        .w(px(32.0))
                        .h(px(1.0))
                        .flex_none()
                        .my(px(6.0))
                        .bg(Theme::surface_inset()),
                )
            })
            .children(self.server_list(rest, false))
            // SortableServerList's dashed "create folder" tile
            .child(
                div()
                    .id("rail-create-folder")
                    .flex_none()
                    .size(px(44.0))
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded(px(16.0))
                    .bg(crate::theme::alpha(Theme::surface_overlay(), 0.5))
                    .border_1()
                    .border_dashed()
                    .border_color(Theme::border_default())
                    .cursor_pointer()
                    .hover(|s| s.bg(crate::theme::alpha(Theme::surface_inset(), 0.5)))
                    .simple_tooltip_at("rail-create-folder-tip", [crate::i18n::tr("server.createFolder")], crate::ui::Side::Right)
                    .child(crate::ui::icon("icons/lucide-folder-plus.svg", 20.0, Theme::text_tertiary()))
                    .on_click(cx.listener(|this, _, window, cx| this.open_folder_modal(None, Some(window), cx))),
            )
    }

    /// Horizontal navigation: the strip of tiles in the middle of the bottom bar. The first tile is
    /// home, then the unread conversations, discover, store, create server, a divider, and the
    /// servers (scrolls sideways).
    pub fn rail_strip(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let mut items = self.rail_items(true, cx).into_iter();
        let home = items.next();
        let extras = self.nav_extras(true, cx);
        let rest: Vec<AnyElement> = items.collect();
        div()
            .id("nav-strip")
            .max_w_full()
            .h_full()
            .flex()
            .items_center()
            .gap(px(6.0))
            .overflow_x_scroll()
            .track_scroll(&self.rail_scroll)
            .children(home)
            .children(extras)
            .when(!rest.is_empty(), |row| {
                row.child(
                    div()
                        .w(px(1.0))
                        .h(px(32.0))
                        .flex_none()
                        .mx(px(6.0))
                        .bg(Theme::surface_inset()),
                )
            })
            .children(self.server_list(rest, true))
            .into_any_element()
    }

    /// The servers and folders of the rail / strip. During the tour's servers step they are wrapped
    /// together so the spotlight covers the whole list (web `[data-tour="server-list"]`).
    fn server_list(&self, rest: Vec<AnyElement>, horizontal: bool) -> Vec<AnyElement> {
        let probe = (!rest.is_empty()).then(|| self.tour_probe(crate::app_tour::Target::Servers)).flatten();
        let Some(probe) = probe else {
            return rest;
        };
        let list = div().relative().flex_none().flex().items_center().gap(px(6.0));
        let list = if horizontal { list.h_full() } else { list.w_full().flex_col() };
        vec![list.children(rest).child(probe).into_any_element()]
    }

    /// One server (or the home) tile. Vertical: 72x44 cell, indicator pill at the left edge. Horizontal
    /// (bottom bar): 44x64 cell, tile 10px from the top, indicator pill under it.
    #[allow(clippy::too_many_arguments)]
    fn tile(
        &mut self,
        slot: usize,
        index: Option<usize>,
        name: String,
        avatar: Option<String>,
        marks: Marks,
        tip: Vec<String>,
        horizontal: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let rich_tip = index.filter(|_| !self.startup_shell()).and_then(|i| self.server_tooltip(i, slot, cx));
        let guild = index.and_then(|i| self.display_guilds().get(i));
        let pending = guild.filter(|_| self.startup_shell())
            .map(|g| crate::navigation::Route::Guild(g.id.clone(), None));
        let live=guild.is_some_and(|g|g.is_live==Some(true));
        let timeout=guild.is_some_and(|g|self.stores.member_timeouts.get(&g.id).is_some_and(|t|t.until>chrono::Utc::now().timestamp().max(0) as u64));
        // Feed and Nexus are opened from the Home sidebar.
        let in_home = matches!(
            self.active_route(),
            crate::navigation::Route::Home
                | crate::navigation::Route::Friends
                | crate::navigation::Route::Dm(_)
                | crate::navigation::Route::Feed
                | crate::navigation::Route::Nexus
        );
        let active = self.selected == index
            && self.server.is_some() == index.is_some()
            && (index.is_some() || in_home);
        // The corner radius never changes with the active state; only the pill/badge does.
        let radius = 12.0;
        let pill = if active {
            32.0
        } else if marks.unread {
            8.0
        } else {
            0.0
        };
        let home_horizontal = slot == 0;
        let k = 1.0_f32;
        let face: AnyElement = if home_horizontal {
            crate::ui::icon(
                if active {
                    "icons/solar-home-2-bold-duotone.svg"
                } else {
                    "icons/solar-home-2-line-duotone.svg"
                },
                24.0 * k,
                if active {
                    Theme::on_accent_button()
                } else {
                    Theme::text_primary()
                },
            )
            .into_any_element()
        } else if slot == 0 {
            div()
                .size_full()
                .flex()
                .items_center()
                .justify_center()
                .text_size(px(14.0 * k))
                .font_weight(FontWeight::BOLD)
                .child("J")
                .into_any_element()
        } else {
            let playing = crate::ui::gif::hovered(&format!("rail-tile-{slot}"));
            match avatar
                .as_deref()
                .and_then(|url| self.images.get_playing(url, 44, playing, cx))
            {
                Some(picture) => crate::media::picture(picture, format!("rail-pic-{slot}"))
                    .size_full()
                    .object_fit(ObjectFit::Cover)
                    .rounded(px(radius * k))
                    .into_any_element(),
                None => div()
                    .size_full()
                    .flex()
                    .items_center()
                    .justify_center()
                    .text_size(px(12.0 * k))
                    .font_weight(FontWeight::BOLD)
                    .child(initial(&name))
                    .into_any_element(),
            }
        };
        let target = index;
        // geometry of the two layouts
        let (cell_w, cell_h, tile_x, tile_y) = if horizontal {
            (44.0, 64.0, 0.0, 10.0)
        } else {
            (72.0, 44.0, 14.0, 0.0)
        };
        let background = if home_horizontal && active {
            Theme::accent_primary()
        } else if active {
            Theme::interactive_active()
        } else {
            Theme::surface_inset()
        };
        div()
            .id(ElementId::Integer(slot as u64))
            .relative()
            .w(px(cell_w))
            .h(px(cell_h))
            .flex_none()
            .child(if horizontal {
                crate::ui::GuildUnreadIndicator::bar(pill).at_bottom(58.0, cell_w / 2.0)
            } else {
                crate::ui::GuildUnreadIndicator::bar(pill).at_left(0.0, 22.0)
            })
            .child(
                div()
                    .id(ElementId::Name(format!("tile-face-{slot}").into()))
                    .debug_selector(|| format!("tile-face-{slot}"))
                    .absolute()
                    .left(px(tile_x + 22.0 * (1.0 - k)))
                    .top(px(tile_y + 22.0 * (1.0 - k)))
                    .size(px(44.0 * k))
                    .overflow_hidden()
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded(px(radius * k))
                    .bg(background)
                    .cursor_pointer()
                    .children(index.is_none().then(|| self.tour_probe(crate::app_tour::Target::Home)).flatten())
                    .child(face),
            )
            .when(marks.voice > 0, |tile| {
                // React: voice media is top-right; mentions are bottom-right.
                tile.child(
                    div()
                        .absolute()
                        .left(px(tile_x + 28.0))
                        .top(px(tile_y - 4.0))
                        .child(voice_mark(marks.voice)),
                )
            })
            .when(marks.mentions > 0, |tile| {
                // Match ServerButton's bottom-right mention badge.
                tile.child(
                    div()
                        .absolute()
                        .left(px(tile_x + 28.0))
                        .top(px(if slot == 0 {tile_y - 4.0} else {tile_y + 28.0}))
                        .child(crate::ui::UnreadBadge::mention(marks.mentions)),
                )
            })
            .when(timeout,|tile|tile.child(div().absolute().left(px(tile_x-6.0)).top(px(tile_y-4.0)).size(px(20.0)).rounded_full().shadow_lg().border_2().border_color(Theme::surface_base()).bg(crate::theme::tw::amber_400()).flex().items_center().justify_center().child(crate::ui::icon("icons/server-timeout.svg",14.0,crate::theme::tw::black()))))
            .when(live&&marks.mentions==0,|tile|tile.child(div().absolute().left(px(tile_x-6.0)).top(px(tile_y+32.0)).h(px(16.0)).px(px(4.0)).rounded_full().border_2().border_color(Theme::surface_base()).bg(gpui::rgb(0xdc2626)).flex().items_center().gap(px(2.0)).child(div().size(px(4.0)).rounded_full().bg(crate::theme::tw::white())).child(div().text_size(px(7.0)).line_height(px(10.0)).font(crate::theme::inter(FontWeight::BOLD)).text_color(crate::theme::tw::white()).child(crate::i18n::tr("creatorPanel.liveBadge")))))
            .map(|tile| {
                let side=if horizontal{crate::ui::Side::Top}else{crate::ui::Side::Right};
                match rich_tip {Some((title,label))=>tile.rich_tooltip(format!("rail-tile-{slot}"),title,side,label),None=>tile.simple_tooltip_at(format!("rail-tile-{slot}"),tip.clone(),side)}
            })
            .press_scale(true)
            .children(pending.map(|route| self.startup_target(route, cx)))
            .on_click(cx.listener(move |this, _, _, cx| match target {
                None => this.open_home_by_user(cx),
                Some(_) => this.select_by_user(target, cx),
            }))
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(move |this, event: &gpui::MouseDownEvent, window, cx| {
                    if let Some(index) = target {
                        // Keep focus on the menu instead of the sortable tile during event bubbling.
                        window.prevent_default();
                        this.open_rail_menu(index, event.position, window, cx);
                    }
                }),
            )
            .into_any_element()
    }

    fn folder_tile(
        &mut self,
        slot: usize,
        id: &str,
        color: Rgba,
        expanded: bool,
        previews: Vec<(Option<String>, String)>,
        marks: Marks,
        tip: Vec<String>,
        horizontal: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        // Same radius open or closed (see the server tile above).
        let radius = 12.0;
        let pill = if marks.unread { 8.0 } else { 0.0 };
        let mut cells = (0..4).map(|corner| {
            let mut cell = div()
                .debug_selector(|| format!("folder-preview-{slot}-{corner}"))
                .size(px(16.0))
                .flex_none()
                .overflow_hidden()
                .flex()
                .items_center()
                .justify_center();
            cell = match corner {
                0 => cell.rounded_tl(px(6.0)),
                1 => cell.rounded_tr(px(6.0)),
                2 => cell.rounded_bl(px(6.0)),
                _ => cell.rounded_br(px(6.0)),
            };
            if let Some((url, name)) = previews.get(corner) {
                cell = cell.bg(Theme::surface_overlay());
                cell = match url.as_deref().and_then(|url| self.images.get(url, 16, cx)) {
                    Some(picture) => {
                        let image = img(picture).size_full().object_fit(ObjectFit::Cover);
                        let r = px(6.0);
                        cell.child(match corner {
                            0 => image.rounded_tl(r),
                            1 => image.rounded_tr(r),
                            2 => image.rounded_bl(r),
                            _ => image.rounded_br(r),
                        })
                    }
                    None => cell
                        .text_size(px(7.0))
                        .font_weight(FontWeight::BOLD)
                        .text_color(Theme::text_tertiary())
                        .child(initial(name)),
                };
            }
            cell
        });
        // Two 16px cells and their 2px gap fit inside the tile's 40px inner area.
        let top = div().flex().flex_none().gap(px(2.0)).children(cells.by_ref().take(2));
        let bottom = div().flex().flex_none().gap(px(2.0)).children(cells);
        let grid = div().size_full().flex().flex_col().items_center().justify_center()
            .gap(px(2.0)).child(top).child(bottom);
        let folder = id.to_owned();
        let menu_open = self.open_menu.as_ref().is_some_and(|open| {
            matches!(&open.owner, crate::menus::Owner::Folder(owner) if owner == id)
        });
        div()
            .id(ElementId::Integer(slot as u64))
            .relative()
            .w(px(52.0))
            .h(px(if horizontal { 64.0 } else { 44.0 }))
            .flex_none()
            .when(pill > 0.0, |tile| {
                tile.child(if horizontal {
                    crate::ui::GuildUnreadIndicator::bar(8.0).at_bottom(58.0, 26.0)
                } else {
                    crate::ui::GuildUnreadIndicator::bar(8.0).at_left(-10.0, 22.0)
                })
            })
            .child(
                div()
                    .id(ElementId::Name(format!("folder-face-{slot}").into()))
                    .debug_selector(|| format!("folder-face-{slot}"))
                    // As with server faces, the inset must not increase the sortable cell's height.
                    .absolute()
                    .left(px(4.0))
                    .top(px(if horizontal { 10.0 } else { 0.0 }))
                    .child(crate::ui::anchor::surface_probe(format!("rail-folder-{slot}")))
                    .size(px(44.0))
                    .overflow_hidden()
                    .rounded(px(radius))
                    .border_2()
                    .border_color(if expanded { color } else { Rgba { a: 0.376, ..color } })
                    .bg(Rgba { a: 0.2, ..color })
                    .cursor_pointer()
                    .hover(|style| style.bg(Theme::interactive_active()))
                    .child(grid),
            )
            .when(marks.voice > 0, |tile| {
                tile.child(
                    div()
                        .absolute()
                        .left(px(32.0))
                        .top(px(if horizontal { 6.0 } else { -4.0 }))
                        .child(voice_mark(marks.voice)),
                )
            })
            .when(marks.mentions > 0, |tile| {
                tile.child(
                    div()
                        .absolute()
                        .left(px(32.0))
                        .top(px(if horizontal { 38.0 } else { 28.0 }))
                        .child(count_badge(marks.mentions, Theme::surface_raised())),
                )
            })
            .press_scale(true)
            .on_mouse_down(MouseButton::Right, cx.listener({
                let folder = folder.clone();
                move |this, event: &gpui::MouseDownEvent, window, cx| {
                    cx.stop_propagation();
                    let center = crate::ui::anchor::bounds(&format!("rail-folder-{slot}"))
                        .map_or(event.position, |face| face.center());
                    this.open_folder_menu(folder.clone(), center, horizontal, window, cx);
                }
            }))
            // Bubble listeners run in reverse: hide the tooltip before stop_propagation.
            .when(!menu_open, |tile| tile.simple_tooltip_at(
                format!("rail-folder-{slot}"),
                tip,
                if horizontal { crate::ui::Side::Top } else { crate::ui::Side::Right },
            ))
            .on_click(cx.listener(move |this, _, _, cx| this.toggle_folder(&folder, cx)))
            .into_any_element()
    }
}

#[cfg(test)]
#[gpui::test]
fn folder_menu_matches_web_in_both_navigation_layouts(cx: &mut gpui::TestAppContext) {
    use gpui::{point, size, Modifiers};

    struct Fixture(Entity<HomeView>, bool);
    impl Render for Fixture {
        fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            let horizontal = self.1;
            self.0.update(cx, |view, cx| {
                let tile = view.folder_tile(0, "90", gpui::rgb(0x6366f1), horizontal, vec![],
                    Marks::default(), vec!["Klasör".into()], horizontal, cx);
                div().size_full()
                    .child(div().absolute().top(px(220.)).left(px(246.)).child(tile))
                    .children(view.open_menu.as_ref().map(|open| open.menu.clone()))
            })
        }
    }

    cx.update(jubbio_ui::init);
    for horizontal in [false, true] {
        let (fixture, visual) = cx.add_window_view(|_, cx| {
            Fixture(cx.new(|cx| {
                let mut view = HomeView::create(cx, false);
                view.stores.guild_folders.insert("90".into(), serde_json::json!({
                    "name": "Çok uzun klasör ismi — İstanbul'daki tüm topluluklar ve müzik 🎵"
                }));
                view
            }), horizontal)
        });
        visual.simulate_resize(size(px(720.), px(480.)));
        visual.update(|window, app| window.draw(app).clear());
        let face = visual.debug_bounds("folder-face-0").unwrap();
        let click = face.origin + point(px(9.), px(12.));
        visual.simulate_mouse_move(click, None, Modifiers::none());
        visual.simulate_mouse_down(click, MouseButton::Right, Modifiers::none());
        visual.simulate_mouse_up(click, MouseButton::Right, Modifiers::none());
        assert!(!crate::ui::tooltip::is_active(&"rail-folder-0".into()));
        crate::ui::occluder::begin_frame();
        visual.update(|window, app| window.draw(app).clear());

        // Chromium measurements of GuildFolder.tsx at the default font size.
        let panel = crate::ui::occluder::rects()[0];
        assert_eq!(panel.size, size(px(200.), px(133.)));
        let offset = if horizontal { point(px(-100.), px(-139.)) } else { point(px(51.), px(-67.)) };
        assert_eq!(panel.origin, face.origin + offset);
        for (selector, x, y, w, h) in [
            ("menu-color-heading", 6., 6., 188., 33.),
            ("menu-color-label", 22., 14., 156., 16.),
        ] {
            let bounds = visual.debug_bounds(selector).unwrap();
            assert_eq!(bounds.origin, panel.origin + point(px(x), px(y)), "{selector}");
            assert_eq!(bounds.size, size(px(w), px(h)), "{selector}");
        }
        let heading = visual.debug_bounds("menu-color-heading").unwrap();
        visual.simulate_click(heading.center(), Modifiers::none());
        visual.update(|_, app| assert!(fixture.read(app).0.read(app).open_menu.is_some()));
        if horizontal {
            visual.simulate_click(panel.origin + point(px(40.), px(60.)), Modifiers::none());
        } else {
            visual.simulate_keystrokes("down enter");
        }
        visual.update(|_, app| {
            let view = fixture.read(app).0.read(app);
            assert!(view.open_menu.is_none());
            assert!(view.folder_modal.is_some());
        });
    }
}

#[cfg(test)]
#[gpui::test]
fn horizontal_rail_aligns_open_and_closed_folders_with_servers(cx: &mut gpui::TestAppContext) {
    struct Strip(Entity<HomeView>);

    impl Render for Strip {
        fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            let strip = self.0.update(cx, |view, cx| view.rail_strip(cx));
            div().flex().h(px(64.)).w_full().child(strip)
        }
    }

    cx.update(jubbio_ui::init);
    let (_, visual) = cx.add_window_view(|_, cx| Strip(cx.new(|cx| {
        let mut view = HomeView::create(cx, false);
        view.bench_start("rail".into(), cx);
        view.expanded.insert("90".into());
        view
    })));
    visual.simulate_resize(gpui::size(px(1200.), px(100.)));
    visual.update(|window, cx| window.draw(cx).clear());

    // The bench has two free servers, an expanded folder with two members, a free server and a closed folder.
    let server = visual.debug_bounds("tile-face-1").unwrap();
    assert_eq!(server.center().y, px(32.));
    for id in ["folder-face-3", "tile-face-4", "tile-face-5", "tile-face-6", "folder-face-7"] {
        let face = visual.debug_bounds(id).unwrap();
        assert_eq!((face.top(), face.bottom()), (server.top(), server.bottom()), "{id}");
    }
}

#[cfg(test)]
#[gpui::test]
fn folder_preview_fits_four_servers_in_both_navigation_layouts(cx: &mut gpui::TestAppContext) {
    struct FolderPreview(Entity<HomeView>);

    impl Render for FolderPreview {
        fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            div().flex().flex_col().gap(px(10.0)).children([false, true].into_iter().enumerate().map(|(slot, horizontal)| {
                let previews = ["One", "Two", "Three", "Four"].map(|name| (None, name.to_owned())).into();
                self.0.update(cx, |view, cx| {
                    view.folder_tile(slot, "test-folder", gpui::rgb(0x445566), false, previews,
                        Marks::default(), vec!["Test folder".into()], horizontal, cx)
                })
            }))
        }
    }

    cx.update(jubbio_ui::init);
    let (_, cx) = cx.add_window_view(|_, cx| FolderPreview(cx.new(|cx| HomeView::create(cx, false))));
    cx.simulate_resize(gpui::size(px(320.0), px(240.0)));
    cx.update(|window, cx| window.draw(cx).clear());
    for (face_id, cells) in [
        ("folder-face-0", ["folder-preview-0-0", "folder-preview-0-1", "folder-preview-0-2", "folder-preview-0-3"]),
        ("folder-face-1", ["folder-preview-1-0", "folder-preview-1-1", "folder-preview-1-2", "folder-preview-1-3"]),
    ] {
        let face = cx.debug_bounds(face_id).unwrap();
        let [top_left, top_right, bottom_left, bottom_right] = std::array::from_fn(|corner| {
            let cell = cx.debug_bounds(cells[corner]).unwrap();
            assert!(face.contains(&cell.origin));
            assert!(cell.right() <= face.right() - px(2.0));
            assert!(cell.bottom() <= face.bottom() - px(2.0));
            cell
        });
        assert_eq!(top_left.top(), top_right.top());
        assert_eq!(bottom_left.top(), bottom_right.top());
        assert_eq!(top_left.left(), bottom_left.left());
        assert_eq!(top_right.left(), bottom_right.left());
        assert!(top_left.right() < top_right.left());
        assert!(top_left.bottom() < bottom_left.top());
    }
}

/// The voice indicator at the top right of a tile: a speaker, a camera or a screen share.
fn voice_mark(kind: i32) -> gpui::Div {
    div()
        .size(px(22.0))
        .flex()
        .items_center()
        .justify_center()
        .rounded_full()
        .border_2()
        .border_color(Theme::border_strong())
        .bg(if kind >= 2 {
            Theme::accent_primary()
        } else {
            Theme::surface_inset()
        })
        .shadow_lg()
        .child(crate::ui::icon(match kind{3=>"icons/lucide-monitor-filled.svg",2=>"icons/lucide-video-filled.svg",_=>"icons/lucide-volume-2-filled.svg"},14.0,if kind>=2{Theme::surface_base()}else{Theme::text_primary()}))
}

// ---- right-click menu ----

impl HomeView {
    fn guild_id(&self, index: usize) -> Option<String> {
        self.data()
            .and_then(|data| data.guilds.get(index))
            .map(|guild| guild.id.clone())
    }

    pub(crate) fn run_in_background<T: Send + 'static>(
        &mut self,
        work: impl FnOnce(crate::app_api::AppApi) -> Result<T, crate::api::ApiError> + Send + 'static,
        done: impl FnOnce(&mut Self, Result<T, crate::api::ApiError>, &mut Context<Self>) + 'static,
        cx: &mut Context<Self>,
    ) {
        let Some(session) = self.data().map(|data| data.session.clone()) else {
            return;
        };
        let generation = self.realtime.generation;
        // The answer belongs to the chat that asked, also when the other one is in use by then.
        let pane = self.server.as_ref().and_then(|state| state.channel.clone());
        let task = cx.background_spawn(async move { crate::app_api::AppApi::for_session(session, 0).and_then(work) });
        cx.spawn(async move |this, cx| {
            let result = task.await;
            let _ = this.update(cx, |this, cx| {
                if this.realtime.generation == generation {
                    this.in_pane(pane.as_deref(), |this| done(this, result, cx));
                }
            });
        })
        .detach();
    }

    fn update_notifications(&mut self, guild: String, patch: Value, cx: &mut Context<Self>) {
        // optimistic, like the web store
        let row = self
            .stores
            .guild_notifications
            .entry(guild.clone())
            .or_insert_with(|| serde_json::json!({}));
        if let Some(map) = patch.as_object() {
            for (key, value) in map {
                row[key] = value.clone();
            }
        }
        cx.notify();
        self.run_in_background(
            move |api| {
                let request: crate::rest::types::unread::UpdateGuildSettingsRequest =
                    serde_json::from_value(patch).map_err(|error| crate::api::ApiError::local(error.to_string()))?;
                crate::rest::unread::update_guild_notification_settings(&api, &guild, &request).map(|_| ())
            },
            |_, _, _| {},
            cx,
        );
    }

    fn mark_server_read(&mut self, guild: String, cx: &mut Context<Self>) {
        let channels = self.unread.channels_of(&guild);
        for channel in &channels {
            self.unread.clear(channel);
        }
        cx.notify();
        if !channels.is_empty() {
            self.run_in_background(
                move |api| crate::rest::unread::acknowledge_guild_channels(&api, &guild, &channels).map(|_| ()),
                |_, _, _| {},
                cx,
            );
        }
    }

    fn confirm_leave_server(&mut self, guild: String, cx: &mut Context<Self>) {
        if !self.guild_actions.leaving.contains(&guild) {
            self.guild_actions.leave_confirm = Some(guild);
            cx.notify();
        }
    }

    pub(super) fn leave_server_dialog(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let guild = self.guild_actions.leave_confirm.clone()?;
        let name = &self.data()?.guilds.iter().find(|row| row.id == guild)?.name;
        let tr = crate::i18n::tr;
        let dismiss = cx.entity().downgrade();
        Some(jubbio_ui::ConfirmDialog::new("leave-server", tr("server.leaveServer"), tr("server.leaveServer"), tr("common.cancel"))
            .danger()
            .description(crate::i18n::format("server.leaveConfirm", &[("name", name)]))
            .on_dismiss(move |_, cx| {
                let _ = dismiss.update(cx, |this, cx| {
                    this.guild_actions.leave_confirm = None;
                    cx.notify();
                });
            })
            .on_confirm(cx.listener(move |this, _, _, cx| {
                this.guild_actions.leave_confirm = None;
                this.leave_server(guild.clone(), cx);
                cx.notify();
            }))
            .on_cancel(cx.listener(|this, _, _, cx| {
                this.guild_actions.leave_confirm = None;
                cx.notify();
            }))
            .into_any_element())
    }

    fn leave_server(&mut self, guild: String, cx: &mut Context<Self>) {
        if !self.data().is_some_and(|data| data.guilds.iter().any(|row| row.id == guild))
            || self.resolved_guild_access(&guild).owner
            || !self.guild_actions.leaving.insert(guild.clone())
        {
            return;
        }
        let removed = guild.clone();
        self.run_in_background(
            move |api| crate::rest::guilds::leave_guild(&api, &guild).map(|_| ()),
            move |this, result, cx| {
                // A membership event may already have completed the same removal.
                if !this.guild_actions.leaving.remove(&removed) { return; }
                match result {
                    Ok(()) => this.remove_guild_membership(&removed, cx),
                    Err(_) => {}
                }
            },
            cx,
        );
    }

    pub(crate) fn remove_guild_membership(&mut self, guild: &str, cx: &mut Context<Self>) {
        self.guild_actions.leaving.remove(guild);
        if self.guild_actions.leave_confirm.as_deref() == Some(guild) {
            self.guild_actions.leave_confirm = None;
        }
        self.inbox_remove_scope(Some(guild), None);
        self.unread.forget_guild(guild);
        self.stores.remove_guild(guild);
        self.guild_rows.remove(guild);
        self.channel_sync.forget(guild);
        self.nav.forget_guild(guild);
        self.close_guild_action_for(guild, cx);
        if self.voice.guild_id.as_deref() == Some(guild) {
            self.leave_voice_with(false, cx);
        }
        if self.server_settings.as_ref().is_some_and(|settings| settings.guild_id == guild) {
            self.close_server_settings(cx);
        }
        let removed_index = self.data_mut().and_then(|data| {
            let index = data.guilds.iter().position(|row| row.id == guild)?;
            data.guilds.remove(index);
            Some(index)
        });
        let Some(removed_index) = removed_index else { return };
        if self.server.as_ref().is_some_and(|state| state.guild == removed_index) {
            self.open_menu = None;
            self.select_by_user(None, cx);
        } else {
            if let Some(state) = self.server.as_mut().filter(|state| state.guild > removed_index) {
                state.guild -= 1;
            }
            self.selected = self.server.as_ref().map(|state| state.guild);
            if self.open_menu.as_ref().is_some_and(|menu| matches!(&menu.owner,
                crate::menus::Owner::Rail(id, _) | crate::menus::Owner::ChannelSidebarHeader(id, _) if id == guild
            )) {
                self.open_menu = None;
            }
            self.sync_gateway_subscriptions();
        }
        self.panes(cx).invalidate_rail(cx);
        cx.notify();
    }
}
