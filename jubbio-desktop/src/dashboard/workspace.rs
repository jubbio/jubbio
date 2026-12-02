use super::*;
use crate::rest::settings_model::DashboardWidget;

pub(super) struct WidgetResize {
    id: String,
    start: gpui::Point<gpui::Pixels>,
    size: gpui::Size<gpui::Pixels>,
    grid_width: f32,
    columns: u8,
    horizontal: bool,
}

impl WidgetResize {
    fn apply(&self, position: gpui::Point<gpui::Pixels>, widgets: &mut [DashboardWidget]) -> bool {
        let Some(widget) = widgets.iter_mut().find(|widget| widget.id == self.id) else {
            return false;
        };
        let mut changed = false;
        if self.horizontal && self.columns > 1 {
            let ratio = f32::from(self.size.width + position.x - self.start.x) / self.grid_width.max(1.0);
            let width = if self.columns == 12 {
                if ratio < 0.5 {
                    "small"
                } else if ratio < 5.0 / 6.0 {
                    "wide"
                } else {
                    "full"
                }
            } else if ratio < 0.75 {
                "small"
            } else if widget.width == "full" {
                "full"
            } else {
                "wide"
            };
            if width != widget.width {
                widget.width = width.into();
                changed = true;
            }
        }
        let height = f32::from(self.size.height + position.y - self.start.y);
        let density = if height < 325.0 {
            "compact"
        } else if height < 415.0 {
            "comfortable"
        } else {
            "roomy"
        };
        if density != widget.density.as_deref().unwrap_or("comfortable") {
            widget.density = Some(density.into());
            changed = true;
        }
        changed
    }
}
use crate::{
    theme::alpha,
    ui::{icon, MenuEntry},
};
pub(super) const IDS: [&str; 11] = [
    "todos",
    "quickAccess",
    "scheduled",
    "activity",
    "clock",
    "liveFeed",
    "weather",
    "links",
    "note",
    "focus",
    "quests",
];
pub(super) fn title(id: &str) -> &'static str {
    match id {
        "todos" => "dashboard.widgets.todos.title",
        "quickAccess" => "dashboard.widgets.quickAccess.title",
        "scheduled" => "dashboard.widgets.scheduled.title",
        "activity" => "dashboard.widgets.activity.title",
        "clock" => "dashboard.widgets.clock.title",
        "liveFeed" => "dashboard.widgets.liveFeed.title",
        "weather" => "dashboard.widgets.weather.title",
        "links" => "dashboard.widgets.links.title",
        "note" => "dashboard.widgets.note.title",
        "focus" => "dashboard.widgets.focus.title",
        _ => "dashboard.widgets.quests.title",
    }
}
pub(super) fn glyph(id: &str) -> &'static str {
    match id {
        "todos" | "quests" => "icons/solar-checklist-minimalistic-bold-duotone.svg",
        "quickAccess" => "icons/solar-bolt-bold-duotone.svg",
        "scheduled" => "icons/solar-calendar-date-bold-duotone.svg",
        "activity" => "icons/solar-headphones-round-bold-duotone.svg",
        "clock" => "icons/solar-clock-circle-bold-duotone.svg",
        "liveFeed" => "icons/solar-clapperboard-play-bold-duotone.svg",
        "weather" => "icons/solar-cloud-sun-bold-duotone.svg",
        "links" => "icons/solar-link-round-bold-duotone.svg",
        "note" => "icons/solar-notes-bold-duotone.svg",
        _ => "icons/solar-stopwatch-bold-duotone.svg",
    }
}
pub(super) fn normalize_widgets(widgets: Vec<DashboardWidget>) -> Vec<DashboardWidget> {
    let mut seen = std::collections::HashSet::new();
    widgets
        .into_iter()
        .filter(|w| IDS.contains(&w.id.as_str()) && seen.insert(w.id.clone()))
        .map(|mut w| {
            if !["small", "wide", "full"].contains(&w.width.as_str()) {
                w.width = "small".into();
            }
            if !w
                .palette
                .as_deref()
                .is_none_or(|v| ["cream", "lavender", "navy", "mint", "peach", "plum"].contains(&v))
            {
                w.palette = None;
            }
            if !w
                .appearance
                .as_deref()
                .is_none_or(|v| ["soft", "poster", "outlined"].contains(&v))
            {
                w.appearance = None;
            }
            if !w
                .density
                .as_deref()
                .is_none_or(|v| ["compact", "comfortable", "roomy"].contains(&v))
            {
                w.density = None;
            }
            if w.id != "clock" {
                w.show_clock_face = None;
            }
            w
        })
        .collect()
}
pub(super) fn palette(widget: &DashboardWidget, fallback: CardColors) -> CardColors {
    let name = widget.palette.as_deref().unwrap_or(match widget.id.as_str() {
        "todos" => "cream",
        "quickAccess" => "lavender",
        "scheduled" | "weather" => "navy",
        "activity" | "links" | "quests" => "mint",
        "clock" | "note" => "peach",
        _ => "plum",
    });
    let (fill, ink) = match name {
        "cream" => (0xf3eddc, 0x302d25),
        "lavender" => (0xdfd5ef, 0x322543),
        "navy" => (0x25375b, 0xf0f3ff),
        "mint" => (0xd0e3d8, 0x203a32),
        "peach" => (0xedc9ae, 0x4c3025),
        "plum" => (0x302b38, 0xf6efff),
        _ => return fallback,
    };
    let mut colors = CardColors {
        fill: gpui::rgb(fill),
        ink: gpui::rgb(ink),
    };
    if widget.appearance.as_deref() == Some("outlined") {
        colors.fill = Theme::surface_raised();
        colors.ink = Theme::text_primary();
    }
    if widget.appearance.as_deref() == Some("poster") {
        let a = accent(widget);
        colors.fill = gpui::Rgba {
            r: a.r * 0.35 + 0.0667 * 0.65,
            g: a.g * 0.35 + 0.0745 * 0.65,
            b: a.b * 0.35 + 0.1098 * 0.65,
            a: 1.0,
        };
        colors.ink = gpui::rgb(0xffffff);
    }
    colors
}
/// The palette's tray, border and muted text colours (dashboard.module.css `.card[data-palette]`).
fn library_tones(name: &str) -> (gpui::Rgba, gpui::Rgba, gpui::Rgba) {
    let (overlay, border, muted) = match name {
        "lavender" => (0xcfc0e5, 0xc8b9dc, 0x735e85),
        "navy" => (0x344b75, 0x415476, 0xa1b0d7),
        "mint" => (0xb9d3c5, 0xadc9b9, 0x527063),
        "peach" => (0xdfb797, 0xd9ab8c, 0x805c4b),
        "plum" => (0x473f51, 0x51475e, 0xb8a8c6),
        _ => (0xe6dec8, 0xd6cdb8, 0x726c5d),
    };
    (gpui::rgb(overlay), gpui::rgb(border), gpui::rgb(muted))
}

