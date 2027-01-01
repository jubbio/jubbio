//! Context menu / dropdown menu (ui/context-menu.tsx, ui/dropdown-menu.tsx; `menu.slint`).
//!
//! 224px wide, `p-1.5 rounded-md`, rows 34px (50px with a description), 13px medium label, optional
//! icon / shortcut / check box / submenu chevron. Arrow keys, Enter and Escape work; a press outside
//! closes it. `Menu::open` creates the entity: keep it in an `Option<Entity<Menu>>`, render it as a
//! child, and clear the option when it emits `MenuEvent::Closed`.
mod hover;
use super::icon;
use super::tooltip::{RichLabel, Side, SimpleTooltip};
use gpui::AnimationExt as _;
use crate::theme::{alpha, tw, Theme};
use gpui::{
    anchored, deferred, div, prelude::*, px, Context, Corner, Entity, EventEmitter, FocusHandle, Focusable,
    FontWeight, IntoElement, KeyDownEvent, Pixels, Point, Render, SharedString, Window,
};
use std::{cell::Cell, rc::Rc};

#[derive(Clone, Default)]
pub struct MenuEntry {
    pub action: SharedString,
    pub label: SharedString,
    pub description: SharedString,
    pub tooltip: Option<RichLabel>,
    pub shortcut: SharedString,
    pub icon: Option<&'static str>,
    /// Optional 36px coloured icon tile used by rich dropdown rows.
    pub icon_tile: Option<(gpui::Rgba, gpui::Rgba)>,
    /// A tint for the plain icon or a coloured heading.
    pub icon_color: Option<gpui::Rgba>,
    pub separator: bool,
    pub disabled: bool,
    pub destructive: bool,
    pub accent: bool,
    /// `Some(checked)` draws the check box at the end of the row.
    pub checked: Option<bool>,
    /// `Some(on)` reserves a 16px slot before the label and draws a check in it when `on`
    /// (Radix `DropdownMenuItem` with a leading `Check` / empty `span`).
    pub leading_check: Option<bool>,
    /// A paragraph inside the menu (React `<p>` between items): (text size, line height, top, bottom, lines).
    pub note: Option<(f32, f32, f32, f32, u32)>,
    pub badge: SharedString,
    pub submenu_width: Option<f32>,
    /// Non-interactive heading (Radix `DropdownMenuLabel`).
    pub heading: bool,
    pub keep_open: bool,
    pub submenu: Vec<MenuEntry>,
    /// Pre-loaded avatar image (e.g. server icon in an invite submenu).
    pub avatar_image: Option<std::sync::Arc<gpui::RenderImage>>,
    /// Name used as a fallback initial when `avatar_image` is `None` but an avatar area is expected.
    pub avatar_label: SharedString,
    /// A slider row (the volume of a participant in the voice tile menu): not selectable, it reports every change as
    /// `MenuEvent::Changed` and keeps the menu open.
    pub slider: Option<MenuSlider>,
}

/// The data of a slider row: the glyph and its colour before the label, the value shown at the end and the slider range.
#[derive(Clone)]
pub struct MenuSlider {
    pub glyph: &'static str,
    pub glyph_color: gpui::Rgba,
    pub value_text: SharedString,
    pub value: f32,
    pub min: f32,
    pub max: f32,
}

impl MenuEntry {
    pub fn item(action: impl Into<SharedString>, label: impl Into<SharedString>) -> Self {
        Self {
            action: action.into(),
            label: label.into(),
            ..Self::default()
        }
    }

    /// A slider row: `label` with `glyph` on the left, `value_text` on the right, the slider underneath.
    pub fn slider(action: impl Into<SharedString>, label: impl Into<SharedString>, slider: MenuSlider) -> Self {
        Self { action: action.into(), label: label.into(), slider: Some(slider), disabled: true, keep_open: true, ..Self::default() }
    }

    pub fn separator() -> Self {
        Self {
            separator: true,
            ..Self::default()
        }
    }

    /// `DropdownMenuLabel` with `px-3 py-2 text-xs font-semibold`: a 32px heading row.
    pub fn heading(label: impl Into<SharedString>) -> Self {
        Self { label: label.into(), heading: true, disabled: true, ..Self::default() }
    }

    pub fn color_heading(label: impl Into<SharedString>, color: gpui::Rgba) -> Self {
        Self::heading(label).icon_color(color)
    }

    pub fn icon(mut self, path: &'static str) -> Self {
        self.icon = Some(path);
        self
    }

    pub fn icon_color(mut self, color: gpui::Rgba) -> Self {
        self.icon_color = Some(color);
        self
    }

    pub fn icon_tile(mut self, foreground: gpui::Rgba, background: gpui::Rgba) -> Self {
        self.icon_tile = Some((foreground, background));
        self
    }

    pub fn description(mut self, text: impl Into<SharedString>) -> Self {
        self.description = text.into();
        self
    }

    pub fn rich_tooltip(mut self, label: RichLabel) -> Self {
        self.tooltip = Some(label);
        self
    }

    pub fn shortcut(mut self, text: impl Into<SharedString>) -> Self {
        self.shortcut = text.into();
        self
    }

    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    pub fn destructive(mut self) -> Self {
        self.destructive = true;
        self
    }

    pub fn accent(mut self) -> Self {
        self.accent = true;
        self
    }

    pub fn checked(mut self, checked: bool) -> Self {
        self.checked = Some(checked);
        self
    }

    pub fn radio(self, selected: bool) -> Self { self.checked(selected) }
    pub fn selected(mut self, on: bool) -> Self {
        self.leading_check = Some(on);
        self
    }
    /// Non-selectable paragraph text in the muted colour.
    pub fn note(mut self, size: f32, line_height: f32, top: f32, bottom: f32, lines: u32) -> Self {
        self.note = Some((size, line_height, top, bottom, lines));
        self.disabled = true;
        self
    }
    pub fn badge(mut self, badge: impl Into<SharedString>) -> Self { self.badge = badge.into(); self }
    pub fn submenu_width(mut self, width: f32) -> Self { self.submenu_width = Some(width); self }

    pub fn keep_open(mut self) -> Self {
        self.keep_open = true;
        self
    }

    pub fn submenu(mut self, entries: Vec<MenuEntry>) -> Self {
        self.submenu = entries;
        self
    }

