//! Same groups, search, favorites, preview and settings as the web picker.
use super::board_wire as wire;
use crate::{
    home::HomeView,
    i18n::tr,
    rest::types::soundboard::GuildSound,
    theme::{alpha, inter, tw, Theme},
    ui::{icon, tooltip::SimpleTooltip, Slider},
};
use gpui::{div, prelude::*, px, relative, AnyElement, Context, FontWeight, MouseButton, SharedString};
use serde_json::json;

const HEADPHONES: &str = "icons/solar-headphones-round-bold-duotone.svg";
const GLOBAL: &str = "icons/solar-global-bold-duotone.svg";

fn sound_emoji(native: &str, size: f32, cx: &mut gpui::App) -> AnyElement {
    let emoji = unicode_segmentation::UnicodeSegmentation::graphemes(native, true)
        .next()
        .unwrap_or("🔊");
    if let Some(image) = crate::chat::emoji_picker::sprites::reaction_image(emoji, cx) {
        return gpui::img(image).size(px(size)).into_any_element();
    }
    div().text_size(px(size)).child(emoji.to_string()).into_any_element()
}

fn tile_button(id: String, label: &'static str, path: &'static str, favorite: bool) -> gpui::Stateful<gpui::Div> {
    div()
        .id(SharedString::from(id.clone()))
        .debug_selector(|| id.clone())
        .size(px(24.))
        .flex_none()
        .rounded(px(6.))
        .flex()
        .items_center()
        .justify_center()
        .group("board-action")
        .cursor_pointer()
        .hover(|h| h.bg(Theme::surface_overlay()))
        .child(
            icon(
                path,
                14.,
                if favorite {
                    tw::amber_400()
                } else {
                    Theme::text_tertiary()
                },
            )
            .when(!favorite, |i| {
                i.group_hover("board-action", |h| h.text_color(Theme::text_primary()))
            }),
        )
        .simple_tooltip(format!("{id}-tip"), label)
}

fn header_button(id: &'static str, path: &'static str, label: &'static str, active: bool) -> gpui::Stateful<gpui::Div> {
    div()
        .id(id)
        .debug_selector(|| id.into())
        .size(px(36.))
        .rounded(px(8.))
        .flex_none()
        .flex()
        .items_center()
        .justify_center()
        .cursor_pointer()
        .group("board-header-action")
        .hover(|h| h.bg(Theme::surface_inset()))
        .when(active, |d| d.bg(Theme::surface_inset()))
        .child(
            icon(
                path,
                20.,
                if active {
                    Theme::text_primary()
                } else {
                    Theme::text_secondary()
                },
            )
            .group_hover("board-header-action", |h| h.text_color(Theme::text_primary())),
        )
        .simple_tooltip(format!("{id}-tip"), label)
}

struct Section {
    id: String,
    name: String,
    avatar: Option<String>,
    sounds: Vec<GuildSound>,
}

impl Section {
    fn icon(&self, home: &mut HomeView, rail: bool, active: bool, cx: &mut Context<HomeView>) -> AnyElement {
        match self.id.as_str() {
            "favorites" => icon(
                "icons/solar-star-bold.svg",
                if rail { 18. } else { 16. },
                tw::amber_400(),
            )
            .into_any_element(),
            "global" => icon(
                GLOBAL,
                if rail { 19. } else { 16. },
                if active {
                    Theme::accent_primary_text()
                } else {
                    Theme::text_tertiary()
                },
            )
            .when(rail && !active, |i| {
                i.group_hover("board-rail-entry", |h| h.text_color(Theme::text_primary()))
            })
            .into_any_element(),
            _ => home.avatar(self.avatar.as_deref(), &self.name, 20., 10., cx),
        }
    }
}

fn button(id: String, path: &'static str, label: &'static str, active: bool) -> gpui::Stateful<gpui::Div> {
    div()
        .id(SharedString::from(id.clone()))
        .size(px(32.))
        .rounded(px(8.))
        .flex_none()
        .flex()
        .items_center()
        .justify_center()
        .cursor_pointer()
        .hover(|d| d.bg(Theme::surface_inset()))
        .when(active, |d| d.bg(alpha(Theme::accent_primary(), 0.13)))
        .child(icon(
            path,
            18.,
            if active {
                Theme::accent_primary()
            } else {
                Theme::text_secondary()
            },
        ))
        .simple_tooltip(format!("{id}-tip"), label)
}

fn key(sound: &GuildSound, guild: &str) -> String {
    if sound.guild_id.is_empty() || guild == sound.guild_id {
        sound.id.clone()
    } else {
        format!("{}:{}", sound.guild_id, sound.id)
    }
}