/// The palette variables the widgets read besides the fill and the ink (`.card[data-palette]`, `[data-appearance]`).
#[derive(Clone, Copy)]
pub(super) struct Tones {
    pub overlay: gpui::Rgba,
    pub border: gpui::Rgba,
    pub muted: gpui::Rgba,
    pub secondary: gpui::Rgba,
}

pub(super) fn tones(widget: Option<&DashboardWidget>) -> Tones {
    let appearance = widget.and_then(|w| w.appearance.as_deref());
    match appearance {
        Some("poster") => {
            return Tones { overlay: gpui::rgba(0xffffff18), border: gpui::rgba(0xffffff38), muted: gpui::rgb(0xb9b7c5), secondary: gpui::rgb(0xe8e7ed) }
        }
        Some("outlined") => {
            return Tones { overlay: gpui::rgba(0x8888881c), border: gpui::rgba(0x88888850), muted: Theme::text_muted(), secondary: Theme::text_secondary() }
        }
        _ => {}
    }
    let name = widget.map_or("cream", |w| w.palette.as_deref().unwrap_or(default_palette(&w.id)));
    let (overlay, border, muted, secondary) = match name {
        "lavender" => (0xcfc0e5, 0xbdacd4, 0x735e85, 0x4d3b62),
        "navy" => (0x344b75, 0x566a90, 0xa1b0d7, 0xd1daf5),
        "mint" => (0xb9d3c5, 0x9dbdad, 0x527063, 0x38564b),
        "peach" => (0xdfb797, 0xcf9f7e, 0x805c4b, 0x684538),
        "plum" => (0x473f51, 0x5d5269, 0xb8a8c6, 0xddd0e9),
        _ => (0xe6dec8, 0xc9bea5, 0x726c5d, 0x484438),
    };
    Tones { overlay: gpui::rgb(overlay), border: gpui::rgb(border), muted: gpui::rgb(muted), secondary: gpui::rgb(secondary) }
}