    /// Attaches a server/guild avatar to the row (image + name for the initial fallback).
    pub fn guild_avatar(
        mut self,
        image: Option<std::sync::Arc<gpui::RenderImage>>,
        name: impl Into<SharedString>,
    ) -> Self {
        self.avatar_image = image;
        self.avatar_label = name.into();
        self
    }

    fn label_line_height(&self, dropdown: bool) -> f32 {
        if self.icon_tile.is_some() {
            20.0
        } else if dropdown {
            19.5 // DropdownMenuItem inherits line-height: 1.5 at 13px.
        } else {
            18.0
        }
    }

    fn height(&self, dropdown: bool) -> f32 {
        if let Some((_, line, top, bottom, lines)) = self.note {
            line * lines as f32 + top + bottom
        } else if self.slider.is_some() {
            68.0
        } else if self.heading {
            // A colour heading also has a 1px bottom border and 4px bottom margin.
            if self.icon_color.is_some() { 37.0 } else { 32.0 }
        } else if self.separator {
            13.0
        } else if self.icon_tile.is_some() {
            58.0
        } else if !self.description.is_empty() {
            50.0
        } else {
            self.label_line_height(dropdown) + 16.0
        }
    }

    fn selectable(&self) -> bool {
        !self.separator && !self.disabled
    }
}

/// One emoji of the quick reaction row.
pub struct Quick {
    pub action: SharedString,
    pub image: Option<std::sync::Arc<gpui::RenderImage>>,
    pub selected: bool,
}

const QUICK_HEIGHT: f32 = 53.0;

pub enum MenuEvent {
    /// An entry was chosen (its `action`). `Closed` follows unless the entry keeps the menu open.
    Picked(SharedString),
    /// A slider row moved to a new value (the row's `action`).
    Changed(SharedString, f32),
    Closed,
}

pub struct Menu {
    rtl: bool,
    entries: Vec<MenuEntry>,
    toggle_trigger: Option<gpui::Bounds<Pixels>>,
    snap_right: Option<Pixels>,
    position: Point<Pixels>,
    width: f32,
    dropdown: bool,
    focus: FocusHandle,
    restore_focus: Option<FocusHandle>,
    picked_shift: bool,
    active: Option<usize>,
    sub_active: Option<usize>,
    in_submenu: bool,
    hover: hover::Hover,
    quick: Vec<Quick>,
}

impl EventEmitter<MenuEvent> for Menu {}

impl Focusable for Menu {
    fn focus_handle(&self, _: &gpui::App) -> FocusHandle {
        self.focus.clone()
    }
}

const PANEL_PADDING: f32 = 6.0;
const PANEL_RADIUS: f32 = 6.0;
const MAX_HEIGHT: f32 = 480.0;

impl Menu {
    pub fn set_quick_selected(&mut self, action: &str, selected: bool, cx: &mut Context<Self>) {
        if let Some(quick) = self.quick.iter_mut().find(|quick| quick.action.as_ref() == action) {
            if quick.selected != selected {
                quick.selected = selected;
                cx.notify();
            }
        }
    }

    /// Opens the menu with its top-left corner at `position` (window coordinates) and focuses it.
    pub fn open(
        position: Point<Pixels>,
        entries: Vec<MenuEntry>,
        window: &mut Window,
        cx: &mut gpui::App,
    ) -> Entity<Menu> {
        Self::open_with(position, entries, Vec::new(), window, cx)
    }

    /// Replaces the entries (a confirmation step inside the same menu).
    pub fn set_entries(&mut self, entries: Vec<MenuEntry>, cx: &mut Context<Self>) {
        self.entries = entries;
        self.quick.clear();
        self.active = None;
        self.sub_active = None;
        self.in_submenu = false;
        self.hover.reset();
        cx.notify();
    }

    /// Update check/radio state without collapsing the submenu the reader is using.
    pub fn refresh_entries(&mut self, entries: Vec<MenuEntry>, cx: &mut Context<Self>) {
        self.entries = entries;
        if self.active.is_some_and(|index| index >= self.entries.len()) { self.active = None; }
        cx.notify();
    }

    /// Like `open`, with the quick reaction row of the message menu above the entries. A quick item
    /// is picked as the action it carries.
    pub fn open_with(
        position: Point<Pixels>,
        entries: Vec<MenuEntry>,
        quick: Vec<Quick>,
        window: &mut Window,
        cx: &mut gpui::App,
    ) -> Entity<Menu> {
        // A click on a kit button opens the menu under that button, like Radix's DropdownMenu trigger.
        let snapped = crate::anchor::snap_below(position, px(Self::WIDTH), 4.0, window.viewport_size().width);
        let snap_right = snapped.filter(|(_, end)| *end).map(|(corner, _)| corner.x + px(Self::WIDTH));
        let position = snapped.map_or(position, |(corner, _)| corner);
        let menu = cx.new(|cx| Menu {
            rtl: false,
            entries,
            toggle_trigger: None,
            snap_right,
            position,
            width: 224.0,
            dropdown: false,
            focus: cx.focus_handle(),
            restore_focus: None,
            picked_shift: false,
            active: None,
            sub_active: None,
            in_submenu: false,
            hover: hover::Hover::default(),
            quick,
        });
        menu.read(cx).focus.focus(window);
        menu
    }

    /// Fixed panel width (`w-56`, the Radix default; the web's wider `w-60` menus are clamped to
    /// this). Used to right-align an `align="end"` dropdown to its trigger.
    pub const WIDTH: f32 = 224.0;

    /// Keep native shortcut strings intact while mirroring actions, arrows
    /// and submenu navigation for a right-to-left interface.
    pub fn set_rtl(&mut self, rtl: bool) {
        self.rtl = rtl;
    }

    pub fn set_width(&mut self, width: f32) {
        self.width = width.max(140.0);
        // right aligned under its trigger: keep the right edge when the width changes
        if let Some(right) = self.snap_right { self.position.x = right - px(self.width); }
    }

    fn rows_height(&self, entries: &[MenuEntry]) -> f32 {
        entries.iter().map(|entry| entry.height(self.dropdown)).sum()
    }

    fn label_font(&self, weight: FontWeight) -> gpui::Font {
        let mut font = crate::theme::inter(weight);
        if self.dropdown {
            // Browser-default Inter uses proportional digits and pair kerning.
            // DirectWrite requires the OpenType kern feature to be requested.
            static FEATURES: std::sync::OnceLock<gpui::FontFeatures> = std::sync::OnceLock::new();
            font.features = FEATURES.get_or_init(|| {
                gpui::FontFeatures(std::sync::Arc::new(vec![("kern".to_owned(), 1)]))
            }).clone();
        }
        font
    }