impl HomeView {
    pub(super) fn board_reactions(&mut self, who: &str, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let mut elements = vec![];
        for fx in self.voice.board.reactions.iter().filter(|r| r.who == who) {
            let t = (fx.start.elapsed().as_secs_f32() / 1.4).min(1.);
            for i in 0..3 {
                let offset = (i as f32 - 1.) * 0.13;
                let x = 0.5 + offset * (0.4 + t) + (t * 5. + i as f32).sin() * 0.03;
                let y = 0.48 - 0.46 * t + 0.055 * (i as f32 - 1.).abs();
                let size = if i == 1 { 32. } else { 23. };
                let image = (!fx.image.is_empty())
                    .then(|| self.images.get(&fx.image, 32, cx))
                    .flatten();
                let face = match image {
                    Some(image) => crate::media::picture(image, format!("board-fx-{}-{i}", fx.nonce))
                        .size(px(size))
                        .rounded(px(6.))
                        .into_any_element(),
                    None => sound_emoji(&fx.emoji, size, cx),
                };
                elements.push(
                    div()
                        .absolute()
                        .left(relative(x))
                        .top(relative(y))
                        .ml(px(-size / 2.))
                        .opacity(((1. - t) * 3.).min(1.))
                        .child(face)
                        .into_any_element(),
                );
            }
        }
        elements
    }

    fn board_icon(&mut self, sound: &GuildSound, size: f32, cx: &mut Context<Self>) -> AnyElement {
        if !sound.image_url.is_empty() {
            if let Some(image) = self.images.get(&sound.image_url, size as u32, cx) {
                return crate::media::picture(image, format!("board-icon-{}", sound.id))
                    .size(px(size))
                    .rounded(px(size * 0.25))
                    .into_any_element();
            }
        }
        sound_emoji(&sound.emoji, size, cx)
    }

    fn board_tile(
        &mut self,
        section: &str,
        s: GuildSound,
        enabled: bool,
        manage: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let active = self.voice.board.playing_id(&s.id);
        let favorite = self.voice.board.prefs.favorites.contains(&s.id);
        let tag = format!("board-{section}-{}", s.id);
        let show_star = favorite || self.voice.board.hovered_tile.as_ref() == Some(&tag);
        let listen = self.board_gain("") > 0.;
        let can_edit = manage && !s.guild_id.is_empty() && self.voice.guild_id.as_ref() == Some(&s.guild_id);
        let hover_tag = tag.clone();
        let mut tile = div()
            .id(SharedString::from(tag.clone()))
            .debug_selector(|| tag.clone())
            .relative()
            .flex_1()
            .min_w_0()
            .h(px(48.))
            .flex()
            .items_center()
            .rounded(px(10.))
            .when(active, |d| d.bg(Theme::accent_subtle()))
            .when(!active, |d| {
                d.bg(alpha(Theme::surface_overlay(), 0.65))
                    .hover(|h| h.bg(alpha(Theme::surface_inset(), 0.65)))
            })
            .on_hover(cx.listener(move |this, over: &bool, _, cx| {
                let hovered = &mut this.voice.board.hovered_tile;
                if *over {
                    *hovered = Some(hover_tag.clone());
                } else if hovered.as_ref() == Some(&hover_tag) {
                    *hovered = None;
                } else {
                    return;
                }
                cx.notify();
            }));
        if can_edit {
            let edit = s.clone();
            tile = tile.on_mouse_down(
                MouseButton::Right,
                cx.listener(move |this, _, _, cx| {
                    cx.stop_propagation();
                    this.board_edit(edit.clone(), cx);
                }),
            );
        }
        let play = div()
            .id(SharedString::from(format!("{tag}-play")))
            .group("board-play")
            .flex_1()
            .min_w_0()
            .h_full()
            .flex()
            .items_center()
            .gap(px(10.))
            .px(px(10.))
            .child(
                div()
                    .relative()
                    .size(px(28.))
                    .flex_none()
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(self.board_icon(&s, 23., cx))
                    .when(enabled, |d| {
                        d.child(
                            div()
                                .absolute()
                                .inset_0()
                                .rounded_full()
                                .bg(alpha(tw::black(), 0.6))
                                .flex()
                                .items_center()
                                .justify_center()
                                .invisible()
                                .group_hover("board-play", |d| d.visible())
                                .child(icon("icons/solar-play-bold.svg", 14., tw::white())),
                        )
                    }),
            )
            .child(
                div()
                    .min_w_0()
                    .truncate()
                    .text_size(px(13.))
                    .font(inter(FontWeight::MEDIUM))
                    .text_color(Theme::text_primary())
                    .child(s.name.clone()),
            )
            .when(!enabled, |d| d.opacity(0.5).cursor_not_allowed())
            .when(enabled, |d| {
                let play = s.clone();
                d.cursor_pointer()
                    .on_click(cx.listener(move |this, _, _, cx| this.board_send(play.clone(), cx)))
            });
        let mut controls = div().flex_none().flex().items_center().pr(px(6.));
        if show_star {
            let id = s.id.clone();
            let action = tr(if favorite {
                "profileModal.removeFromFavorites"
            } else {
                "profileModal.addToFavorites"
            });
            controls = controls.child(
                tile_button(
                    format!("{tag}-star"),
                    action,
                    if favorite {
                        "icons/solar-star-bold.svg"
                    } else {
                        "icons/lucide-star.svg"
                    },
                    favorite,
                )
                .on_click(cx.listener(move |this, _, _, cx| {
                    cx.stop_propagation();
                    if !this.voice.board.ready {
                        return;
                    }
                    let prefs = &mut this.voice.board.prefs;
                    if prefs.favorites.contains(&id) {
                        prefs.favorites.retain(|v| v != &id)
                    } else {
                        prefs.favorites.push(id.clone())
                    }
                    let patch = json!({"favorites":prefs.favorites});
                    this.edit_board(patch, cx);
                })),
            );
        }
        controls = controls.child(
            tile_button(format!("{tag}-listen"), tr("soundboard.preview"), HEADPHONES, false)
                .when(!listen, |d| d.opacity(0.5).cursor_not_allowed())
                .when(listen, |d| {
                    d.on_click(cx.listener(move |this, _, _, cx| {
                        cx.stop_propagation();
                        this.preview_board(s.clone(), cx);
                    }))
                }),
        );
        tile.child(play)
            .child(controls)
            .when(active, |d| {
                d.child(
                    div()
                        .absolute()
                        .inset_0()
                        .rounded(px(10.))
                        .border_2()
                        .border_color(Theme::accent_primary()),
                )
            })
            .into_any_element()
    }

