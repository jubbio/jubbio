use super::*;
use crate::rest::settings_model::{DashboardWidget, WidgetAnchor};

type Position = gpui::Point<gpui::Pixels>;

const GRID_GAP: f32 = 20.0;
const ROW_PITCH: f32 = 30.0;
const MAX_ANCHOR_ROW: usize = 160;

enum DropTarget {
    Widget(String),
    Empty(Slot),
}

pub(super) struct Drag {
    id: String,
    start: Position,
    current: Position,
    keyboard: bool,
    target: Option<DropTarget>,
}

impl Drag {
    fn active(&self) -> bool {
        let delta = self.current - self.start;
        self.keyboard || f32::from(delta.x).hypot(f32::from(delta.y)) >= 6.0
    }

    fn target_id(&self) -> Option<&str> {
        match &self.target {
            Some(DropTarget::Widget(id)) => Some(id),
            _ => None,
        }
    }

    fn update_pointer(
        &mut self,
        position: Position,
        origin: Position,
        scroll: &ScrollHandle,
        layout: &BoardLayout,
        items: &[DashboardWidget],
    ) {
        self.current = position - scroll.offset();
        self.target = if self.active() && scroll.bounds().contains(&position) {
            layout.target_at(items, &self.id, position - origin, self.current - self.start)
        } else {
            None
        };
    }
}

fn move_widget(items: &mut Vec<DashboardWidget>, from: &str, to: &str) {
    let start = items.iter().position(|w| w.id == from);
    let end = items.iter().position(|w| w.id == to);
    if let Some((start, end)) = start.zip(end) {
        if start == end {
            return;
        }
        // Explicit sorting replaces the previous spatial layout.
        for item in items.iter_mut() {
            item.anchor = None;
        }
        let item = items.remove(start);
        items.insert(end, item);
    }
}

fn keyboard_drag(state: &mut DashboardState, id: &str, key: &str) -> bool {
    let Some(items) = state.draft.as_mut() else {
        return false;
    };
    if key == "space" || key == "enter" {
        if let Some(drag) = state.dragged.take() {
            if let Some(target) = drag.target_id() {
                move_widget(items, &drag.id, target);
            }
        } else {
            state.dragged = Some(Drag {
                id: id.into(),
                keyboard: true,
                start: Position::default(),
                current: Position::default(),
                target: Some(DropTarget::Widget(id.into())),
            });
        }
        return true;
    }
    if key == "escape" {
        return state.dragged.take().is_some();
    }
    let Some(drag) = state.dragged.as_mut().filter(|d| d.keyboard) else {
        return false;
    };
    let center = |id: &str| crate::ui::anchor::bounds(&format!("dashboard-widget-{id}")).map(|b| b.center());
    let Some(origin) = center(drag.target_id().unwrap_or(id)) else {
        return false;
    };
    if !matches!(key, "left" | "right" | "up" | "down") {
        return false;
    }
    let nearest = items
        .iter()
        .filter_map(|w| {
            let offset = center(&w.id)? - origin;
            let (x, y) = (f32::from(offset.x), f32::from(offset.y));
            let forward = match key {
                "left" => -x,
                "right" => x,
                "up" => -y,
                _ => y,
            };
            (forward > 0.0).then_some((x.hypot(y), &w.id))
        })
        .min_by(|a, b| a.0.total_cmp(&b.0));
    if let Some((_, target)) = nearest {
        drag.target = Some(DropTarget::Widget(target.clone()));
    }
    true
}

// The hit areas stay invisible. Only the centered marker (or corner) fades.
struct ResizeFade {
    hovered: bool,
    from: f32,
    started: std::time::Instant,
}