    /// Measure the original glyph clusters, including kerning. Chromium positions
    /// the ellipsis at the cut, without kerning it against the last visible letter.
    fn dropdown_line(
        label: SharedString,
        width: Pixels,
        shape: impl Fn(SharedString) -> gpui::ShapedLine,
    ) -> (gpui::ShapedLine, Option<(gpui::ShapedLine, Pixels)>) {
        // CSS nowrap collapses line breaks. shape_line requires a single line.
        let label = if label.contains(['\r', '\n', '\t']) {
            label.split_ascii_whitespace().collect::<Vec<_>>().join(" ").into()
        } else {
            label
        };
        let line = shape(label);
        if line.width <= width {
            return (line, None);
        }
        let ellipsis = shape("…".into());
        let end = line.index_for_x(width - ellipsis.width).unwrap_or(0);
        let x = line.x_for_index(end);
        let prefix = shape(line.text[..end].to_owned().into());
        (prefix, Some((ellipsis, x)))
    }

    /// At fractional Windows DPI, Taffy snaps the box before DirectWrite positions
    /// glyphs. Keep the CSS left inset fractional and snap the text baseline once.
    fn label_content(&self, entry: &MenuEntry, row_top: Option<f32>) -> gpui::AnyElement {
        let label = entry.label.clone();
        let Some(row_top) = row_top else { return label.into_any_element() };
        #[cfg(target_os = "windows")]
        let heading = entry.heading;
        let inset = if entry.heading { 16.0 } else if entry.icon.is_some() { 8.0 + 16.0 + 8.0 } else { 8.0 };
        let left = px(PANEL_PADDING + inset);
        let top = px(row_top + 8.0);
        let height = px(if entry.heading { 16.0 } else { entry.label_line_height(true) });
        gpui::canvas(
            move |bounds, window, _| {
                let style = window.text_style();
                let size = style.font_size.to_pixels(window.rem_size());
                let (line, suffix) = Self::dropdown_line(label, bounds.size.width, |text| {
                    let run = style.to_run(text.len());
                    window.text_system().shape_line(text, size, &[run], None)
                });
                let scale = window.scale_factor();
                let baseline = (height + line.ascent - line.descent) / 2.0;
                // GPUI floors glyph positions to quarter pixels. Half a step
                // selects the nearest horizontal variant instead.
                let dx = left + (px(0.125) - (left * scale).round()) / scale;
                // Chromium rounds the baseline in CSS pixels before device scaling.
                // GPUI floors the glyph origin, so aim at the middle of the target pixel.
                let target = ((top + baseline.floor()).round() * scale).round();
                let dy = (target - (top * scale).round() + px(0.5)) / scale - baseline;
                (line, suffix, bounds.origin + gpui::point(dx, dy))
            },
            move |_, (line, suffix, origin), window, cx| {
                let Some((ellipsis, x)) = suffix else {
                    let _ = line.paint(origin, height, window, cx);
                    return;
                };
                let mut paint = |window: &mut Window| {
                    let _ = line.paint(origin, height, window, cx);
                    let _ = ellipsis.paint(origin + gpui::point(x, px(0.0)), height, window, cx);
                };
                #[cfg(target_os = "windows")]
                if heading {
                    return window.with_filtered_grayscale(paint);
                }
                paint(window);
            },
        ).w_full().h(height).into_any_element()
    }

    fn content_height(&self, entries: &[MenuEntry], is_main: bool) -> f32 {
        let quick = if is_main && !self.quick.is_empty() { QUICK_HEIGHT } else { 0.0 };
        self.rows_height(entries) + PANEL_PADDING * 2.0 + quick
    }

    /// Borderless DropdownMenuContent with align="center" around a trigger.
    pub fn place_centered_dropdown(
        &mut self,
        trigger: gpui::Bounds<Pixels>,
        side: crate::Side,
        gap: f32,
        width: f32,
        window: &Window,
    ) {
        self.dropdown = true;
        self.set_width(width);
        let height = px(self.content_height(&self.entries, true)
            .min(MAX_HEIGHT.min(f32::from(window.viewport_size().height) - 16.0)));
        let center = trigger.center();
        let left = center.x - px(self.width / 2.0);
        let origin = match side {
            crate::Side::Top => gpui::point(left, trigger.top() - px(gap) - height),
            crate::Side::Bottom => gpui::point(left, trigger.bottom() + px(gap)),
            crate::Side::Right => gpui::point(trigger.right() + px(gap), center.y - height / 2.0),
        };
        self.position = gpui::point(origin.x.round(), origin.y.round());
    }
    /// Let the opener handle its own second click. Otherwise mouse-down
    /// dismisses the panel and the subsequent click immediately reopens it.
    pub fn set_toggle_trigger(&mut self, trigger: gpui::Bounds<Pixels>) {
        self.toggle_trigger = Some(trigger);
    }

    /// Align above the trigger with an exact gap, retaining the panel's window collision handling.
    pub fn place_above(&mut self, trigger: gpui::Bounds<Pixels>, gap: f32, window: &Window) {
        let height = self.content_height(&self.entries, true)
            .min(MAX_HEIGHT.min(f32::from(window.viewport_size().height) - 16.0));
        self.position = gpui::point(trigger.left(), trigger.top() - px(height + gap));
    }
    /// `align="end"` above the trigger: right edges aligned, an exact gap.
    pub fn place_above_end(&mut self, trigger: gpui::Bounds<Pixels>, gap: f32, window: &Window) {
        let height = self.content_height(&self.entries, true)
            .min(MAX_HEIGHT.min(f32::from(window.viewport_size().height) - 16.0));
        self.position = gpui::point(trigger.right() - px(self.width), trigger.top() - px(height + gap));
    }
    /// `align="end"` below the trigger: right edges aligned, an exact gap.
    pub fn place_below_end(&mut self, trigger: gpui::Bounds<Pixels>, gap: f32) {
        self.position = gpui::point(trigger.right() - px(self.width), trigger.bottom() + px(gap));
    }
    /// Prefer the bottom edge and flip when there is more room above the trigger.
    pub fn place_dropdown_end(&mut self, trigger: gpui::Bounds<Pixels>, gap: f32, window: &Window) {
        let height = self.content_height(&self.entries, true).min(MAX_HEIGHT);
        let below = window.viewport_size().height - trigger.bottom();
        if below < px(height + gap + 8.0) && trigger.top() > below {
            self.place_above_end(trigger, gap, window);
        } else {
            self.place_below_end(trigger, gap);
        }
    }