/// `defaultPalette` of model.ts.
pub(super) fn default_palette(id: &str) -> &'static str {
    match id {
        "todos" => "cream",
        "quickAccess" => "lavender",
        "scheduled" | "weather" => "navy",
        "activity" | "links" | "quests" => "mint",
        "clock" | "note" => "peach",
        _ => "plum",
    }
}

fn widget(id: &str) -> DashboardWidget {
    DashboardWidget {
        id: id.into(),
        width: "small".into(),
        palette: None,
        appearance: None,
        density: None,
        show_clock_face: None,
    }
}
impl HomeView {
    /// The floating toolbar of Dashboard.tsx: "Özelleştir", or while editing "Varsayılan düzen" (from 672px of board on),
    /// "Widget ekle" (label from 448px), "Vazgeç" and "Kaydet". Everything is disabled while a save runs.
    pub(super) fn dashboard_workspace_controls(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let (editing, saving, loaded) = self.home_dash.as_ref().map_or((false, false, false), |s| {
            (s.draft.is_some(), s.saving, matches!(s.settings, Fetch::Ready(_)))
        });
        let board = self.viewport_w - self.panel_width(self.viewport_w, self.nav_vertical(), false);
        let action = |id: &'static str, off: bool| {
            div()
                .id(id)
                .h(px(32.0))
                .px(px(10.0))
                .flex()
                .items_center()
                .justify_center()
                .gap(px(8.0))
                .rounded(px(6.0))
                .text_size(px(12.0))
                .line_height(px(16.0))
                .font_weight(FontWeight::MEDIUM)
                .text_color(Theme::text_secondary())
                .when(off, |d| d.opacity(0.5))
                .when(!off, |d| d.cursor_pointer().hover(|s| s.bg(Theme::interactive_hover())))
        };
        let mut row = div()
            .flex()
            .flex_wrap()
            .items_center()
            .justify_end()
            .gap(px(4.0))
            .p(px(4.0))
            .rounded(px(12.0))
            .border_1()
            .border_color(Theme::border_subtle())
            .bg(alpha(Theme::surface_raised(), 0.95))
            .shadow_lg();
        if editing {
            if board >= 672.0 {
                row = row.child(
                    action("dashboard-reset", saving)
                        .child(crate::i18n::tr("dashboard.reset"))
                        .on_click(cx.listener(|this, _, _, cx| {
                            if let Some(state) = this.home_dash.as_mut() {
                                if !state.saving {
                                    state.draft = Some(default_widgets());
                                }
                            }
                            cx.notify();
                        })),
                );
            }
            row = row
                .child(
                    action("dashboard-add", saving)
                        .child(icon("icons/lucide-plus.svg", 16.0, Theme::text_secondary()))
                        .when(board >= 448.0, |d| d.child(crate::i18n::tr("dashboard.addWidget")))
                        .on_click(cx.listener(|this, _, _, cx| {
                            if let Some(s) = this.home_dash.as_mut().filter(|s| !s.saving) {
                                s.library = true;
                            }
                            cx.notify();
                        })),
                )
                .child(action("dashboard-cancel", saving).child(crate::i18n::tr("dashboard.cancel")).on_click(cx.listener(
                    |this, _, _, cx| {
                        if let Some(s) = this.home_dash.as_mut().filter(|s| !s.saving) {
                            s.draft = None;
                            s.library = false;
                            s.dragged = None;
                        }
                        cx.notify();
                    },
                )))
                .child(
                    action("dashboard-save", saving)
                        .border_1()
                        .border_color(Theme::border_default())
                        .bg(Theme::surface_overlay())
                        .child(icon("icons/lucide-check.svg", 14.0, Theme::text_secondary()))
                        .child(crate::i18n::tr(if saving { "dashboard.saving" } else { "dashboard.save" }))
                        .on_click(cx.listener(|this, _, _, cx| this.dashboard_save_layout(cx))),
                );
        } else {
            row = row.child(
                action("dashboard-customize", !loaded || saving)
                    .child(icon("icons/lucide-settings-2.svg", 16.0, Theme::text_secondary()))
                    .child(crate::i18n::tr("dashboard.customize"))
                    .on_click(cx.listener(|this, _, _, cx| {
                        if let Some(state) = this.home_dash.as_mut().filter(|s| !s.saving) {
                            if let Fetch::Ready(data) = &state.settings {
                                state.draft = Some(effective_widgets(data, &state.quests_data));
                            }
                        }
                        cx.notify();
                    })),
            );
        }
        row.into_any_element()
    }
    pub(super) fn dashboard_save_layout(&mut self, cx: &mut Context<Self>) {
        let Some(widgets) = self.home_dash.as_ref().and_then(|s| s.draft.clone()) else {
            return;
        };
        let account = self.realtime.generation;
        if let Some(state) = self.home_dash.as_mut() {
            if state.saving {
                return;
            }
            state.saving = true;
        }
        let hidden = !widgets.iter().any(|w| w.id == "quests");
        let saved = widgets.clone();
        self.run_in_background(
            move |api| {
                crate::rest::settings::update_home_settings(
                    &api,
                    HomeSettingsPatch {
                        dashboard: Some(DashboardSettingsPatch {
                            widgets: Some(widgets),
                            hide_task_widget: Some(hidden),
                            ..Default::default()
                        }),
                        ..Default::default()
                    },
                    None,
                )
            },
            move |this, result, cx| {
                if this.realtime.generation != account {
                    return;
                }
                if let Some(state) = this.home_dash.as_mut() {
                    state.saving = false;
                    if result.is_ok() {
                        if let Fetch::Ready(data) = &mut state.settings {
                            data.widgets = saved;
                            data.hide_task_widget = hidden;
                        }
                        state.draft = None;
                        state.library = false;
                    } else {
                        // the draft stays, like React's failed save
                        this.toast(crate::auth::ToastKind::Error, crate::i18n::tr("dashboard.saveFailed"), "", cx);
                    }
                }
                cx.notify();
            },
            cx,
        );
    }
    pub(crate) fn dashboard_widget_picked(&mut self, id: &str, action: &str, cx: &mut Context<Self>) {
        let Some(state) = self.home_dash.as_mut() else { return };
        let Some(widgets) = state.draft.as_mut() else { return };
        if action == "remove" {
            widgets.retain(|w| w.id != id);
        } else if let Some(widget) = widgets.iter_mut().find(|w| w.id == id) {
            if let Some(value) = action.strip_prefix("width:") {
                widget.width = value.into();
            }
            if let Some(value) = action.strip_prefix("palette:") {
                widget.palette = Some(value.into());
            }
            if let Some(value) = action.strip_prefix("density:") {
                widget.density = Some(value.into());
            }
            if let Some(value) = action.strip_prefix("appearance:") {
                widget.appearance = Some(value.into());
            }
            if action == "clock-face" {
                widget.show_clock_face = Some(!widget.show_clock_face.unwrap_or(true));
            }
        }
        cx.notify();
    }
    fn dashboard_widget_menu(&mut self, widget: DashboardWidget, window: &mut Window, cx: &mut Context<Self>) {
        // `Widget` of Dashboard.tsx: the three widths first, then (not for the bare clock and weather) the design submenus, the
        // clock face switch and "Kaldır".
        let bare = widget.id == "clock" || widget.id == "weather";
        let mut entries: Vec<MenuEntry> = ["small", "wide", "full"]
            .map(|value| {
                MenuEntry::item(format!("width:{value}"), crate::i18n::tr(match value {
                    "small" => "dashboard.width.small",
                    "wide" => "dashboard.width.wide",
                    _ => "dashboard.width.full",
                }))
                .selected(widget.width == value)
            })
            .into();
        if !bare {
            entries.push(MenuEntry::separator());
            let default_palette = default_palette(&widget.id);
            entries.push(MenuEntry::item("palettes", crate::i18n::tr("dashboard.design.palette")).submenu(
                ["cream", "lavender", "navy", "mint", "peach", "plum"]
                    .map(|value| {
                        MenuEntry::item(
                            format!("palette:{value}"),
                            crate::i18n::tr(match value {
                                "cream" => "dashboard.design.cream",
                                "lavender" => "dashboard.design.lavender",
                                "navy" => "dashboard.design.navy",
                                "mint" => "dashboard.design.mint",
                                "peach" => "dashboard.design.peach",
                                _ => "dashboard.design.plum",
                            }),
                        )
                        .checked(widget.palette.as_deref().unwrap_or(default_palette) == value)
                    })
                    .into(),
            ));
            entries.push(MenuEntry::item("appearance", crate::i18n::tr("dashboard.design.appearance")).submenu(
                ["soft", "poster", "outlined"]
                    .map(|value| {
                        MenuEntry::item(
                            format!("appearance:{value}"),
                            crate::i18n::tr(match value {
                                "poster" => "dashboard.design.poster",
                                "outlined" => "dashboard.design.outlined",
                                _ => "dashboard.design.soft",
                            }),
                        )
                        .checked(widget.appearance.as_deref().unwrap_or("soft") == value)
                    })
                    .into(),
            ));
            entries.push(MenuEntry::item("density", crate::i18n::tr("dashboard.design.density")).submenu(
                ["compact", "comfortable", "roomy"]
                    .map(|value| {
                        MenuEntry::item(
                            format!("density:{value}"),
                            crate::i18n::tr(match value {
                                "compact" => "dashboard.design.compact",
                                "roomy" => "dashboard.design.roomy",
                                _ => "dashboard.design.comfortable",
                            }),
                        )
                        .checked(widget.density.as_deref().unwrap_or("comfortable") == value)
                    })
                    .into(),
            ));
        }
        if widget.id == "clock" {
            entries.push(
                MenuEntry::item("clock-face", crate::i18n::tr("dashboard.design.showClockFace"))
                    .selected(widget.show_clock_face.unwrap_or(true)),
            );
        }
        entries.push(MenuEntry::separator());
        entries.push(MenuEntry::item("remove", crate::i18n::tr("dashboard.remove")).icon("icons/lucide-x.svg"));
        self.show_menu(
            crate::menus::Owner::DashboardWidget(widget.id),
            entries,
            Vec::new(),
            window.mouse_position(),
            window,
            cx,
        );
    }
    pub(super) fn dashboard_workspace(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let settings = self.home_dash.as_ref().and_then(|s| match &s.settings {
            Fetch::Ready(data) => Some(data.clone()),
            _ => None,
        });
        let Some(settings) = settings else {
            return div()
                .h(px(280.0))
                .w_full()
                .rounded(px(22.0))
                .bg(Theme::surface_raised())
                .into_any_element();
        };
        let editing = self.home_dash.as_ref().is_some_and(|s| s.draft.is_some());
        let state = self.home_dash.as_ref().unwrap();
        let widgets = state
            .draft
            .clone()
            .unwrap_or_else(|| effective_widgets(&settings, &state.quests_data));
        // Use the same sidebar width as the shell. Reading the last painted board width here
        // coupled the next layout to the previous frame and could schedule redundant redraws.
        let window_width = f32::from(window.viewport_size().width);
        let sidebar_width = self.panel_width(window_width, self.nav_vertical(), false);
        let available = (window_width - sidebar_width - 2.0 * DASHBOARD_SIDE_PADDING).max(1.0);
        let units = if available >= 896.0 {
            12.0
        } else if available >= 576.0 {
            6.0
        } else {
            1.0
        };
        let mut board = div().relative().w_full().flex().flex_col().gap(px(20.0));
        let mut row = div().w_full().flex().gap(px(20.0));
        let mut used = 0.0;
        if widgets.is_empty() {
            board =
                board.child(self.dashboard_empty((f32::from(window.viewport_size().height) - 145.0).max(250.0), cx));
        }
        for widget in &widgets {
            let span = if units == 1.0 {
                1.0
            } else {
                match widget.width.as_str() {
                    "full" => units,
                    "wide" => {
                        if units == 12.0 {
                            8.0
                        } else {
                            6.0
                        }
                    }
                    _ => {
                        if units == 12.0 {
                            4.0
                        } else {
                            3.0
                        }
                    }
                }
            };
            if used + span > units {
                board = board.child(row);
                row = div().w_full().flex().gap(px(20.0));
                used = 0.0;
            }
            let width = (available + 20.0) * span / units - 20.0;
            used += span;
            if let Some(state) = self.home_dash.as_mut() {
                state.rendering_widget = Some(widget.clone());
                state.rendering_width = width;
            }
            let content = match widget.id.as_str() {
                "todos" => self.dashboard_todos_card(cx),
                "quickAccess" => self.dashboard_quick_card(cx),
                "note" => self.dashboard_note_card(cx),
                "scheduled" => self.dashboard_scheduled_card(cx),
                "activity" => self.dashboard_activity_widget(cx),
                "quests" => self.dashboard_quests_widget(cx),
                "liveFeed" => self.dashboard_live_widget(cx),
                _ => self.dashboard_extra_widget(widget, window, cx),
            };
            let id = widget.id.clone();
            let menu_widget = widget.clone();
            let key = format!("dashboard-widget-{id}");
            let mut card = div()
                .id(SharedString::from(key.clone()))
                .relative()
                .w(px(width))
                .flex_none()
                .min_w_0()
                .child(crate::ui::anchor::surface_probe(key))
                .child(content);
            if editing {
                let grab = id.clone();
                card = card.child(
                    div()
                        .absolute()
                        .top(px(6.0))
                        .right(px(8.0))
                        .flex()
                        .items_center()
                        .gap(px(4.0))
                        .child(
                            div()
                                .id("widget-drag")
                                .size(px(28.0))
                                .flex()
                                .items_center()
                                .justify_center()
                                .cursor(gpui::CursorStyle::OpenHand)
                                .child(icon("icons/lucide-grip-vertical.svg", 16.0, Theme::text_secondary()))
                                .on_mouse_down(
                                    gpui::MouseButton::Left,
                                    cx.listener(move |this, _, _, cx| {
                                        if let Some(s) = this.home_dash.as_mut() {
                                            s.dragged = Some(grab.clone());
                                        }
                                        cx.stop_propagation();
                                        cx.notify();
                                    }),
                                ),
                        )
                        .child(
                            div()
                                .id("widget-menu")
                                .size(px(28.0))
                                .rounded(px(6.0))
                                .bg(alpha(Theme::surface_base(), 0.2))
                                .flex()
                                .items_center()
                                .justify_center()
                                .cursor_pointer()
                                .child(icon("icons/lucide-more-horizontal.svg", 16.0, Theme::text_secondary()))
                                .on_click(cx.listener(move |this, _, window, cx| {
                                    cx.stop_propagation();
                                    this.dashboard_widget_menu(menu_widget.clone(), window, cx);
                                })),
                        ),
                );
                for horizontal in [false, true] {
                    let widget_id = id.clone();
                    let handle = div()
                        .id(if horizontal { "resize-corner" } else { "resize-bottom" })
                        .absolute()
                        .bottom_0()
                        .h(px(12.0))
                        .cursor(if horizontal && units > 1.0 {
                            gpui::CursorStyle::ResizeUpLeftDownRight
                        } else {
                            gpui::CursorStyle::ResizeUpDown
                        })
                        .hover(|style| style.bg(alpha(Theme::accent_primary(), 0.2)))
                        .when(horizontal, |d| d.right_0().w(px(20.0)))
                        .when(!horizontal, |d| d.left(px(16.0)).right(px(20.0)))
                        .on_mouse_down(
                            gpui::MouseButton::Left,
                            cx.listener(move |this, event: &gpui::MouseDownEvent, _, cx| {
                                let Some(bounds) = crate::ui::anchor::bounds(&format!("dashboard-widget-{widget_id}"))
                                else {
                                    return;
                                };
                                if let Some(state) = this.home_dash.as_mut() {
                                    state.resize = Some(WidgetResize {
                                        id: widget_id.clone(),
                                        start: event.position,
                                        size: bounds.size,
                                        grid_width: available,
                                        columns: units as u8,
                                        horizontal,
                                    });
                                }
                                cx.stop_propagation();
                            }),
                        );
                    card = card.child(handle);
                }
            }
            row = row.child(card);
        }
        if used > 0.0 {
            board = board.child(row);
        }
        if let Some(state) = self.home_dash.as_mut() {
            state.rendering_widget = None;
        }
        let library = self.home_dash.as_ref().is_some_and(|s| s.library);
        if library {
            board = board.child(self.dashboard_library(cx));
        }
        if self.home_dash.as_ref().is_some_and(|s| s.link_dialog) {
            board = board.child(self.dashboard_link_dialog(cx));
        }
        if self.home_dash.as_ref().and_then(|s| s.editor.as_ref()).is_some_and(|editor| editor.from_composer.is_none()) {
            board = board.child(self.dashboard_editor_dialog(window, cx));
        }
        let entity = cx.entity();
        board = board.child(
            gpui::canvas(
                |_, _, _| (),
                move |_, _, window, _| {
                    let move_view = entity.clone();
                    window.on_mouse_event(move |event: &gpui::MouseMoveEvent, phase, _, cx| {
                        if phase != gpui::DispatchPhase::Capture {
                            return;
                        }
                        move_view.update(cx, |this, cx| {
                            let Some(state) = this.home_dash.as_mut() else { return };
                            if event.pressed_button != Some(gpui::MouseButton::Left) {
                                if state.resize.take().is_some() || state.dragged.take().is_some() {
                                    cx.notify();
                                }
                                return;
                            }
                            if let (Some(resize), Some(widgets)) = (&state.resize, &mut state.draft) {
                                if resize.apply(event.position, widgets) {
                                    cx.notify();
                                }
                                cx.stop_propagation();
                            }
                        });
                    });
                    let entity = entity.clone();
                    window.on_mouse_event(move |event: &gpui::MouseUpEvent, phase, _, cx| {
                        if phase != gpui::DispatchPhase::Capture || event.button != gpui::MouseButton::Left {
                            return;
                        }
                        entity.update(cx, |this, cx| {
                            let Some(state) = this.home_dash.as_mut() else { return };
                            if let Some(resize) = state.resize.take() {
                                if let Some(widgets) = &mut state.draft {
                                    resize.apply(event.position, widgets);
                                }
                                cx.notify();
                                cx.stop_propagation();
                                return;
                            }
                            let Some(dragged) = state.dragged.take() else { return };
                            if let Some(items) = state.draft.as_mut() {
                                let target = items.iter().position(|w| {
                                    crate::ui::anchor::bounds(&format!("dashboard-widget-{}", w.id))
                                        .is_some_and(|b| b.contains(&event.position))
                                });
                                if let Some((from, to)) = items.iter().position(|w| w.id == dragged).zip(target) {
                                    let widget = items.remove(from);
                                    items.insert(to, widget);
                                }
                            }
                            cx.notify();
                            cx.stop_propagation();
                        });
                    });
                },
            )
            .absolute()
            .inset_0(),
        );
        board.into_any_element()
    }
    fn dashboard_empty(&self, height: f32, cx: &mut Context<Self>) -> AnyElement {
        div()
            .w_full()
            .h(px(height))
            .relative()
            .flex()
            .items_center()
            .justify_center()
            .gap(px(32.0))
            .child(art::empty_stack())
            .child(
                div()
                    .max_w(px(240.0))
                    .flex()
                    .flex_col()
                    .gap(px(12.0))
                    .child(
                        div()
                            .text_size(px(14.0))
                            .line_height(px(22.0))
                            .text_color(Theme::text_secondary())
                            .child(crate::i18n::tr("dashboard.empty")),
                    )
                    .child(
                        div()
                            .id("empty-add-widget")
                            .flex()
                            .items_center()
                            .gap(px(6.0))
                            .cursor_pointer()
                            .text_size(px(13.0))
                            .text_color(Theme::text_link())
                            .child(icon("icons/lucide-plus.svg", 16.0, Theme::text_link()))
                            .child(crate::i18n::tr("dashboard.addWidget"))
                            .on_click(cx.listener(|this, _, _, cx| {
                                if let Some(state) = this.home_dash.as_mut() {
                                    state.draft = Some(Vec::new());
                                    state.library = true;
                                }
                                cx.notify();
                            })),
                    ),
            )
            .into_any_element()
    }
    fn dashboard_library(&self, cx: &mut Context<Self>) -> AnyElement {
        let view = cx.entity();
        let widgets = self
            .home_dash
            .as_ref()
            .and_then(|s| s.draft.clone())
            .unwrap_or_default();
        let mut list = div()
            .id("widget-library-list")
            .max_h(px((self.viewport_h * 0.65).max(220.0)))
            .overflow_y_scroll()
            .grid()
            .grid_cols(if self.viewport_w < 690.0 { 1 } else { 2 })
            .gap(px(12.0));
        for id in IDS {
            let added = widgets.iter().any(|w| w.id == id);
            let config = widget(id);
            let colors = palette(&config, TODOS);
            let accent = accent(&config);
            let (overlay, border, muted) = library_tones(default_palette(id));
            list = list.child(
                // `libraryCard`: 18px radius, 12px padding, the art in a 104px tray, title + description, a round badge on the corner
                div()
                    .id(SharedString::from(format!("library-{id}")))
                    .relative()
                    .w_full()
                    .flex()
                    .flex_col()
                    .gap(px(12.0))
                    .p(px(12.0))
                    .rounded(px(18.0))
                    .border_1()
                    .border_color(border)
                    .bg(colors.fill)
                    .child(
                        div()
                            .h(px(104.0))
                            .w_full()
                            .flex()
                            .items_center()
                            .justify_center()
                            .rounded(px(12.0))
                            .bg(overlay)
                            .overflow_hidden()
                            .when(added, |d| d.opacity(0.5))
                            .child(art::preview(id, accent)),
                    )
                    .child(
                        div()
                            .px(px(4.0))
                            .pb(px(4.0))
                            .min_w_0()
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap(px(8.0))
                                    .text_size(px(14.0))
                                    .line_height(px(20.0))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(colors.ink)
                                    .child(icon(glyph(id), 16.0, accent))
                                    .child(crate::i18n::tr(title(id))),
                            )
                            .child(
                                div()
                                    .mt(px(6.0))
                                    .text_size(px(12.0))
                                    .line_height(px(19.5))
                                    .text_color(muted)
                                    .child(crate::i18n::tr_dynamic(&format!("dashboard.widgets.{id}.description"))),
                            ),
                    )
                    .child(
                        div()
                            .absolute()
                            .top(px(18.0))
                            .right(px(18.0))
                            .size(px(28.0))
                            .flex()
                            .items_center()
                            .justify_center()
                            .rounded_full()
                            .bg(if added { overlay } else { accent })
                            .shadow_sm()
                            .child(icon(
                                if added { "icons/lucide-check.svg" } else { "icons/lucide-plus.svg" },
                                16.0,
                                if added { muted } else { colors.fill },
                            )),
                    )
                    .when(!added, |d| {
                        d.cursor_pointer().on_click(cx.listener(move |this, _, _, cx| {
                            if let Some(state) = this.home_dash.as_mut() {
                                if let Some(draft) = state.draft.as_mut() {
                                    if !draft.iter().any(|w| w.id == id) {
                                        draft.push(config.clone());
                                    }
                                }
                                state.library = false;
                            }
                            cx.notify();
                        }))
                    }),
            );
        }
        crate::ui::Dialog::new("widget-library")
            .plain()
            .max_width(672.0)
            .on_dismiss(move |_, cx| {
                view.update(cx, |this, cx| {
                    if let Some(s) = this.home_dash.as_mut() {
                        s.library = false;
                    }
                    cx.notify();
                })
            })
            .child(
                div()
                    .p(px(24.0))
                    .flex()
                    .flex_col()
                    .gap(px(16.0))
                    .child(
                        div()
                            .text_size(px(18.0))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(Theme::text_primary())
                            .child(crate::i18n::tr("dashboard.addWidget")),
                    )
                    .child(
                        div()
                            .text_size(px(13.0))
                            .text_color(Theme::text_muted())
                            .child(crate::i18n::tr("dashboard.libraryHint")),
                    )
                    .child(list),
            )
            .into_any_element()
    }
}