impl ResizeFade {
    fn value(&self, now: std::time::Instant) -> f32 {
        let target = if self.hovered { 1. } else { 0. };
        let t = now.duration_since(self.started).as_secs_f32() / 0.15;
        if t >= 1. || self.from == target {
            return target;
        }
        self.from + (target - self.from) * crate::voice::motion::cubic_bezier(0.25, 0.1, 0.25, 1., t)
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum ResizeHandle {
    Left,
    Right,
    Bottom,
    Corner,
}

pub(super) struct WidgetResize {
    id: String,
    start: gpui::Point<gpui::Pixels>,
    size: gpui::Size<gpui::Pixels>,
    grid_width: f32,
    origin: WidgetAnchor,
    handle: ResizeHandle,
}

impl WidgetResize {
    fn apply(&self, position: gpui::Point<gpui::Pixels>, widgets: &mut [DashboardWidget]) -> bool {
        let Some(widget) = widgets.iter_mut().find(|widget| widget.id == self.id) else {
            return false;
        };
        let mut changed = false;
        if self.handle != ResizeHandle::Bottom && self.origin.columns > 1 {
            let delta = if self.handle == ResizeHandle::Left {
                self.start.x - position.x
            } else {
                position.x - self.start.x
            };
            let ratio = f32::from(self.size.width + delta) / self.grid_width.max(1.0);
            let width = if self.origin.columns == 12 {
                if ratio <= 0.5 {
                    "small"
                } else if ratio <= 5.0 / 6.0 {
                    "wide"
                } else {
                    "full"
                }
            } else if ratio <= 0.75 {
                "small"
            } else if widget.width == "full" {
                "full"
            } else {
                "wide"
            };
            let width = if self.handle == ResizeHandle::Left && span(width, self.origin.columns) > self.origin.end {
                if self.origin.columns == 12 && self.origin.end >= 8 {
                    "wide"
                } else {
                    "small"
                }
            } else {
                width
            };
            if width != widget.width {
                widget.anchor = if self.handle == ResizeHandle::Left {
                    Some(self.origin)
                } else {
                    None
                };
                widget.width = width.into();
                if let Some(slot) = Slot::anchored(widget, self.origin.columns) {
                    for other in widgets.iter_mut().filter(|w| w.id != self.id) {
                        if Slot::anchored(other, self.origin.columns).is_some_and(|s| slot.intersects(s)) {
                            other.anchor = None;
                        }
                    }
                    return true;
                }
                changed = true;
            }
        }
        if matches!(self.handle, ResizeHandle::Left | ResizeHandle::Right) {
            return changed;
        }
        let height = f32::from(self.size.height + position.y - self.start.y);
        let density = if height <= 325.0 {
            "compact"
        } else if height <= 415.0 {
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
    ui::{MenuEntry, icon},
};
pub(super) const IDS: [&str; 11] = [
    "todos",
    "quickAccess",
    "activity",
    "clock",
    "liveFeed",
    "scheduled",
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
            if w.anchor.is_some_and(|a| Slot::anchored(&w, a.columns).is_none()) {
                w.anchor = None;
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
            return Tones {
                overlay: gpui::rgba(0xffffff18),
                border: gpui::rgba(0xffffff38),
                muted: gpui::rgb(0xb9b7c5),
                secondary: gpui::rgb(0xe8e7ed),
            };
        }
        Some("outlined") => {
            return Tones {
                overlay: gpui::rgba(0x8888881c),
                border: gpui::rgba(0x88888850),
                muted: Theme::text_muted(),
                secondary: Theme::text_secondary(),
            };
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
    Tones {
        overlay: gpui::rgb(overlay),
        border: gpui::rgb(border),
        muted: gpui::rgb(muted),
        secondary: gpui::rgb(secondary),
    }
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
        anchor: None,
        show_clock_face: None,
    }
}
impl HomeView {
    /// The floating toolbar of Dashboard.tsx: "Özelleştir", or while editing "Varsayılan düzen" (from 672px of board on),
    /// "Widget ekle" (label from 448px), "Vazgeç" and "Kaydet". Everything is disabled while a save runs.
    pub(super) fn dashboard_workspace_controls(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let (editing, saving, loaded) = self.home_dash.as_ref().map_or((false, false, false), |s| {
            (
                s.draft.is_some(),
                s.saving,
                matches!(&s.settings, Fetch::Ready(data)
                if !waiting_for_tasks(data, s)),
            )
        });
        let board = self.viewport_w - self.panel_width(self.viewport_w, self.nav_vertical(), false);
        let action = |id: &'static str, off: bool| {
            div()
                .id(id)
                .debug_selector(|| id.to_string())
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
                .child(
                    action("dashboard-cancel", saving)
                        .child(crate::i18n::tr("dashboard.cancel"))
                        .on_click(cx.listener(|this, _, _, cx| {
                            if let Some(s) = this.home_dash.as_mut().filter(|s| !s.saving) {
                                s.draft = None;
                                s.library = false;
                                s.dragged = None;
                            }
                            cx.notify();
                        })),
                )
                .child(
                    action("dashboard-save", saving)
                        .border_1()
                        .border_color(Theme::border_default())
                        .bg(Theme::surface_overlay())
                        .child(icon("icons/lucide-check.svg", 14.0, Theme::text_secondary()))
                        .child(crate::i18n::tr(if saving {
                            "dashboard.saving"
                        } else {
                            "dashboard.save"
                        }))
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
                                if waiting_for_tasks(data, state) {
                                    return;
                                }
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
        if let Some(state) = self.home_dash.as_mut() {
            if state.saving {
                return;
            }
            state.saving = true;
            state.dragged = None;
            state.resize = None;
        }
        cx.notify();
        let hidden = !widgets.iter().any(|w| w.id == "quests");
        let saved = widgets.clone();
        self.dashboard_request(
            move |api| api.save_dashboard(&serde_json::json!({ "widgets": widgets, "hideTaskWidget": hidden })),
            move |this, result, cx| {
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
                        this.toast(
                            crate::auth::ToastKind::Error,
                            crate::i18n::tr("dashboard.saveFailed"),
                            "",
                            cx,
                        );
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
                widget.anchor = None;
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
                MenuEntry::item(
                    format!("width:{value}"),
                    crate::i18n::tr(match value {
                        "small" => "dashboard.width.small",
                        "wide" => "dashboard.width.wide",
                        _ => "dashboard.width.full",
                    }),
                )
                .selected(widget.width == value)
            })
            .into();
        if !bare {
            entries.push(MenuEntry::separator());
            let default_palette = default_palette(&widget.id);
            entries.push(
                MenuEntry::item("palettes", crate::i18n::tr("dashboard.design.palette")).submenu(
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
                ),
            );
            entries.push(
                MenuEntry::item("appearance", crate::i18n::tr("dashboard.design.appearance")).submenu(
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
                ),
            );
            entries.push(
                MenuEntry::item("density", crate::i18n::tr("dashboard.design.density")).submenu(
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
                ),
            );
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
            Fetch::Ready(data) if !waiting_for_tasks(data, s) => Some(data.clone()),
            _ => None,
        });
        let Some(settings) = settings else {
            if let Some(Fetch::Failed(message)) = self.home_dash.as_ref().map(|s| &s.settings) {
                return div()
                    .flex()
                    .flex_col()
                    .items_center()
                    .gap(px(12.0))
                    .pt(px(48.0))
                    .text_color(Theme::text_secondary())
                    .child(message.clone())
                    .child(
                        div()
                            .id("dashboard-retry")
                            .cursor_pointer()
                            .text_color(Theme::text_link())
                            .child(crate::i18n::tr("common.retry"))
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.load_home_dash(cx);
                                cx.notify();
                            })),
                    )
                    .into_any_element();
            }
            let width = self.viewport_w - self.panel_width(self.viewport_w, self.nav_vertical(), false);
            return div()
                .grid()
                .grid_cols(if width >= 576.0 { 2 } else { 1 })
                .gap(px(12.0))
                .children((0..4).map(|_| {
                    div()
                        .h(px(360.0))
                        .w_full()
                        .rounded(px(8.0))
                        .border_1()
                        .border_color(Theme::border_subtle())
                        .bg(Theme::surface_raised())
                }))
                .into_any_element();
        };
        let editing = self.home_dash.as_ref().is_some_and(|s| s.draft.is_some() && !s.saving);
        let state = self.home_dash.as_ref().unwrap();
        let widgets = state
            .draft
            .clone()
            .unwrap_or_else(|| effective_widgets(&settings, &state.quests_data));
        // Use the same sidebar width as the shell. Reading the last painted board width here
        // coupled the next layout to the previous frame and could schedule redundant redraws.
        let window_width = f32::from(window.viewport_size().width);
        let sidebar_width = self.panel_width(window_width, self.nav_vertical(), false);
        let container = window_width - sidebar_width;
        let padding = if container >= 576.0 {
            DASHBOARD_SIDE_PADDING
        } else {
            12.0
        };
        let available = (container - 2.0 * padding).max(1.0);
        let columns = if container >= 896.0 {
            12
        } else if container >= 576.0 {
            6
        } else {
            1
        };
        let mut board = div().relative().w_full().flex().flex_col().gap(px(GRID_GAP));
        let layout = BoardLayout::new(&widgets, columns, available);
        if widgets.is_empty() {
            board =
                board.child(self.dashboard_empty((f32::from(window.viewport_size().height) - 145.0).max(250.0), cx));
        }
        for (widget, &slot) in widgets.iter().zip(&layout.slots) {
            let bounds = slot.bounds(layout.pitch);
            let width = f32::from(bounds.size.width);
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
                .debug_selector(|| key.clone())
                .absolute()
                .left(bounds.origin.x)
                .top(bounds.origin.y)
                .w(bounds.size.width)
                .h(bounds.size.height)
                .flex_none()
                .min_w_0()
                .child(crate::ui::anchor::surface_probe(key));
            let drag = self
                .home_dash
                .as_ref()
                .and_then(|s| s.dragged.as_ref())
                .filter(|d| d.active());
            let source = drag.filter(|d| d.id == id);
            let target = drag.is_some_and(|d| d.target_id() == Some(&id) && d.id != id);
            if let Some(d) = source.filter(|d| !d.keyboard) {
                let delta = d.current - d.start;
                if let Some(DropTarget::Empty(destination)) = &d.target {
                    let preview = destination.bounds(layout.pitch);
                    board = board.child(
                        div()
                            .debug_selector(|| "dashboard-drop-slot".into())
                            .absolute()
                            .left(preview.origin.x)
                            .top(preview.origin.y)
                            .w(preview.size.width)
                            .h(preview.size.height)
                            .rounded(px(DASHBOARD_CARD_RADIUS))
                            .border_2()
                            .border_color(accent(widget))
                            .bg(alpha(accent(widget), 0.12)),
                    );
                }
                card = card
                    .rounded(px(DASHBOARD_CARD_RADIUS))
                    .bg(alpha(palette(widget, TODOS).fill, 0.25))
                    .border_2()
                    .border_color(accent(widget))
                    .child(
                        gpui::deferred(
                            div()
                                .absolute()
                                .left(delta.x)
                                .top(delta.y)
                                .size_full()
                                .shadow_lg()
                                .child(content),
                        )
                        .with_priority(60),
                    );
            } else {
                card = card.child(content).when(source.is_some(), |c| c.opacity(0.25));
            }
            if target {
                card = card.child(
                    div()
                        .absolute()
                        .inset(px(4.0))
                        .rounded(px(DASHBOARD_CARD_RADIUS - 4.0))
                        .border_2()
                        .border_color(Theme::accent_primary())
                        .bg(alpha(Theme::accent_primary(), 0.12)),
                );
            }
            if editing {
                let grab = id.clone();
                let keyboard_id = id.clone();
                let bare = matches!(id.as_str(), "clock" | "weather");
                let inset = if bare {
                    12.0
                } else if rows(widget) == 10 {
                    14.0
                } else {
                    20.0
                };
                let ink = palette(widget, TODOS).ink;
                card = card.child(
                    div()
                        .absolute()
                        .top(px(inset))
                        .left(px(if bare { 12.0 } else { 18.0 }))
                        .right(px(if bare { 12.0 } else { 22.0 }))
                        .flex()
                        .justify_between()
                        .items_center()
                        .gap(px(4.0))
                        .child(
                            div()
                                .id("widget-drag")
                                .debug_selector(|| format!("dashboard-grip-{id}"))
                                .size(px(28.0))
                                .flex()
                                .items_center()
                                .justify_center()
                                .cursor(gpui::CursorStyle::OpenHand)
                                .tab_index(0)
                                .focus(|style| style.bg(alpha(ink, 0.18)))
                                .on_key_down(cx.listener(move |this, event: &gpui::KeyDownEvent, _, cx| {
                                    if this
                                        .home_dash
                                        .as_mut()
                                        .is_some_and(|s| keyboard_drag(s, &keyboard_id, &event.keystroke.key))
                                    {
                                        cx.stop_propagation();
                                        cx.notify();
                                    }
                                }))
                                .child(icon("icons/lucide-grip-vertical.svg", 16.0, ink))
                                .on_mouse_down(
                                    gpui::MouseButton::Left,
                                    cx.listener(move |this, event: &gpui::MouseDownEvent, _, cx| {
                                        if let Some(s) = this.home_dash.as_mut() {
                                            let start = event.position - s.scroll.offset();
                                            s.dragged = Some(Drag {
                                                id: grab.clone(),
                                                start,
                                                current: start,
                                                keyboard: false,
                                                target: None,
                                            });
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
                                .hover(|style| style.bg(alpha(ink, 0.12)))
                                .flex()
                                .items_center()
                                .justify_center()
                                .cursor_pointer()
                                .child(icon("icons/lucide-more-horizontal.svg", 16.0, ink))
                                .on_click(cx.listener(move |this, _, window, cx| {
                                    cx.stop_propagation();
                                    this.dashboard_widget_menu(menu_widget.clone(), window, cx);
                                })),
                        ),
                );
                for edge in [
                    ResizeHandle::Left,
                    ResizeHandle::Right,
                    ResizeHandle::Bottom,
                    ResizeHandle::Corner,
                ] {
                    let widget_id = id.clone();
                    let corner = edge == ResizeHandle::Corner;
                    let axis = match edge {
                        ResizeHandle::Left => "left",
                        ResizeHandle::Right => "right",
                        ResizeHandle::Bottom => "bottom",
                        ResizeHandle::Corner => "corner",
                    };
                    let key = SharedString::from(format!("dashboard-resize-{axis}-{id}"));
                    let fade = window.use_keyed_state(key.clone(), cx, |_, _| ResizeFade {
                        hovered: false,
                        from: 0.,
                        started: std::time::Instant::now(),
                    });
                    let current = fade.read(cx);
                    let level = current.value(std::time::Instant::now());
                    if level != if current.hovered { 1. } else { 0. } {
                        window.request_animation_frame();
                    }
                    let captured = self
                        .home_dash
                        .as_ref()
                        .and_then(|s| s.resize.as_ref())
                        .is_some_and(|r| r.id == id && r.handle == edge);
                    let opacity = if captured {
                        1.
                    } else if corner {
                        0.55 + 0.45 * level
                    } else {
                        level
                    };
                    let color = alpha(accent(widget), opacity);
                    // The web card has a 1px border outside the absolute positioning area.
                    let handle = div()
                        .id(key.clone())
                        .debug_selector(|| key.to_string())
                        .absolute()
                        .occlude()
                        .map(|d| {
                            if corner {
                                d.right(px(1.))
                                    .bottom(px(1.))
                                    .size(px(24.))
                                    .cursor(gpui::CursorStyle::ResizeUpLeftDownRight)
                                    .child(
                                        div()
                                            .absolute()
                                            .right(px(7.))
                                            .bottom(px(7.))
                                            .size(px(9.))
                                            .border_r_2()
                                            .border_b_2()
                                            .rounded_br(px(4.))
                                            .border_color(color),
                                    )
                            } else if edge != ResizeHandle::Bottom {
                                d.top(px(25.))
                                    .bottom(px(25.))
                                    .w(px(12.))
                                    .cursor(gpui::CursorStyle::ResizeLeftRight)
                                    .flex()
                                    .items_center()
                                    .when(edge == ResizeHandle::Left, |d| d.left(px(1.)).pl(px(3.)))
                                    .when(edge == ResizeHandle::Right, |d| {
                                        d.right(px(1.)).justify_end().pr(px(3.))
                                    })
                                    .child(div().w(px(4.)).h(px(36.)).rounded(px(3.)).bg(color))
                            } else {
                                d.left(px(25.))
                                    .right(px(25.))
                                    .bottom(px(1.))
                                    .h(px(12.))
                                    .cursor(gpui::CursorStyle::ResizeUpDown)
                                    .flex()
                                    .justify_center()
                                    .items_end()
                                    .pb(px(3.))
                                    .child(div().w(px(36.)).h(px(4.)).rounded(px(3.)).bg(color))
                            }
                        })
                        .on_hover(move |hovered, _, cx| {
                            fade.update(cx, |state, cx| {
                                if state.hovered != *hovered {
                                    let now = std::time::Instant::now();
                                    state.from = state.value(now);
                                    state.started = now;
                                    state.hovered = *hovered;
                                    cx.notify();
                                }
                            });
                        })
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
                                        origin: slot.anchor(columns),
                                        handle: edge,
                                    });
                                    cx.notify();
                                }
                                cx.stop_propagation();
                            }),
                        );
                    card = card.child(handle);
                }
            }
            board = board.child(card);
        }
        if !widgets.is_empty() {
            board = board.h(px(layout.height as f32 * ROW_PITCH - GRID_GAP));
        }
        if let Some(state) = self.home_dash.as_mut() {
            state.rendering_widget = None;
        }
        if !editing {
            return board.into_any_element();
        }
        let entity = cx.entity();
        board = board.child(
            gpui::canvas(
                |_, _, _| (),
                move |bounds, _, window, _| {
                    let move_view = entity.clone();
                    let layout = std::rc::Rc::new(layout);
                    let move_layout = layout.clone();
                    window.on_mouse_event(move |event: &gpui::MouseMoveEvent, phase, _, cx| {
                        if phase != gpui::DispatchPhase::Capture {
                            return;
                        }
                        move_view.update(cx, |this, cx| {
                            let Some(state) = this.home_dash.as_mut() else { return };
                            if state.dragged.as_ref().is_some_and(|d| d.keyboard) {
                                return;
                            }
                            if event.pressed_button != Some(gpui::MouseButton::Left) {
                                if state.resize.take().is_some() || state.dragged.take().is_some() {
                                    cx.notify();
                                }
                                return;
                            }
                            if let (Some(drag), Some(items)) = (&mut state.dragged, &state.draft) {
                                drag.update_pointer(event.position, bounds.origin, &state.scroll, &move_layout, items);
                                cx.notify();
                                cx.stop_propagation();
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
                            let Some(mut drag) = state.dragged.take() else { return };
                            if let Some(items) = state.draft.as_mut().filter(|_| !drag.keyboard) {
                                drag.update_pointer(event.position, bounds.origin, &state.scroll, &layout, items);
                                match drag.target {
                                    Some(DropTarget::Widget(target)) => move_widget(items, &drag.id, &target),
                                    Some(DropTarget::Empty(slot)) => layout.place_in_space(items, &drag.id, slot),
                                    None => {}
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
        let narrow = self.viewport_w <= 520.0;
        let mut backdrop = div().absolute().inset_0().overflow_hidden();
        if self.viewport_w > 1100.0 {
            for (id, right, offset, y) in [
                ("todos", false, 28.0, -292.0),
                ("activity", false, 84.0, 28.0),
                ("liveFeed", true, 84.0, -292.0),
                ("scheduled", true, 28.0, 28.0),
            ] {
                let config = widget(id);
                let colors = palette(&config, TODOS);
                let (tray, _, _) = library_tones(default_palette(id));
                let ink = accent(&config);
                backdrop = backdrop.child(
                    div()
                        .absolute()
                        .top(px(height / 2.0 + y))
                        .when(right, |d| d.right(px(offset)))
                        .when(!right, |d| d.left(px(offset)))
                        .w(px(232.0))
                        .h(px(264.0))
                        .p(px(16.0))
                        .rounded(px(22.0))
                        .bg(colors.fill)
                        .opacity(0.42)
                        .shadow_lg()
                        .flex()
                        .flex_col()
                        .gap(px(14.0))
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(8.0))
                                .text_size(px(12.0))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(colors.ink)
                                .child(icon(glyph(id), 16.0, ink))
                                .child(tr(title(id))),
                        )
                        .child(
                            div()
                                .flex_1()
                                .flex()
                                .items_center()
                                .justify_center()
                                .rounded(px(12.0))
                                .bg(tray)
                                .overflow_hidden()
                                .child(art::preview(id, ink)),
                        ),
                );
            }
        }
        div()
            .w_full()
            .h(px(height))
            .relative()
            .flex()
            .items_center()
            .justify_center()
            .gap(px(if narrow { 24.0 } else { 40.0 }))
            .when(narrow, |d| d.flex_col())
            .child(backdrop)
            .child(art::empty_stack())
            .child(
                div()
                    .max_w(px(240.0))
                    .flex()
                    .flex_col()
                    .when(narrow, |d| d.items_center().text_center())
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
                            .debug_selector(|| "empty-add-widget".to_string())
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
                                    if state.saving {
                                        return;
                                    }
                                    state.draft.get_or_insert_with(Vec::new);
                                    state.library = true;
                                }
                                cx.notify();
                            })),
                    ),
            )
            .into_any_element()
    }
    /// Mount dialogs at the window root so the sidebar, grid height and scroll offset
    /// cannot move the card or limit its backdrop.
    pub(crate) fn dashboard_dialog_layer(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        let state = self.home_dash.as_ref().filter(|state| state.loaded_on_open)?;
        if state.link_dialog {
            return Some(self.dashboard_link_dialog(cx));
        }
        // The chat composer mounts its scheduler through message_overlay_layer.
        if state.editor.as_ref().is_some_and(|editor| editor.from_composer.is_none()) {
            return Some(self.dashboard_editor_dialog(window, cx));
        }
        self.dashboard_library(window, cx)
    }

    fn dashboard_library(&self, window: &mut Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        let state = self.home_dash.as_ref().filter(|s| s.library)?;
        let widgets = state.draft.as_ref()?;
        let view = cx.entity();
        let viewport = window.viewport_size();
        let narrow = f32::from(viewport.width) < 640.;
        let height = f32::from(viewport.height);
        let list_height = (height * 0.65).min((height - if narrow { 212. } else { 172. }).max(0.));
        let scroll = window
            .use_keyed_state("dashboard-library-scroll", cx, |_, _| gpui::ScrollHandle::new())
            .read(cx)
            .clone();
        // Measure wrapped descriptions at the final column width. Auto-sized grid tracks
        // otherwise stretch the unpaired last card to its min-content text height.
        let columns = if narrow { 1 } else { 2 };
        let dialog_width = (f32::from(viewport.width) - 32.).min(672.);
        let inner_width = dialog_width - 2. * (1. + 24. + 4.);
        let card_width = if narrow { inner_width } else { (inner_width - 12.) / 2. };
        let mut list = div().w_full().flex().flex_col().gap(px(12.)).p(px(4.));
        let text_width = (card_width - 34.).max(1.);
        for ids in IDS.chunks(columns) {
            let mut row_height = 0_f32;
            let mut row = div().flex().flex_none().w_full().gap(px(12.));
            for &id in ids {
                let added = widgets.iter().any(|w| w.id == id);
                let config = widget(id);
                let colors = palette(&config, TODOS);
                let accent = accent(&config);
                let (overlay, border, muted) = library_tones(default_palette(id));
                let label = tr(title(id));
                let description = s(crate::i18n::tr_dynamic(&format!("dashboard.widgets.{id}.description")));
                let title_height = crate::ui::wrapped_height(
                    window,
                    &label,
                    14.,
                    20.,
                    (text_width - 24.).max(1.),
                    FontWeight::SEMIBOLD,
                );
                let copy_height =
                    crate::ui::wrapped_height(window, &description, 12., 19.5, text_width, FontWeight::NORMAL);
                // Border and padding, preview, gap, description margin and bottom inset.
                row_height = row_height.max(26. + 104. + 12. + title_height + 6. + copy_height + 4.);
                let group = SharedString::from(format!("library-{id}"));
                row = row.child(
                    // `libraryCard`: 18px radius, 12px padding, the art in a 104px tray, title + description, a round badge on the corner
                    div()
                        .id(group.clone())
                        .group(group.clone())
                        .debug_selector(|| group.to_string())
                        .relative()
                        .flex_none()
                        .w(px(card_width.max(1.)))
                        .h_full()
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
                                .flex_none()
                                .w_full()
                                .flex()
                                .items_center()
                                .justify_center()
                                .rounded(px(12.0))
                                .bg(art::preview_color(overlay, added))
                                .overflow_hidden()
                                .when(added, |d| d.opacity(0.5))
                                .child(art::preview(id, art::preview_color(accent, added))),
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
                                        .child(label),
                                )
                                .child(
                                    div()
                                        .mt(px(6.0))
                                        .text_size(px(12.0))
                                        .line_height(px(19.5))
                                        .text_color(muted)
                                        .child(description),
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
                                .when(!added, |d| {
                                    d.group_hover(group, |style| style.size(px(31.36)).top(px(16.32)).right(px(16.32)))
                                })
                                .shadow_sm()
                                .child(icon(
                                    if added {
                                        "icons/lucide-check.svg"
                                    } else {
                                        "icons/lucide-plus.svg"
                                    },
                                    16.0,
                                    if added { muted } else { colors.fill },
                                )),
                        )
                        .when(!added, |d| {
                            d.cursor_pointer()
                                .hover(|style| style.top(px(-2.)).shadow_md())
                                .on_click(cx.listener(move |this, _, _, cx| {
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
            list = list.child(row.h(px(row_height)));
        }
        Some(
            crate::ui::Dialog::new("widget-library")
                .corner_radius(10.)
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
                .header(
                    div()
                        .px(px(24.))
                        .pt(px(24.))
                        .pb(px(16.))
                        .flex()
                        .flex_col()
                        .gap(px(4.))
                        .when(narrow, |d| d.text_center())
                        .child(
                            div()
                                .text_size(px(18.))
                                .line_height(px(18.))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(Theme::text_primary())
                                .child(tr("dashboard.addWidget")),
                        )
                        .child(
                            div()
                                .text_size(px(14.))
                                .line_height(px(20.))
                                .text_color(Theme::text_tertiary())
                                .child(tr("dashboard.libraryHint")),
                        ),
                )
                .child(
                    div().px(px(24.)).pb(px(24.)).child(
                        div()
                            .relative()
                            .h(px(list_height))
                            .child(
                                div()
                                    .id("widget-library-list")
                                    .debug_selector(|| "widget-library-list".into())
                                    .size_full()
                                    .overflow_y_scroll()
                                    .track_scroll(&scroll)
                                    .child(list),
                            )
                            .child(crate::ui::scrollbar::div_scrollbar("widget-library-scrollbar", &scroll)),
                    ),
                )
                .into_any_element(),
        )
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

// CSS grid-auto-flow: row. Keep the cursor after the previous item, but allow
// shorter cards to free their columns before their neighbours finish.
#[derive(Default)]
struct Grid {
    reserved: Vec<(String, Slot)>,
    bottom: [usize; 12],
    row: usize,
    col: usize,
}

pub(super) fn card_height(widget: &DashboardWidget) -> f32 {
    rows(widget) as f32 * ROW_PITCH - GRID_GAP
}

fn rows(widget: &DashboardWidget) -> usize {
    match widget.density.as_deref() {
        Some("compact") => 10,
        Some("roomy") => 16,
        _ => 13,
    }
}

fn span(width: &str, columns: usize) -> usize {
    match (columns, width) {
        (12, "small") => 4,
        (12, "wide") => 8,
        (6, "small") => 3,
        _ => columns,
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Slot {
    left: usize,
    right: usize,
    top: usize,
    bottom: usize,
}

impl Slot {
    fn new(left: usize, top: usize, width: usize, height: usize) -> Self {
        Self {
            left,
            right: left + width,
            top,
            bottom: top + height,
        }
    }

    fn anchored(widget: &DashboardWidget, columns: usize) -> Option<Self> {
        let anchor = widget.anchor?;
        if !matches!(columns, 6 | 12)
            || anchor.columns != columns
            || anchor.end > columns
            || anchor.row > MAX_ANCHOR_ROW
        {
            return None;
        }
        Some(Self {
            left: anchor.end.checked_sub(span(&widget.width, columns))?,
            right: anchor.end,
            top: anchor.row,
            bottom: anchor.row + rows(widget),
        })
    }

    fn intersects(self, other: Self) -> bool {
        self.left < other.right && self.right > other.left && self.top < other.bottom && self.bottom > other.top
    }

    fn anchor(self, columns: usize) -> WidgetAnchor {
        WidgetAnchor { columns, row: self.top, end: self.right }
    }

    fn bounds(self, pitch: f32) -> gpui::Bounds<gpui::Pixels> {
        gpui::Bounds::new(
            gpui::point(px(self.left as f32 * pitch), px(self.top as f32 * ROW_PITCH)),
            gpui::size(
                px((self.right - self.left) as f32 * pitch - GRID_GAP),
                px((self.bottom - self.top) as f32 * ROW_PITCH - GRID_GAP),
            ),
        )
    }
}

impl Grid {
    // CSS Grid places explicitly positioned items before auto-flow items.
    fn new(widgets: &[DashboardWidget], columns: usize) -> Self {
        let mut grid = Self::default();
        for widget in widgets {
            if let Some(slot) = Slot::anchored(widget, columns) {
                if !grid.reserved.iter().any(|(_, other)| slot.intersects(*other)) {
                    grid.reserved.push((widget.id.clone(), slot));
                }
            }
        }
        grid
    }

    fn height(&self) -> usize {
        self.bottom
            .iter()
            .copied()
            .chain(self.reserved.iter().map(|(_, slot)| slot.bottom))
            .max()
            .unwrap_or(0)
    }

    fn place(&mut self, widget: &DashboardWidget, columns: usize) -> (usize, usize, usize) {
        let span = span(&widget.width, columns);
        if let Some((_, slot)) = self.reserved.iter().find(|(id, _)| id == &widget.id) {
            return (slot.left, slot.top, span);
        }
        loop {
            if self.col + span > columns {
                self.row += 1;
                self.col = 0;
            }
            let slots = &mut self.bottom[self.col..self.col + span];
            let candidate = Slot::new(self.col, self.row, span, rows(widget));
            if slots.iter().all(|end| *end <= self.row)
                && !self.reserved.iter().any(|(_, slot)| candidate.intersects(*slot))
            {
                slots.fill(self.row + rows(widget));
                let position = (self.col, self.row, span);
                self.col += span;
                return position;
            }
            self.col += 1;
        }
    }
}

/// A single resolved layout drives painting, drop previews and hit testing, including
/// auto-placed cards that do not yet have a saved anchor.
struct BoardLayout {
    columns: usize,
    pitch: f32,
    height: usize,
    slots: Vec<Slot>,
}

impl BoardLayout {
    fn new(widgets: &[DashboardWidget], columns: usize, available: f32) -> Self {
        let mut grid = Grid::new(widgets, columns);
        let slots = widgets
            .iter()
            .map(|widget| {
                let (left, top, width) = grid.place(widget, columns);
                Slot::new(left, top, width, rows(widget))
            })
            .collect();
        Self {
            columns,
            pitch: (available + GRID_GAP) / columns as f32,
            height: grid.height(),
            slots,
        }
    }

    fn target_at(&self, items: &[DashboardWidget], id: &str, pointer: Position, delta: Position) -> Option<DropTarget> {
        let index = items.iter().position(|w| w.id == id)?;
        let source = *self.slots.get(index)?;
        let (x, y) = (f32::from(pointer.x), f32::from(pointer.y));
        if x < 0. || y < 0. || x > self.pitch * self.columns as f32 - GRID_GAP {
            return None;
        }
        for (widget, slot) in items.iter().zip(&self.slots) {
            if widget.id != id && slot.bounds(self.pitch).contains(&pointer) {
                return Some(DropTarget::Widget(widget.id.clone()));
            }
        }
        // A one-column layout only persists order. Dropping below its last card appends.
        if self.columns == 1 {
            return items
                .last()
                .filter(|last| last.id != id && y >= self.height as f32 * ROW_PITCH - GRID_GAP)
                .map(|last| DropTarget::Widget(last.id.clone()));
        }

        // Try only rectangles under the pointer. Prefer the one closest to the dragged
        // top-left corner so the grip offset is preserved, including in an exact-fit gap.
        let desired = source.bounds(self.pitch).origin + delta;
        let width = source.right - source.left;
        let height = source.bottom - source.top;
        let row = (y / ROW_PITCH).floor() as usize;
        let mut best = None;
        let mut distance = f32::INFINITY;
        for top in row.saturating_sub(height - 1)..=row.min(MAX_ANCHOR_ROW) {
            for left in 0..=self.columns - width {
                let slot = Slot::new(left, top, width, height);
                let bounds = slot.bounds(self.pitch);
                if !bounds.contains(&pointer) || self.slots.iter().any(|&s| s != source && slot.intersects(s)) {
                    continue;
                }
                let offset = bounds.origin - desired;
                let score = f32::from(offset.x).powi(2) + f32::from(offset.y).powi(2);
                if score < distance {
                    best = Some(slot);
                    distance = score;
                }
            }
        }
        best.filter(|&slot| slot != source).map(DropTarget::Empty)
    }

    fn place_in_space(&self, items: &mut [DashboardWidget], id: &str, destination: Slot) {
        let Some(moved) = items.iter_mut().find(|w| w.id == id) else { return };
        moved.anchor = Some(destination.anchor(self.columns));
        // Only pin neighbours if auto-flow would otherwise move them into the vacated space.
        let mut grid = Grid::new(items, self.columns);
        let shifted = items.iter().zip(&self.slots).any(|(widget, slot)| {
            let (left, top, _) = grid.place(widget, self.columns);
            widget.id != id && (left, top) != (slot.left, slot.top)
        });
        if !shifted {
            return;
        }
        for (widget, &slot) in items.iter_mut().zip(&self.slots) {
            if widget.id != id && slot.top <= MAX_ANCHOR_ROW && widget.anchor.is_none_or(|a| a.columns == self.columns) {
                widget.anchor = Some(slot.anchor(self.columns));
            }
        }
    }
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

fn waiting_for_tasks(data: &DashboardSettings, state: &DashboardState) -> bool {
    state.extra_loading && state.draft.is_none() && data.widgets.iter().any(|w| w.id == "quests")
}

fn effective_widgets(settings: &DashboardSettings, quests: &serde_json::Value) -> Vec<DashboardWidget> {
    let has_tasks = super::content::has_tasks(quests);
    // React `widgetsWithTasks`: only what the saved layout holds; quests drop out when there are no tasks. Nothing is added.
    let mut widgets = settings.widgets.clone();
    widgets.retain(|widget| widget.id != "quests" || has_tasks);
    widgets
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn dashboard_missing_empty_and_legacy_layouts() {
        let mut doc = json!({"home":{"dashboard":{"widgets":[{"id":"note"}]}}});
        assert_eq!(parse_settings(&doc).widgets[0].width, "small");
        doc["mobile"] = json!({"home":{}});
        assert!(parse_settings(&doc).widgets.is_empty());
        doc["mobile"]["home"] = json!({"dashboard":{"widgets":[],"notes":"keep"}});
        let data = parse_settings(&doc);
        assert!(data.widgets.is_empty());
        assert_eq!(data.notes, "keep");
    }

    #[test]
    fn dashboard_web_order_and_design_survive_round_trip() {
        let mut list: Vec<_> = IDS.iter().rev().map(|id| json!({"id":id,"width":"wide"})).collect();
        let clock = list.iter_mut().find(|w| w["id"] == "clock").unwrap();
        *clock = json!({"id":"clock","width":"full","density":"roomy","showClockFace":false,
                         "palette":"navy","appearance":"poster"});
        list.extend([json!(null), json!({"id":"note"}), json!({"id":"unknown"})]);
        let data = parse_settings(&json!({"mobile":{"home":{"dashboard":{"widgets":list}}}}));
        assert!(data.widgets.iter().map(|w| w.id.as_str()).eq(IDS.into_iter().rev()));
        assert_eq!(serde_json::to_value(&data.widgets).unwrap(), json!(&list[..11]));
        assert_eq!(effective_widgets(&data, &json!({})).len(), 10);
        assert_eq!(
            effective_widgets(&data, &json!({"code":"invite","rules":{"pointsPerInvite":1}})).len(),
            11
        );
        assert_eq!(data.widgets.len(), 11);
    }

    #[test]
    fn dashboard_move_inserts_at_original_target_index_in_both_directions() {
        let mut items = default_widgets();
        items[0].density = Some("roomy".into());
        move_widget(&mut items, "todos", "scheduled");
        assert!(
            items
                .iter()
                .map(|w| w.id.as_str())
                .eq(["quickAccess", "scheduled", "todos", "activity"])
        );
        move_widget(&mut items, "todos", "quickAccess");
        move_widget(&mut items, "todos", "missing");
        assert_eq!(items[0].id, "todos");
        assert_eq!(items[0].density.as_deref(), Some("roomy"));
    }

    #[test]
    fn dashboard_left_resize_reserves_space_before_auto_flow() {
        let mut items = vec![widget("todos"), widget("activity"), widget("note")];
        let resize = WidgetResize {
            id: "note".into(),
            start: gpui::point(px(820.), px(90.)),
            size: gpui::size(px(380.), px(370.)),
            grid_width: 1180.,
            origin: WidgetAnchor {
                columns: 12,
                row: 0,
                end: 12,
            },
            handle: ResizeHandle::Left,
        };
        assert!(resize.apply(gpui::point(px(420.), px(90.)), &mut items));
        let saved = serde_json::json!({"home":{"dashboard":{"widgets":items}}});
        let loaded = parse_settings(&saved);
        let mut grid = Grid::new(&loaded.widgets, 12);
        let positions: Vec<_> = loaded.widgets.iter().map(|w| grid.place(w, 12)).collect();
        assert_eq!(positions, [(0, 0, 4), (0, 13, 4), (4, 0, 8)]);
        assert_eq!(grid.height(), 26);
        assert_eq!(Grid::new(&items, 6).place(&items[0], 6), (0, 0, 3));
        assert!(resize.apply(gpui::point(px(0.), px(90.)), &mut items));
        assert_eq!(Grid::new(&items, 12).place(&items[2], 12), (0, 0, 12));
    }

    #[test]
    fn dashboard_empty_drop_fits_mixed_sizes_and_keeps_neighbours_after_reload() {
        for (columns, width, density) in [
            (12, "wide", "roomy"),
            (12, "small", "compact"),
            (6, "small", "comfortable"),
            (6, "full", "compact"),
        ] {
            let mut items = vec![widget("note"), widget("activity"), widget("clock")];
            items[0].width = width.into();
            items[0].density = Some(density.into());
            items[1].width = "full".into();
            items[2].width = "full".into();
            let height = rows(&items[0]);
            let top = height + rows(&items[1]);
            items[2].anchor = Some(WidgetAnchor { columns, row: top + height, end: columns });
            let board = BoardLayout::new(&items, columns, 1180.);
            let width_cells = span(width, columns);
            let destination = Slot::new(columns - width_cells, top, width_cells, height);
            let origin = destination.bounds(board.pitch).origin;
            // A grip slightly above the ideal position must still find the exact-height gap.
            let pointer = origin + gpui::point(px(34.), px(12.));
            let delta = origin - gpui::point(px(2.), px(21.));
            let Some(DropTarget::Empty(slot)) = board.target_at(&items, "note", pointer, delta) else {
                panic!("missing destination for {columns} / {width}");
            };
            assert_eq!(slot, destination);
            board.place_in_space(&mut items, "note", slot);
            let saved = parse_settings(&json!({"home":{"dashboard":{"widgets":items}}}));
            let after = BoardLayout::new(&saved.widgets, columns, 1180.);
            assert_eq!(after.slots[0], destination);
            assert_eq!(after.slots[1..], board.slots[1..]);
        }
    }

    #[test]
    fn dashboard_drop_rejects_collisions_and_out_of_bounds_targets() {
        let mut items = vec![widget("todos"), widget("clock"), widget("note")];
        items[0].width = "wide".into();
        items[1].width = "wide".into();
        items[2].width = "full".into();
        let board = BoardLayout::new(&items, 12, 1180.);
        let target = |x, y| {
            let pointer = gpui::point(px(x), px(y));
            board.target_at(&items, "todos", pointer, pointer - gpui::point(px(32.), px(34.)))
        };
        // Only four free columns beside the second wide card.
        assert!(target(840., 430.).is_none());
        assert!(target(-5., 430.).is_none());
        assert!(target(1190., 430.).is_none());
        assert!(target(840., 5400.).is_none());
        assert!(matches!(target(40., 430.), Some(DropTarget::Widget(id)) if id == "clock"));

        let narrow = BoardLayout::new(&items, 1, 400.);
        let below = gpui::point(px(30.), px(narrow.height as f32 * ROW_PITCH + 10.));
        assert!(matches!(
            narrow.target_at(&items, "todos", below, below),
            Some(DropTarget::Widget(id)) if id == "note"
        ));
    }

    #[test]
    fn dashboard_grid_preserves_css_cursor_and_mixed_heights() {
        let mut grid = Grid::default();
        let mut cards = default_widgets();
        cards[0].density = Some("roomy".into());
        cards[1].density = Some("compact".into());
        assert_eq!(grid.place(&cards[0], 12), (0, 0, 8));
        assert_eq!(grid.place(&cards[1], 12), (8, 0, 4));
        assert_eq!(grid.place(&cards[3], 12), (8, 10, 4));
        assert_eq!(grid.place(&cards[2], 12), (0, 16, 8));
        let mut tablet = Grid::default();
        assert_eq!(tablet.place(&cards[1], 6), (0, 0, 3));
        assert_eq!(tablet.place(&cards[2], 6), (0, 10, 6));
        assert_eq!(Grid::default().place(&cards[0], 1), (0, 0, 1));
    }
}