    pub fn restore_target(&self) -> Option<FocusHandle> { self.restore_focus.clone() }
    pub fn set_restore_target(&mut self, focus: Option<FocusHandle>) { self.restore_focus = focus; }
    pub fn picked_shift(&self) -> bool { self.picked_shift }
    fn restore(&self, window: &mut Window) { if let Some(focus) = &self.restore_focus { focus.focus(window); } }

    /// `DropdownMenu`, `align="start"`: below its trigger, left edge aligned, `sideOffset` 4.
    pub fn open_below(
        trigger_left: Pixels,
        trigger_bottom: Pixels,
        entries: Vec<MenuEntry>,
        window: &mut Window,
        cx: &mut gpui::App,
    ) -> Entity<Menu> {
        Self::open(gpui::point(trigger_left, trigger_bottom + px(4.0)), entries, window, cx)
    }

    /// `DropdownMenu`, `align="end"`: below its trigger, right edge aligned to the trigger's right
    /// edge, with the given `side_offset`. The off-screen snap in `snap_to_window_with_margin`
    /// pulls it back inside if the computed left is negative.
    pub fn open_below_end(
        trigger_right: Pixels,
        trigger_bottom: Pixels,
        side_offset: f32,
        entries: Vec<MenuEntry>,
        window: &mut Window,
        cx: &mut gpui::App,
    ) -> Entity<Menu> {
        let left = trigger_right - px(Self::WIDTH);
        Self::open(gpui::point(left, trigger_bottom + px(side_offset)), entries, window, cx)
    }

    /// `DropdownMenu`, `align="center"`: below its trigger, horizontally centred on the trigger,
    /// with the given `side_offset`.
    pub fn open_below_center(
        trigger_center_x: Pixels,
        trigger_bottom: Pixels,
        side_offset: f32,
        entries: Vec<MenuEntry>,
        window: &mut Window,
        cx: &mut gpui::App,
    ) -> Entity<Menu> {
        let left = trigger_center_x - px(Self::WIDTH / 2.0);
        Self::open(gpui::point(left, trigger_bottom + px(side_offset)), entries, window, cx)
    }

    fn step(&self, from: Option<usize>, entries: &[MenuEntry], direction: i32) -> Option<usize> {
        let len = entries.len() as i32;
        if len == 0 {
            return None;
        }
        let mut index = match from {
            Some(i) => i as i32,
            None if direction > 0 => -1,
            None => len,
        };
        for _ in 0..len {
            index = (index + direction).rem_euclid(len);
            if entries[index as usize].selectable() {
                return Some(index as usize);
            }
        }
        None
    }

    fn choose(&mut self, entry: &MenuEntry, cx: &mut Context<Self>) {
        if !entry.selectable() || !entry.submenu.is_empty() {
            return;
        }
        cx.emit(MenuEvent::Picked(entry.action.clone()));
        if !entry.keep_open || entry.action.as_ref() == "delete" && self.picked_shift && self.restore_focus.is_some() {
            cx.emit(MenuEvent::Closed);
        }
    }

    /// Pointer left a row or the submenu. Clear the hover highlight (`active`) after a short grace
    /// period, unless the pointer re-enters a row or the submenu in the meantime — mirroring the
    /// profile menu's trigger→submenu crossing. Without this, the last hovered row stayed
    /// highlighted even after the pointer left the menu.
    fn hover_leave(&mut self, epoch: u64, cx: &mut Context<Self>) {
        cx.spawn(async move |this, cx| {
            cx.background_executor()
                .timer(std::time::Duration::from_millis(160))
                .await;
            let _ = this.update(cx, |this, cx| {
                if !this.hover.expired(epoch) {
                    return;
                }
                if this.active.is_some() {
                    this.active = None;
                    this.sub_active = None;
                    this.in_submenu = false;
                    cx.notify();
                }
            });
        })
        .detach();
    }

    fn key_down(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        self.picked_shift = event.keystroke.modifiers.shift;
        let key = match (self.rtl, event.keystroke.key.as_str()) {
            (true, "left") => "right",
            (true, "right") => "left",
            (_, other) => other,
        };
        let top = self.entries.clone();
        match key {
            "escape" => {
                if self.in_submenu {
                    self.in_submenu = false;
                    self.sub_active = None;
                } else {
                    self.restore(window);
                    cx.emit(MenuEvent::Closed);
                }
            }
            "down" | "up" => {
                let direction = if key == "down" { 1 } else { -1 };
                if self.in_submenu {
                    let sub = self.active.map(|i| top[i].submenu.clone()).unwrap_or_default();
                    self.sub_active = self.step(self.sub_active, &sub, direction);
                } else {
                    self.active = self.step(self.active, &top, direction);
                }
            }
            "right" => {
                if let Some(entry) = self.active.map(|i| &top[i]) {
                    if !entry.submenu.is_empty() {
                        self.in_submenu = true;
                        self.sub_active = self.step(None, &entry.submenu, 1);
                    }
                }
            }
            "left" => {
                self.in_submenu = false;
                self.sub_active = None;
            }
            "enter" | "space" => {
                let picked = if self.in_submenu {
                    self.active
                        .zip(self.sub_active)
                        .map(|(i, s)| top[i].submenu[s].clone())
                } else {
                    self.active.map(|i| top[i].clone())
                };
                if let Some(entry) = picked {
                    if !entry.submenu.is_empty() {
                        self.in_submenu = true;
                        self.sub_active = self.step(None, &entry.submenu, 1);
                    } else {
                        if !entry.keep_open || entry.action.as_ref() == "delete" && self.picked_shift { self.restore(window); }
                        self.choose(&entry, cx);
                    }
                }
            }
            _ => return,
        }
        self.hover.keyboard();
        cx.notify();
    }