    pub(super) fn voice_soundboard_panel(
        &mut self,
        window: &gpui::Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        if !self.voice.soundboard_open || !self.voice.has_soundboard() {
            return None;
        }
        let trigger = self.voice.board.trigger;
        let bounds = crate::ui::anchor::bounds(trigger)?;
        let viewport = window.viewport_size();
        let width = px(478.).min(viewport.width - px(20.));
        let height = px(486.).min(viewport.height - px(20.));
        let position = gpui::point(
            (bounds.center().x - width * 0.5)
                .max(px(10.))
                .min(viewport.width - width - px(10.)),
            bounds.top() - px(10.),
        );
        let b = &self.voice.board;
        let query = b
            .query
            .as_ref()
            .map(|q| q.read(cx).text().trim().to_lowercase())
            .unwrap_or_default();
        let current = self.voice.guild_id.clone().unwrap_or_default();
        let mut groups = Vec::new();
        if let Some(data) = self.data() {
            let mut guilds = data.guilds.iter().collect::<Vec<_>>();
            guilds.sort_by_key(|g| g.id != current);
            for guild in guilds {
                let sounds: Vec<_> = self
                    .voice
                    .sounds
                    .iter()
                    .filter(|s| s.available && s.guild_id == guild.id)
                    .cloned()
                    .collect();
                if !sounds.is_empty() {
                    groups.push(Section {
                        id: guild.id.clone(),
                        name: guild.name.clone(),
                        avatar: guild.avatar_url.clone(),
                        sounds,
                    });
                }
            }
        }
        groups.push(Section {
            id: "global".into(),
            name: tr("soundboard.global").into(),
            avatar: None,
            sounds: wire::recordings(),
        });
        let pinned = groups
            .iter()
            .flat_map(|g| &g.sounds)
            .filter(|s| b.prefs.favorites.contains(&s.id))
            .cloned()
            .collect();
        groups.insert(
            0,
            Section {
                id: "favorites".into(),
                name: tr("chat.favorites").into(),
                avatar: None,
                sounds: pinned,
            },
        );
        let manage = self.can_manage_voice_sounds();
        let enabled = self.board_can_send();
        let header = crate::chat::emoji_picker::picker_header()
            .debug_selector(|| "board-header".into())
            .when_some(b.query.as_ref(), |d, input| {
                d.child(crate::chat::emoji_picker::picker_search(input, None, window, cx))
            })
            .when(manage, |d| {
                d.child(
                    header_button("board-add", "icons/lucide-plus.svg", tr("soundboard.addTitle"), false)
                        .on_click(cx.listener(|this, _, _, cx| this.voice_sound_add(cx))),
                )
            })
            .child(
                header_button(
                    "board-settings",
                    "icons/lucide-ellipsis-vertical.svg",
                    tr("nav.settings"),
                    b.menu,
                )
                .on_click(cx.listener(|this, _, _, cx| {
                    let b = &mut this.voice.board;
                    b.menu = !b.menu;
                    b.choices = false;
                    cx.notify()
                })),
            );

        let scroll = b.scroll.clone();
        let rail_scroll = b.rail.clone();
        let mut rail = div()
            .id("board-rail")
            .debug_selector(|| "board-rail".into())
            .flex_none()
            .w(px(48.))
            .h_full()
            .flex()
            .flex_col()
            .pb(px(8.))
            .bg(alpha(Theme::surface_base(), 0.5))
            .border_r_1()
            .border_color(Theme::border_default())
            .overflow_y_scroll()
            .track_scroll(&rail_scroll);
        // Leave room for the 8px overlay scrollbar, just like the web picker.
        let mut grid = div()
            .id("board-grid")
            .flex_1()
            .min_w_0()
            .h_full()
            .flex()
            .flex_col()
            .px(px(12.))
            .pb(px(12.))
            .overflow_y_scroll()
            .track_scroll(&scroll);
        if !enabled {
            grid = grid.child(
                div()
                    .flex_none()
                    .pt(px(8.))
                    .text_size(px(12.))
                    .text_color(Theme::text_secondary())
                    .child(tr("soundboard.cannotPlay")),
            );
        }
        let mut visible = Vec::new();
        for (index, group) in groups.iter_mut().enumerate() {
            if !query.is_empty() {
                if index == 0 {
                    continue;
                }
                group
                    .sounds
                    .retain(|sound| format!("{} {}", sound.name, group.name).to_lowercase().contains(&query));
            }
            if !group.sounds.is_empty() || (index == 0 && b.selected == "favorites") {
                visible.push(index);
            }
        }
        // Each section is one measured scroll child, including its header, rows and spacing.
        let prefix = usize::from(!enabled);
        let mut top = scroll.top_item();
        if let Some(next) = scroll.bounds_for_item(top + 1) {
            if next.top() + scroll.offset().y <= scroll.bounds().top() + px(1.) {
                top += 1;
            }
        }
        let mut selected = visible
            .get(top.saturating_sub(prefix))
            .or_else(|| visible.last())
            .copied();
        if let Some(target) = self.voice.board.jump.take() {
            if let Some(i) = visible.iter().position(|idx| groups[*idx].id == target) {
                scroll.scroll_to_top_of_item(i + prefix);
                selected = Some(visible[i]);
            }
        }
        if selected != self.voice.board.active_rail {
            self.voice.board.active_rail = selected;
            if let Some(ix) = selected {
                rail_scroll.scroll_to_item(ix);
            }
        }
        for (index, group) in groups.iter().enumerate() {
            let active = selected == Some(index);
            let jump = group.id.clone();
            let face = group.icon(self, true, active, cx);
            rail = rail.child(
                div()
                    .id(SharedString::from(format!("board-jump-{jump}")))
                    .debug_selector(|| format!("board-jump-{jump}"))
                    .group("board-rail-entry")
                    .w(px(48.))
                    .h(px(36.))
                    .flex_none()
                    .flex()
                    .items_center()
                    .justify_center()
                    .border_l_2()
                    .border_color(gpui::transparent_black())
                    .cursor_pointer()
                    .when(active, |d| {
                        d.bg(Theme::accent_subtle())
                            .border_color(alpha(Theme::accent_primary(), 0.7))
                    })
                    .when(!active, |d| d.hover(|h| h.bg(alpha(Theme::surface_inset(), 0.4))))
                    .child(face)
                    .simple_tooltip(format!("board-rail-{jump}"), group.name.clone())
                    .on_click(cx.listener(move |this, _, _, cx| {
                        let b = &mut this.voice.board;
                        if let Some(input) = &b.query {
                            input.update(cx, |i, cx| i.set_text("", cx));
                        }
                        b.selected = jump.clone();
                        b.jump = Some(jump.clone());
                        b.collapsed.remove(&jump);
                        cx.notify();
                    })),
            );
        }
        let cols = if viewport.width <= px(450.) { 1 } else { 2 };
        let count = visible.len();
        for (i, index) in visible.into_iter().enumerate() {
            let group = &groups[index];
            let searching = !query.is_empty();
            let closed = !searching && self.voice.board.collapsed.contains(&group.id);
            let collapse = group.id.clone();
            let face = group.icon(self, false, false, cx);
            let title = div()
                .id(SharedString::from(format!("board-group-{collapse}")))
                .debug_selector(|| format!("board-group-{collapse}"))
                .w_full()
                .h(px(36.))
                .flex_none()
                .flex()
                .items_center()
                .gap(px(8.))
                .text_color(Theme::text_secondary())
                .font(inter(FontWeight::SEMIBOLD))
                .text_size(px(13.))
                .child(
                    div()
                        .size(px(20.))
                        .flex_none()
                        .flex()
                        .items_center()
                        .justify_center()
                        .text_color(Theme::text_tertiary())
                        .child(face),
                )
                .child(div().min_w_0().truncate().child(group.name.clone()))
                .child(
                    div()
                        .flex_none()
                        .text_size(px(12.))
                        .font(inter(FontWeight::NORMAL))
                        .text_color(Theme::text_muted())
                        .child(group.sounds.len().to_string()),
                )
                .when(!searching, |d| {
                    d.cursor_pointer()
                        .hover(|h| h.text_color(Theme::text_primary()))
                        .child(div().flex_1())
                        .child(
                            icon(
                                if closed {
                                    "icons/lucide-chevron-right.svg"
                                } else {
                                    "icons/lucide-chevron-down.svg"
                                },
                                14.,
                                Theme::text_muted(),
                            )
                            .mr(px(4.)),
                        )
                        .on_click(cx.listener(move |this, _, _, cx| {
                            let set = &mut this.voice.board.collapsed;
                            if !set.remove(&collapse) {
                                set.insert(collapse.clone());
                            }
                            cx.notify()
                        }))
                });
            let mut section = div()
                .w_full()
                .flex_none()
                .flex()
                .flex_col()
                .when(i > 0, |d| d.pt(px(8.)))
                .when(i + 1 == count && i > 0, |d| d.min_h(height - px(62.)))
                .child(title);
            if !closed {
                if group.sounds.is_empty() {
                    section = section.child(
                        div()
                            .py(px(8.))
                            .text_size(px(12.))
                            .text_color(Theme::text_tertiary())
                            .child(tr("soundboard.emptyFavorites")),
                    );
                }
                for (n, pair) in group.sounds.chunks(cols).enumerate() {
                    let mut row = div()
                        .w_full()
                        .flex_none()
                        .flex()
                        .gap(px(6.))
                        .mt(px(if n == 0 { 4. } else { 6. }));
                    for sound in pair {
                        row = row.child(self.board_tile(&group.id, sound.clone(), enabled, manage, cx));
                    }
                    if pair.len() < cols {
                        row = row.child(div().flex_1());
                    }
                    section = section.child(row);
                }
            }
            grid = grid.child(section);
        }
        if self.voice.sound_load_error || self.voice.board.failed {
            grid = grid.child(
                div()
                    .id("board-retry")
                    .flex_none()
                    .my(px(8.))
                    .cursor_pointer()
                    .text_color(Theme::danger())
                    .text_size(px(12.))
                    .hover(|h| h.underline())
                    .child(format!("{} · {}", tr("soundboard.loadFailed"), tr("common.retry")))
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.ensure_board_prefs(true, cx);
                        this.load_voice_sounds(cx);
                        cx.notify()
                    })),
            );
        }
        if self.voice.board.fetching || count == 0 {
            grid = grid.child(
                div()
                    .flex()
                    .justify_center()
                    .items_center()
                    .py(px(8.))
                    .text_size(px(12.))
                    .text_color(Theme::text_muted())
                    .when(!self.voice.board.fetching, |d| d.flex_1())
                    .child(tr(if self.voice.board.fetching {
                        "common.loading"
                    } else {
                        "common.noResults"
                    })),
            );
        }
        let menu = self.voice.board.menu.then(|| self.board_preferences(false, cx));
        let grid = div()
            .relative()
            .flex_1()
            .min_w_0()
            .h_full()
            .flex()
            .child(grid)
            .child(crate::ui::scrollbar::div_scrollbar("board-scroll", &scroll));
        let view = cx.entity().downgrade();
        Some(
            crate::ui::popover(position)
                .anchor(gpui::Corner::BottomLeft)
                .width(width)
                .bare()
                .on_dismiss(move |window, cx| {
                    if bounds.contains(&window.mouse_position()) {
                        return;
                    }
                    let _ = view.update(cx, |this, cx| {
                        this.voice.soundboard_open = false;
                        this.voice.board.stop_preview();
                        this.voice.board.query = None;
                        this.voice.board.choices = false;
                        cx.notify();
                    });
                })
                .child(
                    div()
                        .id("soundboard-panel")
                        .debug_selector(|| "soundboard-panel".into())
                        .relative()
                        .w_full()
                        .h(height)
                        .flex()
                        .flex_col()
                        .bg(Theme::surface_raised())
                        .overflow_hidden()
                        .rounded(px(16.))
                        .border_1()
                        .border_color(Theme::border_default())
                        .shadow_xl()
                        .child(header)
                        .child(
                            div()
                                .relative()
                                .flex_1()
                                .min_h_0()
                                .flex()
                                .child(rail)
                                .child(grid)
                                .children(menu.map(|panel| {
                                    div()
                                        .absolute()
                                        .right(px(8.))
                                        .top(px(4.))
                                        .w(px(326.).min(width - px(16.)))
                                        .rounded(px(12.))
                                        .bg(Theme::surface_overlay())
                                        .border_1()
                                        .border_color(Theme::border_default())
                                        .shadow_lg()
                                        .occlude()
                                        .child(panel)
                                })),
                        ),
                )
                .into_any_element(),
        )
    }
    pub(crate) fn ss_soundboard(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let Some(panel) = &self.server_settings else {
            return div().into_any_element();
        };
        let guild = panel.guild_id.clone();
        let key = panel.instance;
        if !self.can_manage_voice_sounds() {
            return div().into_any_element();
        }
        self.ensure_board_prefs(false, cx);
        if self.voice.board.management != Some(key) {
            self.voice.board.management = Some(key);
            self.load_voice_sounds(cx);
        }
        let sounds: Vec<_> = self
            .voice
            .sounds
            .iter()
            .filter(|s| s.guild_id == guild)
            .cloned()
            .collect();
        let tier = self
            .stores
            .guild_fuel
            .get(&guild)
            .and_then(|f| f["boost_tier"].as_u64())
            .unwrap_or_default()
            .min(3) as usize;
        let max = [8, 24, 36, 48][tier];
        let mut body = div()
            .flex()
            .flex_col()
            .gap(px(8.))
            .text_size(px(13.))
            .text_color(Theme::text_secondary())
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(10.))
                    .pb(px(10.))
                    .child(icon(
                        "icons/solar-soundwave-bold-duotone.svg",
                        22.,
                        Theme::accent_primary(),
                    ))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .child(format!("{} / {max}  ·  MP3, OGG, WAV  ·  5 s  ·  512 KB", sounds.len())),
                    )
                    .child(
                        crate::ui::Btn::new("board-manage-add", tr("soundboard.addTitle"))
                            .disabled(sounds.len() >= max)
                            .on_click(cx.listener(|this, _, _, cx| this.voice_sound_add(cx))),
                    ),
            );
        if self.voice.sound_load_error {
            body = body.child(
                crate::ui::Btn::new("board-manage-retry", tr("common.retry"))
                    .on_click(cx.listener(|this, _, _, cx| this.load_voice_sounds(cx))),
            );
        } else if self.voice.board.fetching {
            body = body.child(tr("common.loading"));
        } else if sounds.is_empty() {
            body = body.child(tr("soundboard.emptyManage"));
        }
        for s in sounds {
            let preview = s.clone();
            let edit = s.clone();
            let active = self.voice.board.playing_id(&s.id);
            let row = div()
                .flex()
                .items_center()
                .gap(px(8.))
                .p(px(10.))
                .rounded(px(10.))
                .border_1()
                .border_color(if active {
                    Theme::accent_primary()
                } else {
                    Theme::border_default()
                })
                .bg(Theme::surface_overlay())
                .child(self.board_icon(&s, 24., cx))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .child(div().truncate().text_color(Theme::text_primary()).child(s.name.clone()))
                        .child(format!(
                            "{:.2} s  ·  {:.0}%",
                            s.duration_ms as f32 / 1000.,
                            s.volume * 100.
                        )),
                )
                .child(
                    button(
                        format!("preview-{}", s.id),
                        HEADPHONES,
                        tr("soundboard.preview"),
                        active,
                    )
                    .on_click(cx.listener(move |this, _, _, cx| this.preview_board(preview.clone(), cx))),
                )
                .child(
                    button(
                        format!("edit-{}", s.id),
                        "icons/lucide-pencil.svg",
                        tr("common.edit"),
                        false,
                    )
                    .on_click(cx.listener(move |this, _, _, cx| this.board_edit(edit.clone(), cx))),
                )
                .child(
                    button(
                        format!("delete-{}", s.id),
                        "icons/lucide-trash-2.svg",
                        tr("common.delete"),
                        false,
                    )
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.board_edit(s.clone(), cx);
                        if let Some(d) = &mut this.voice.sound_draft {
                            d.confirm = true;
                        }
                    })),
                );
            body = body.child(row);
        }
        body.into_any_element()
    }

    pub(crate) fn board_preferences(&mut self, settings: bool, cx: &mut Context<Self>) -> AnyElement {
        let guild = if settings {
            self.voice.board.settings_guild.clone()
        } else {
            self.voice.guild_id.clone().unwrap_or_default()
        };
        if settings {
            self.ensure_board_label(&guild, cx);
        }
        let prefs = &self.voice.board.prefs;
        let muted = prefs.muted;
        let ready = self.voice.board.ready;
        let volume = prefs.volume * 100.;
        let globals = wire::recordings();
        let selected = prefs.entrance(&guild).to_owned();
        let inherited = !guild.is_empty() && prefs.guilds.get(&guild).is_none_or(|key| key == "default");
        let mut label = globals
            .iter()
            .chain(&self.voice.sounds)
            .find(|s| key(s, &guild) == selected || key(s, "") == selected)
            .map(|s| format!("{}  {}", s.emoji, s.name))
            .unwrap_or_else(|| {
                tr(if selected.is_empty() {
                    "common.disabled"
                } else {
                    "soundboard.unavailable"
                })
                .into()
            });
        if inherited {
            label = format!("{} · {label}", tr("common.default"));
        }
        let scope = self
            .data()
            .and_then(|d| d.guilds.iter().find(|g| g.id == guild))
            .map(|g| g.name.clone())
            .unwrap_or_else(|| tr("discover.allServers").into());
        let mut panel = div()
            .w_full()
            .p(px(12.))
            .flex()
            .flex_col()
            .gap(px(8.))
            .text_color(Theme::text_primary())
            .text_size(px(13.))
            .child(tr("soundboard.boardVolume"))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .child(
                        button(
                            "board-mute".into(),
                            if muted {
                                "icons/solar-volume-cross-bold.svg"
                            } else {
                                "icons/lucide-volume-2.svg"
                            },
                            tr("soundboard.boardVolume"),
                            muted,
                        )
                        .on_click(cx.listener(move |this, _, _, cx| {
                            if ready {
                                this.voice.board.prefs.muted = !muted;
                                this.edit_board(json!({"muted":!muted}), cx);
                            }
                        })),
                    )
                    .child(
                        div().flex_1().child(
                            Slider::new("soundboard-volume", volume)
                                .range(0., 100.)
                                .step(1.)
                                .on_change(cx.listener(move |this, value: &f32, _, cx| {
                                    if !ready {
                                        return;
                                    }
                                    let level = (*value / 100.).clamp(0., 1.);
                                    this.voice.board.prefs.volume = level;
                                    this.voice.board.prefs.muted = false;
                                    this.edit_board(json!({"volume":level,"muted":false}), cx);
                                })),
                        ),
                    )
                    .child(format!("%{volume:.0}")),
            )
            .child(
                div()
                    .pt(px(8.))
                    .border_t_1()
                    .border_color(Theme::border_default())
                    .flex()
                    .items_center()
                    .child(tr("soundboard.entrance"))
                    .child(div().flex_1())
                    .child(
                        div()
                            .id("board-scope")
                            .max_w(px(154.))
                            .truncate()
                            .text_color(Theme::text_secondary())
                            .child(scope)
                            .when(settings, |d| {
                                d.cursor_pointer().on_click(cx.listener(|this, _, _, cx| {
                                    let b = &mut this.voice.board;
                                    b.pick_guild = !b.pick_guild;
                                    b.choices = false;
                                    cx.notify()
                                }))
                            }),
                    )
                    .when(settings, |d| {
                        d.child(icon("icons/lucide-chevron-down.svg", 14., Theme::text_secondary()))
                    }),
            )
            .when(settings && self.voice.board.pick_guild, |panel| {
                let mut list = div()
                    .id("board-servers")
                    .max_h(px(184.))
                    .flex()
                    .flex_col()
                    .overflow_y_scroll();
                let mut servers = vec![(String::new(), tr("discover.allServers").to_string())];
                if let Some(data) = self.data() {
                    servers.extend(data.guilds.iter().map(|g| (g.id.clone(), g.name.clone())));
                }
                for (id, label) in servers {
                    list = list.child(
                        div()
                            .id(SharedString::from(format!("board-scope-{id}")))
                            .flex_none()
                            .px(px(8.))
                            .py(px(6.))
                            .rounded(px(6.))
                            .cursor_pointer()
                            .hover(|d| d.bg(Theme::surface_inset()))
                            .child(label)
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.voice.board.settings_guild = id.clone();
                                this.voice.board.pick_guild = false;
                                cx.notify();
                            })),
                    );
                }
                panel.child(list)
            })
            .child(
                div()
                    .text_size(px(12.))
                    .text_color(Theme::text_secondary())
                    .child(tr("soundboard.entryDescription")),
            )
            .child(
                div()
                    .id("board-entrance")
                    .h(px(36.))
                    .rounded(px(8.))
                    .px(px(10.))
                    .flex()
                    .items_center()
                    .cursor_pointer()
                    .bg(Theme::surface_inset())
                    .child(div().flex_1().truncate().child(label))
                    .child(icon("icons/lucide-chevron-down.svg", 14., Theme::text_secondary()))
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.voice.board.pick_guild = false;
                        this.voice.board.choices = !this.voice.board.choices;
                        if this.voice.board.choices {
                            this.ensure_board_prefs(true, cx);
                            this.load_voice_sounds(cx);
                        }
                        cx.notify()
                    })),
            );
        if self.voice.board.choices && ready {
            let mut list = div()
                .id("board-choices")
                .w_full()
                .max_h(px(206.))
                .flex()
                .flex_col()
                .overflow_y_scroll();
            let mut choices = vec![(String::new(), tr("common.disabled").to_string(), None)];
            if !guild.is_empty() {
                let default = globals
                    .iter()
                    .chain(&self.voice.sounds)
                    .find(|s| key(s, "") == prefs.entrance)
                    .cloned();
                choices.insert(0, ("default".into(), tr("common.default").to_string(), default));
            }
            for sound in globals.iter().chain(&self.voice.sounds).filter(|s| s.available) {
                let name = self
                    .data()
                    .and_then(|d| d.guilds.iter().find(|g| g.id == sound.guild_id))
                    .map(|g| format!("{} · {}", g.name, sound.name))
                    .unwrap_or_else(|| sound.name.clone());
                choices.push((
                    key(sound, &guild),
                    format!("{}  {name}", sound.emoji),
                    Some(sound.clone()),
                ));
            }
            for (id, name, sound) in choices {
                let target = guild.clone();
                list = list.child(
                    div()
                        .id(SharedString::from(format!("entry-{id}")))
                        .h(px(31.))
                        .flex_none()
                        .flex()
                        .items_center()
                        .px(px(6.))
                        .rounded(px(6.))
                        .cursor_pointer()
                        .hover(|d| d.bg(Theme::surface_inset()))
                        .child(div().truncate().child(name))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.voice.board.choices = false;
                            let prefs = &mut this.voice.board.prefs;
                            let patch = if target.is_empty() {
                                prefs.entrance = id.clone();
                                json!({"entrance":id})
                            } else {
                                if id == "default" {
                                    prefs.guilds.remove(&target);
                                } else {
                                    prefs.guilds.insert(target.clone(), id.clone());
                                }
                                json!({"guilds":{(target.clone()):id}})
                            };
                            this.edit_board(patch, cx);
                            this.voice.board.stop_preview();
                            if let Some(sound) = &sound {
                                this.preview_board(sound.clone(), cx);
                            }
                        })),
                );
            }
            panel = panel.child(list);
        }
        panel.into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::{size, Modifiers, TestAppContext};

    #[gpui::test]
    fn soundboard_picker_matches_web_layout(cx: &mut TestAppContext) {
        cx.update(jubbio_ui::init);
        let (view, visual) = cx.add_window_view(|_, cx| {
            let mut view = HomeView::create(cx, false);
            view.bench_start("shell".into(), cx);
            view.bench = None;
            // The voice controls sit above the user panel in vertical navigation.
            view.data_mut().unwrap().me.settings = json!({"appearance": {"navigationLayout": "vertical"}});
            view.voice_prepare_join("123".into(), "456".into(), "Voice".into());
            view.voice.status = crate::voice::VoiceStatus::Joined;
            view.voice.snapshot.can_speak = true;
            view.voice.board.ready = true;
            view.voice.board.loaded = Some(std::time::Instant::now());
            view
        });
        visual.simulate_resize(size(px(1280.), px(900.)));
        visual.run_until_parked();
        let trigger = visual.debug_bounds("voice-hud-board").unwrap();
        assert!(trigger.left() < visual.debug_bounds("voice-toggle-screen").unwrap().left());
        visual.update(|window, cx| view.update(cx, |this, cx| this.open_board_from("voice-hud-board", window, cx)));
        visual.run_until_parked();
        let panel = visual
            .debug_bounds("soundboard-panel")
            .expect("picker above voice controls");
        let header = visual.debug_bounds("board-header").unwrap();
        let rail = visual.debug_bounds("board-rail").unwrap();
        let title = visual.debug_bounds("board-group-global").unwrap();
        let first = visual.debug_bounds("board-global-jb:boing").unwrap();
        let second = visual.debug_bounds("board-global-jb:meow").unwrap();
        let last = visual.debug_bounds("board-global-jb:wah-wah").unwrap();
        let settings = visual.debug_bounds("board-settings").unwrap();
        assert_eq!(panel.size, size(px(478.), px(486.)));
        assert_eq!(settings.size, size(px(36.), px(36.)));
        assert_eq!(header.right() - settings.right(), px(8.));
        assert_eq!(header.size.height, px(48.));
        assert_eq!(rail.top(), header.bottom());
        assert_eq!(rail.size.width, px(48.));
        assert_eq!(title.size.height, px(36.));
        assert_eq!(first.top(), title.bottom() + px(4.));
        assert_eq!(first.size, size(px(199.), px(48.)));
        assert_eq!(second.left(), first.right() + px(6.));
        assert_eq!(last.top(), first.top() + px(108.));
        assert_eq!(last.left(), second.left());
        assert_eq!(last.size, first.size);
        assert!(visual.debug_bounds("board-global-jb:boing-listen").is_some());
        assert!(visual.debug_bounds("board-global-jb:boing-star").is_none());
        visual.simulate_mouse_move(first.center(), None, Modifiers::default());
        visual.run_until_parked();
        assert!(visual.debug_bounds("board-global-jb:boing-star").is_some());
        assert!(visual.debug_bounds("board-global-jb:meow-star").is_none());
    }

    #[test]
    fn soundboard_picker_uses_web_emoji_atlas() {
        for sound in wire::recordings() {
            assert!(
                crate::chat::emoji_picker::sprites::find_native(&sound.emoji).is_some(),
                "{}",
                sound.id
            );
        }
    }
}