pub(super) fn accent(w: &DashboardWidget) -> gpui::Rgba {
    gpui::rgb(
        match w.palette.as_deref().unwrap_or(match w.id.as_str() {
            "todos" => "cream",
            "quickAccess" => "lavender",
            "scheduled" | "weather" => "navy",
            "activity" | "links" | "quests" => "mint",
            "clock" | "note" => "peach",
            _ => "plum",
        }) {
            "cream" => 0x766539,
            "lavender" => 0x7952a0,
            "navy" => 0xc3d4ff,
            "mint" => 0x3d7259,
            "peach" => 0x93583e,
            _ => 0xd5b6ed,
        },
    )
}

fn default_widgets() -> Vec<DashboardWidget> {
    [
        ("todos", "wide"),
        ("quickAccess", "small"),
        ("scheduled", "wide"),
        ("activity", "small"),
    ]
    .into_iter()
    .map(|(id, width)| DashboardWidget {
        width: width.into(),
        ..widget(id)
    })
    .collect()
}

fn effective_widgets(settings: &DashboardSettings, quests: &serde_json::Value) -> Vec<DashboardWidget> {
    let has_tasks = super::content::has_tasks(quests);
    // React `widgetsWithTasks`: only what the saved layout holds; quests drop out when there are no tasks. Nothing is added.
    let mut widgets = settings.widgets.clone();
    widgets.retain(|widget| widget.id != "quests" || has_tasks);
    widgets
}