    fn row(
        &self,
        id: (&'static str, usize),
        entry: &MenuEntry,
        dropdown_row_top: Option<f32>,
        highlighted: bool,
        cx: &mut Context<Self>,
        on_hover: impl Fn(&mut Self, &mut Context<Self>) + 'static,
        on_click: impl Fn(&mut Self, &mut Context<Self>) + 'static,
    ) -> gpui::AnyElement {
        if entry.separator {
            return div()
                .h(px(13.0))
                .flex_none()
                .mx(px(-PANEL_PADDING))
                .flex()
                .items_center()
                .child(div().h(px(1.0)).w_full().bg(Theme::border_subtle()))
                .into_any_element();
        }
        if entry.heading {
            if let Some(color) = entry.icon_color {
                return div()
                    .debug_selector(|| "menu-color-heading".into())
                    .w_full().flex_none().h(px(33.0)).mb(px(4.0))
                    .flex().items_center().px(px(16.0))
                    .border_b_1().border_color(Theme::border_subtle())
                    .child(
                        div().debug_selector(|| "menu-color-label".into())
                            .min_w_0()
                            .when(dropdown_row_top.is_none(), |label| label.truncate())
                            .when(dropdown_row_top.is_some(), |label| label.w_full())
                            .text_size(px(12.0)).line_height(px(16.0))
                            .font(self.label_font(FontWeight::SEMIBOLD))
                            .text_color(color).child(self.label_content(entry, dropdown_row_top)),
                    )
                    .into_any_element();
            }
            return div().w_full().h(px(32.0)).flex_none().px(px(12.0)).flex().items_center()
                .text_size(px(12.0)).line_height(px(16.0)).font(crate::theme::inter(FontWeight::SEMIBOLD))
                .text_color(Theme::text_secondary()).child(entry.label.clone()).into_any_element();
        }
        if let Some(slider) = &entry.slider {
            let action = entry.action.clone();
            let menu = cx.entity();
            return div()
                .w_full()
                .flex_none()
                .my(px(2.0))
                .px(px(12.0))
                .py(px(10.0))
                .rounded(px(12.0))
                .bg(alpha(Theme::surface_inset(), 0.2))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(8.0))
                        .mb(px(8.0))
                        .child(icon(slider.glyph, 16.0, slider.glyph_color))
                        .child(div().text_size(px(14.0)).line_height(px(20.0)).text_color(Theme::text_secondary()).child(entry.label.clone()))
                        .child(div().ml_auto().text_size(px(12.0)).text_color(Theme::text_tertiary()).child(slider.value_text.clone())),
                )
                .child(
                    crate::slider::Slider::new(("menu-slider", id.1), slider.value)
                        .range(slider.min, slider.max)
                        .step(1.0)
                        .on_change(move |value: &f32, _window, cx| {
                            let value = *value;
                            let action = action.clone();
                            menu.update(cx, |_, cx| cx.emit(MenuEvent::Changed(action, value)));
                        }),
                )
                .into_any_element();
        }
        if let Some((size, line, top, bottom, _)) = entry.note {
            return div().w_full().flex_none().px(px(8.0)).pt(px(top)).pb(px(bottom))
                .text_size(px(size)).line_height(px(line)).text_color(Theme::text_muted())
                .child(entry.label.clone()).into_any_element();
        }
        let foreground = if entry.destructive {
            // DropdownMenu uses Tailwind v4 red-400 and red-500.
            if self.dropdown { tw::red_400_v4() } else { tw::red_400() }
        } else if highlighted {
            Theme::text_primary()
        } else if self.dropdown {
            crate::theme::dropdown_text()
        } else {
            Theme::text_secondary()
        };
        let background = if highlighted && !entry.disabled {
            if entry.destructive {
                alpha(if self.dropdown { tw::red_500_v4() } else { tw::red_500() }, 0.2)
            } else {
                Theme::interactive_muted()
            }
        } else {
            gpui::Rgba { r: 0.0, g: 0.0, b: 0.0, a: 0.0 }
        };
        let on_hover = std::rc::Rc::new(on_hover);
        let move_hover = on_hover.clone();
        let has_icon = entry.icon.is_some();
        let has_avatar = !entry.avatar_label.is_empty();
        let row = div()
            .id(id)
            .debug_selector(|| format!("menu-action-{}", entry.action).into())
            .h(px(entry.height(self.dropdown)))
            .w_full()
            .flex_none()
            .px(px(8.0))
            .flex()
            .when(self.rtl, |row| row.flex_row_reverse().text_right())
            .items_center()
            .gap(px(8.0))
            .rounded(px(4.0))
            .bg(background)
            .when(entry.disabled, |r| r.opacity(0.5))
            .when(!entry.disabled, |r| r.cursor_pointer())
            .on_hover(cx.listener(move |this, over: &bool, _, cx| {
                if *over {
                    if this.hover.enter(id) {
                        on_hover(this, cx);
                        cx.notify();
                    }
                } else if let Some(epoch) = this.hover.leave(id) {
                    this.hover_leave(epoch, cx);
                }
            }))
            // Native window exit need not generate Div::on_hover(false). Re-entering the same
            // row must still reclaim pointer ownership, without refreshing on every mouse move.
            .on_mouse_move(cx.listener(move |this, event: &gpui::MouseMoveEvent, window, cx| {
                if event.pressed_button.is_none() && window.is_window_hovered() && this.hover.enter(id) {
                    move_hover(this, cx);
                    cx.notify();
                }
            }))
            .on_click({
                let restore = entry.selectable() && entry.submenu.is_empty() && !entry.keep_open;
                let delete = entry.action.as_ref() == "delete";
                cx.listener(move |this, event: &gpui::ClickEvent, window, cx| {
                    this.picked_shift = event.modifiers().shift;
                    if restore || delete && this.picked_shift { this.restore(window); }
                    on_click(this, cx);
                })
            })
            .children(entry.leading_check.map(|on| {
                div().size(px(16.0)).flex_none().when(on, |slot| slot.child(icon("icons/lucide-check.svg", 16.0, foreground)))
            }))
            // Server/guild avatar (circle, 22px) — takes precedence over icon
            .when(has_avatar, |row| {
                let avatar_size = px(22.0);
                match &entry.avatar_image {
                    Some(img_data) => row.child(
                        gpui::img(img_data.clone())
                            .size(avatar_size)
                            .flex_none()
                            .rounded_full()
                            .object_fit(gpui::ObjectFit::Cover),
                    ),
                    None => row.child(
                        div()
                            .size(avatar_size)
                            .flex_none()
                            .flex()
                            .items_center()
                            .justify_center()
                            .rounded_full()
                            .bg(crate::theme::Theme::surface_inset())
                            .text_size(px(10.0))
                            .font(crate::theme::inter(FontWeight::BOLD))
                            .text_color(foreground)
                            .child(gpui::SharedString::from(entry.avatar_label.chars().next().map(|ch| ch.to_uppercase().to_string()).unwrap_or_default())),
                    ),
                }
            })
            // Static SVG icon (only when no avatar)
            .when(!has_avatar, |row| {
                row.children(entry.icon.map(|path| {
                    let glyph = icon(
                        path,
                        if entry.icon_tile.is_some() { 20.0 } else { 16.0 },
                        entry.icon_tile.map(|(color, _)| color).or(entry.icon_color).unwrap_or_else(|| if entry.accent { crate::theme::Theme::accent_primary_text() } else { foreground }),
                    );
                    if let Some((_, background)) = entry.icon_tile {
                        div().size(px(36.0)).flex_none().rounded(px(12.0)).bg(background)
                            .flex().items_center().justify_center().child(glyph).into_any_element()
                    } else { glyph.into_any_element() }
                }))
            })
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .justify_center()
                    .gap(px(2.0))
                    .when(!has_icon, |c| c)
                    .child(
                        div()
                            .truncate()
                            .text_size(px(if entry.icon_tile.is_some() { 14.0 } else { 13.0 }))
                            // Pin line boxes so label+description sit tight (GPUI phi() otherwise spreads them).
                            .line_height(px(entry.label_line_height(self.dropdown)))
                            .font(self.label_font(FontWeight::MEDIUM))
                            .text_color(foreground)
                            .child(self.label_content(entry, dropdown_row_top)),
                    )
                    .when(!entry.description.is_empty(), |c| {
                        c.child(
                            div()
                                .truncate()
                                .text_size(px(if entry.icon_tile.is_some() { 12.0 } else { 11.0 }))
                                .line_height(px(16.0))
                                .text_color(Theme::text_tertiary())
                                .when(entry.icon_tile.is_some(), |label| label.font(crate::theme::inter(FontWeight::NORMAL)).text_color(Theme::text_muted()))
                                .child(entry.description.clone()),
                        )
                    }),
            )
            .when(!entry.shortcut.is_empty(), |r| {
                r.child(
                    div()
                        .text_left()
                        .text_size(px(12.0))
                        .text_color(Theme::text_tertiary())
                        .child(entry.shortcut.clone()),
                )
            })
            .when(!entry.badge.is_empty(), |row| row.child(
                div().h(px(18.0)).min_w(px(18.0)).px(px(6.0)).rounded_full()
                    .flex().items_center().justify_center().bg(tw::red_500()).text_color(gpui::white())
                    .text_size(px(10.0)).font(crate::theme::inter(FontWeight::SEMIBOLD)).child(entry.badge.clone())
            ))
            .when(!entry.submenu.is_empty(), |r| {
                r.child(
                    icon(if self.rtl { "icons/lucide-chevron-left.svg" } else { "icons/lucide-chevron-right.svg" }, 16.0, foreground).opacity(0.6),
                )
            })
            .children(entry.checked.map(|checked| {
                div()
                    .size(px(20.0))
                    .flex_none()
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded(px(4.0))
                    .border_1()
                    .border_color(if checked { Theme::border_default() } else { Theme::border_subtle() })
                    .when(checked, |b| {
                        b.bg(Theme::surface_inset())
                            .child(icon("icons/lucide-check.svg", 14.0, Theme::text_primary()))
                    })
            }))
            .into_any_element();
        let Some(tooltip) = &entry.tooltip else { return row };
        // Keep the row's own hover handler for menu navigation, including on disabled items.
        let key = SharedString::from(format!("menu-tooltip-{}", entry.action));
        div()
            .id(key.clone())
            .w_full()
            .flex_none()
            .child(row)
            .rich_tooltip(key, entry.label.clone(), Side::Top, tooltip.clone())
            .into_any_element()
    }

    fn panel(&self, entries: &[MenuEntry], height_limit: f32, is_main: bool) -> gpui::Div {
        let content = self.content_height(entries, is_main);
        div()
            .w(px(if is_main { self.width } else { Self::WIDTH }))
            .h(px(content.min(height_limit) + if self.dropdown { 0.0 } else { 2.0 }))
            .flex_none()
            .when(self.dropdown, |panel| panel.rounded(px(8.0)))
            .when(!self.dropdown, |panel| panel.rounded(px(PANEL_RADIUS))
                .border_1().border_color(Theme::border_default()).shadow_lg())
            .bg(if self.dropdown { crate::theme::dropdown_surface() } else { crate::theme::popup_surface() })
            .occlude()
    }
}

impl Render for Menu {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if (!window.is_window_hovered() || !window.is_window_active()) && self.hover.exit_window() {
            self.active = None;
            self.sub_active = None;
            self.in_submenu = false;
        }
        let viewport = window.viewport_size();
        let entries = self.entries.clone();
        let height_limit = MAX_HEIGHT.min(f32::from(viewport.height) - 16.0);

        let mut rows = Vec::with_capacity(entries.len());
        let align_labels = self.dropdown && cfg!(target_os = "windows") && gpui::text_scale() == 1.0;
        let fractional_dpi = window.scale_factor().fract() != 0.0;
        let mut row_top = PANEL_PADDING;
        for (index, entry) in entries.iter().enumerate() {
            let entry_for_click = entry.clone();
            let opens_sub = !entry.submenu.is_empty();
            let sub_first = self.step(None, &entry.submenu, 1);
            rows.push(self.row(
                ("menu-row", index),
                entry,
                (align_labels && (entry.heading || fractional_dpi)).then_some(row_top),
                self.active == Some(index) && !(self.in_submenu && !opens_sub),
                cx,
                move |this, _| {
                    if entry_for_click.selectable() {
                        let changed_parent = this.active != Some(index);
                        this.active = Some(index);
                        if changed_parent || !opens_sub {
                            this.in_submenu = false;
                            this.sub_active = None;
                        }
                    } else {
                        this.active = None;
                        this.in_submenu = false;
                        this.sub_active = None;
                    }
                },
                {
                    let entry = entry.clone();
                    move |this, cx| {
                        if opens_sub {
                            this.active = Some(index);
                            this.in_submenu = true;
                            this.sub_active = sub_first;
                            cx.notify();
                        } else {
                            this.choose(&entry, cx);
                        }
                    }
                },
            ));
            if align_labels { row_top += entry.height(true); }
        }

        // Submenu of the active row: to the right of the panel, flipped when it would leave the window.
        let submenu = self.active.and_then(|index| {
            let parent = &entries[index];
            if parent.submenu.is_empty() {
                return None;
            }
            let top = PANEL_PADDING + self.rows_height(&entries[..index]);
            // Vertical collision: keep the submenu inside the window, sliding it up or down; when it fits
            // neither way its height shrinks (it scrolls) until it does.
            let viewport_h = f32::from(viewport.height);
            let available = (viewport_h - 16.0).max(0.0);
            let quick_h = if self.quick.is_empty() { 0.0 } else { QUICK_HEIGHT };
            let main_h = self.content_height(&entries, true).min(height_limit);
            let menu_top = f32::from(self.position.y).min(viewport_h - main_h - 8.0).max(8.0);
            let sub_content = self.content_height(&parent.submenu, false);
            let sub_limit = 320.0_f32.min(available);
            let sub_h = sub_content.min(sub_limit);
            let wanted = menu_top + quick_h + top - PANEL_PADDING;
            let sub_top = wanted.min(viewport_h - 8.0 - sub_h).max(8.0) - menu_top;
            let sub_width = parent.submenu_width.unwrap_or(Self::WIDTH).min((f32::from(viewport.width) - 16.0).max(0.0));
            let main_left = f32::from(self.position.x).min(f32::from(viewport.width) - self.width - 8.0).max(8.0);
        let left_fits = main_left >= sub_width + 16.0;
        let right_fits = main_left + self.width + sub_width + 16.0 <= f32::from(viewport.width);
        let flip = !right_fits || (self.rtl && left_fits);
            let left = if flip { -((sub_width + 8.0).min(main_left - 8.0).max(0.0)) } else { self.width + 8.0 };
            let sub_rows: Vec<_> = parent
                .submenu
                .iter()
                .enumerate()
                .map(|(sub_index, sub)| {
                    let sub_entry = sub.clone();
                    self.row(
                        ("menu-sub-row", sub_index),
                        sub,
                        None,
                        self.in_submenu && self.sub_active == Some(sub_index),
                        cx,
                        move |this, _| {
                            this.in_submenu = true;
                            this.sub_active = Some(sub_index);
                        },
                        move |this, cx| this.choose(&sub_entry, cx),
                    )
                })
                .collect();
            let bounds = Rc::new(Cell::new(None));
            let measure = Rc::clone(&bounds);
            Some((
                self.panel(&parent.submenu, sub_limit, false)
                    .w(px(sub_width))
                    .absolute()
                    .left(px(left))
                    .top(px(sub_top))
                    .id("menu-sub-panel")
                    .child(crate::occluder::probe())
                    .child(
                        gpui::canvas(move |bounds, _, _| measure.set(Some(bounds)), |_, _, _, _| {})
                            .absolute()
                            .inset_0(),
                    )
                    .on_hover(cx.listener(|this, over: &bool, _, cx| {
                        if let Some(epoch) = this.hover.panel(*over) {
                            this.hover_leave(epoch, cx);
                        }
                    }))
                    .on_mouse_move(cx.listener(|this, _, _, _| { this.hover.panel(true); }))
                    .child(
                        div()
                            .id("menu-sub-scroll")
                            .size_full()
                            .p(px(PANEL_PADDING))
                            .flex()
                            .flex_col()
                            .overflow_y_scroll()
                            .children(sub_rows),
                    ),
                bounds,
            ))
        });
        let submenu_bounds = submenu.as_ref().map(|(_, bounds)| Rc::clone(bounds));

        let quick_row = (!self.quick.is_empty()).then(|| {
            div()
                .w_full()
                .h(px(QUICK_HEIGHT))
                .flex_none()
                .flex()
                .flex_col()
                .child(
                    div().h(px(52.0)).flex().children(self.quick.iter().enumerate().map(|(index, quick)| {
                        let action = quick.action.clone();
                        let selected = quick.selected;
                        div()
                            .id(("menu-quick", index))
                            .debug_selector(move || format!("menu-quick-{index}-selected-{selected}").into())
                            .flex_1()
                            .flex()
                            .items_center()
                            .justify_center()
                            .cursor_pointer()
                            .when(index == 0, |item| item.rounded_tl(px(PANEL_RADIUS)))
                            .when(index + 1 == self.quick.len(), |item| item.rounded_tr(px(PANEL_RADIUS)))
                            .when(selected, |item| item.bg(Theme::accent_subtle()))
                            .when(!selected, |item| item.hover(|s| s.bg(Theme::interactive_active())))
                            .active(|s| s.bg(Theme::accent_subtle()))
                            .on_click(cx.listener(move |_, _, _, cx| {
                                cx.emit(MenuEvent::Picked(action.clone()));
                            }))
                            .children(quick.image.clone().map(|image| {
                                gpui::img(image).size(px(28.0)).object_fit(gpui::ObjectFit::Contain)
                            }))
                    })),
                )
                .child(div().h(px(1.0)).w_full().bg(alpha(Theme::surface_inset(), 0.4)))
        });

        deferred(
            anchored()
                .position(self.position)
                .anchor(Corner::TopLeft)
                .snap_to_window_with_margin(px(if self.dropdown { 0.0 } else { 8.0 }))
                .child(
                    div()
                        .relative()
                        .key_context("Menu")
                        .track_focus(&self.focus)
                        .on_key_down(cx.listener(Self::key_down))
                        .on_mouse_down_out(cx.listener(move |this, event: &gpui::MouseDownEvent, window, cx| {
                            if event.button == gpui::MouseButton::Left
                                && this.toggle_trigger.is_some_and(|bounds| bounds.contains(&event.position))
                            {
                                return;
                            }
                            // The absolute submenu lies outside the main panel's hitbox.
                            if submenu_bounds.as_ref().and_then(|bounds| bounds.get())
                                .is_some_and(|bounds| bounds.contains(&event.position))
                            {
                                return;
                            }
                            this.restore(window);
                            cx.emit(MenuEvent::Closed);
                        }))
                        .child(crate::occluder::probe())
                        .child(
                            self.panel(&entries, height_limit, true).flex().flex_col().children(quick_row).child(
                                div()
                                    .id("menu-scroll")
                                    .w_full()
                                    .flex_1()
                                    .min_h_0()
                                    .p(px(PANEL_PADDING))
                                    .flex()
                                    .flex_col()
                                    .overflow_y_scroll()
                                    .children(rows),
                            )
                            .with_animation(
                                "menu-open",
                                gpui::Animation::new(std::time::Duration::from_millis(120)),
                                |frame, delta| frame.opacity(delta),
                            ),
                        )
                        .children(submenu.map(|(panel, _)| panel)),
                ),
        )
        // Above the profile modal (priority 200) and dialogs (210): a context menu is the
        // top transient layer and must overlay any modal/dialog it was opened from (the
        // profile modal's own 3-dot menu rendered under it at the old priority 30). Below
        // the tooltip (300).
        .with_priority(250)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::{point, size, Modifiers, TestAppContext, VisualTestContext};

    #[gpui::test]
    fn dropdown_ellipsis_uses_shaped_positions(cx: &mut TestAppContext) {
        cx.update(crate::init);
        cx.add_empty_window().update(|window, _| {
            let mut font = crate::theme::inter(FontWeight::SEMIBOLD);
            font.features = gpui::FontFeatures(std::sync::Arc::new(vec![("kern".into(), 1)]));
            let shape = |text: SharedString| {
                let mut run = window.text_style().to_run(text.len());
                run.font = font.clone();
                window.text_system().shape_line(text, px(12.0), &[run], None)
            };
            let title: SharedString = "Çalışma AVATAR Takımı ve arkadaşlar".into();
            let full = shape(title.clone());
            let (exact, suffix) = Menu::dropdown_line(title.clone(), full.width, shape);
            assert_eq!(exact.text, title);
            assert!(suffix.is_none());

            let visible = "Çalışma AVATAR";
            let cut = full.x_for_index(visible.len());
            let width = cut + shape("…".into()).width;
            let (prefix, suffix) = Menu::dropdown_line(title, width, shape);
            let (dots, x) = suffix.expect("truncated title");
            assert_eq!(prefix.text.as_ref(), visible);
            assert_eq!(dots.text.as_ref(), "…");
            assert_eq!(x + dots.width, width);
        });
    }

    struct MenuFixture {
        menu: Option<Entity<Menu>>,
        events: Vec<String>,
    }

    impl MenuFixture {
        fn new(x: f32, window: &mut Window, cx: &mut Context<Self>) -> Self {
            let entries = vec![MenuEntry::item("input", "Input device")
                .submenu(vec![MenuEntry::item("voice_input:headset", "Headset")])];
            let menu = Menu::open(point(px(x), px(100.0)), entries, window, cx);
            cx.subscribe(&menu, |fixture, _, event, cx| match event {
                MenuEvent::Picked(action) if fixture.menu.is_some() => {
                    fixture.events.push(action.to_string());
                }
                MenuEvent::Closed => {
                    fixture.events.push("closed".to_owned());
                    fixture.menu = None;
                    cx.notify();
                }
                _ => {}
            }).detach();
            Self { menu: Some(menu), events: Vec::new() }
        }
    }

    impl Render for MenuFixture {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            div().size_full().children(self.menu.clone())
        }
    }

    fn draw(cx: &mut VisualTestContext) {
        crate::occluder::begin_frame();
        cx.update(|window, app| window.draw(app).clear());
    }

    #[gpui::test]
    fn arabic_menu_prefers_left_when_possible_and_keeps_logical_shortcuts(cx: &mut TestAppContext) {
        for x in [28.0, 365.0] {
            let (view, visual) = cx.add_window_view(|window, cx| MenuFixture::new(x, window, cx));
            visual.simulate_resize(size(px(980.0), px(500.0)));
            visual.update(|_, app| {
                let menu = view.read(app).menu.clone().unwrap();
                menu.update(app, |menu, _| menu.set_rtl(true));
            });
            draw(visual);
            visual.simulate_keystrokes("down left");
            draw(visual);
            let rect = crate::occluder::rects().get(1).copied().expect("submenu");
            assert_eq!(rect.center().x > px(x), x < 100.0);
            visual.simulate_keystrokes("right left enter");
            visual.update(|_, app| assert_eq!(view.read(app).events, ["voice_input:headset", "closed"]));
        }
    }

    #[gpui::test]
    fn clicking_submenu_picks_before_dismissing_on_both_sides(cx: &mut TestAppContext) {
        for x in [40.0, 650.0] {
            let (view, visual) = cx.add_window_view(|window, cx| MenuFixture::new(x, window, cx));
            visual.simulate_resize(size(px(900.0), px(500.0)));
            draw(visual);
            visual.simulate_keystrokes("down right");
            draw(visual);
            let bounds = crate::occluder::rects().get(1).copied().expect("submenu rendered");
            assert_eq!(bounds.center().x > px(x), x < 100.0);
            visual.simulate_click(bounds.center(), Modifiers::none());
            visual.update(|_, app| assert_eq!(view.read(app).events, ["voice_input:headset", "closed"]));
        }
    }

    #[gpui::test]
    fn toggle_trigger_keeps_menu_until_click_handler(cx: &mut TestAppContext) {
        let (view, visual) = cx.add_window_view(|window, cx| MenuFixture::new(40.0, window, cx));
        visual.simulate_resize(size(px(900.0), px(500.0)));
        let trigger = gpui::Bounds::new(point(px(400.), px(400.)), size(px(40.), px(40.)));
        visual.update(|_, app| {
            let menu = view.read(app).menu.clone().unwrap();
            menu.update(app, |menu, _| menu.set_toggle_trigger(trigger));
        });
        draw(visual);
        visual.simulate_click(trigger.center(), Modifiers::none());
        visual.update(|_, app| assert!(view.read(app).events.is_empty()));
        visual.simulate_click(point(px(550.), px(420.)), Modifiers::none());
        visual.update(|_, app| assert_eq!(view.read(app).events, ["closed"]));
    }

    #[gpui::test]
    fn clicking_outside_both_panels_still_closes_the_menu(cx: &mut TestAppContext) {
        let (view, visual) = cx.add_window_view(|window, cx| MenuFixture::new(40.0, window, cx));
        visual.simulate_resize(size(px(900.0), px(500.0)));
        draw(visual);
        visual.simulate_keystrokes("down right");
        draw(visual);
        assert_eq!(crate::occluder::rects().len(), 2);
        visual.simulate_click(point(px(850.0), px(450.0)), Modifiers::none());
        visual.update(|_, app| assert_eq!(view.read(app).events, ["closed"]));
    }
}
