//! `Calendar` (components/ui/calendar.tsx): one month, Monday-first, controlled.
//!
//! The kit has no locale or clock dependency: the caller passes the localized month / weekday
//! labels and today's date. Use [`days_in_month`], [`weekday_monday`] and [`month_grid`] for the
//! pure date math.

use crate::style::StyledExt;
use crate::theme::{alpha, radius, text, Theme};
use gpui::{
    div, prelude::*, px, AnyElement, App, ClickEvent, ElementId, Entity, IntoElement, ScrollWheelEvent, SharedString,
    Window,
};
use std::time::Instant;
use std::rc::Rc;

#[derive(Clone, Copy, PartialEq, Eq, Debug, PartialOrd, Ord)]
pub struct CalendarDate {
    pub year: i32,
    pub month: u32,
    pub day: u32,
}

impl CalendarDate {
    pub fn new(year: i32, month: u32, day: u32) -> Self {
        Self { year, month, day }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct CalendarCell {
    pub date: CalendarDate,
    pub outside: bool,
}

fn is_leap(year: i32) -> bool {
    year % 4 == 0 && (year % 100 != 0 || year % 400 == 0)
}

pub fn days_in_month(year: i32, month: u32) -> u32 {
    match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 if is_leap(year) => 29,
        2 => 28,
        _ => 0,
    }
}

/// Monday = 0 … Sunday = 6.
pub fn weekday_monday(year: i32, month: u32, day: u32) -> u32 {
    // Days since 1970-01-01 (a Thursday), Howard Hinnant's civil_from_days inverse.
    let y = if month <= 2 { year - 1 } else { year };
    let era = (if y >= 0 { y } else { y - 399 }) / 400;
    let yoe = y - era * 400;
    let mp = ((month as i32) + 9) % 12;
    let doy = (153 * mp + 2) / 5 + day as i32 - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    let days = era as i64 * 146_097 + doe as i64 - 719_468;
    ((days % 7 + 7 + 3) % 7) as u32
}

fn shift(year: i32, month: u32, delta: i32) -> (i32, u32) {
    let index = year * 12 + month as i32 - 1 + delta;
    (index.div_euclid(12), index.rem_euclid(12) as u32 + 1)
}

/// The six-week grid, including the adjacent months' days (React's `showOutsideDays`).
pub fn month_grid(year: i32, month: u32) -> Vec<CalendarCell> {
    let dim = days_in_month(year, month);
    let first = weekday_monday(year, month, 1) as i32;
    let (prev_year, prev_month) = shift(year, month, -1);
    let prev_dim = days_in_month(prev_year, prev_month) as i32;
    let (next_year, next_month) = shift(year, month, 1);
    (0..42)
        .map(|index| {
            let offset = index - first;
            if offset < 0 {
                CalendarCell {
                    date: CalendarDate::new(prev_year, prev_month, (prev_dim + offset + 1) as u32),
                    outside: true,
                }
            } else if offset >= dim as i32 {
                CalendarCell {
                    date: CalendarDate::new(next_year, next_month, (offset - dim as i32 + 1) as u32),
                    outside: true,
                }
            } else {
                CalendarCell {
                    date: CalendarDate::new(year, month, offset as u32 + 1),
                    outside: false,
                }
            }
        })
        .collect()
}

type MonthHandler = Rc<dyn Fn(&i32, &mut Window, &mut App)>;
type SelectHandler = Rc<dyn Fn(&CalendarDate, &mut Window, &mut App)>;
/// Called with `(year, month)` when the month / year list jumps straight to a month.
type JumpHandler = Rc<dyn Fn(&(i32, u32), &mut Window, &mut App)>;

/// A wheel: `offset` is how far (in rows) it is turned past the value in the centre, `target` the rows the last
/// wheel input still has to turn it; both ease out frame by frame.
#[derive(Clone, Copy)]
struct WheelState {
    offset: f32,
    target: f32,
    tick: Instant,
}

impl WheelState {
    fn new() -> Self {
        Self { offset: 0.0, target: 0.0, tick: Instant::now() }
    }

    fn moving(&self) -> bool {
        self.offset.abs() > 0.004 || self.target.abs() > 0.004
    }
}

const MONTH_NAMES: [&str; 12] = [
    "January", "February", "March", "April", "May", "June", "July", "August", "September", "October", "November",
    "December",
];


#[derive(IntoElement)]
pub struct Calendar {
    id: ElementId,
    year: i32,
    month: u32,
    month_label: SharedString,
    weekdays: Vec<SharedString>,
    selected: Option<CalendarDate>,
    today: Option<CalendarDate>,
    min: Option<CalendarDate>,
    max: Option<CalendarDate>,
    show_outside_days: bool,
    cell_size: f32,
    on_month: Option<MonthHandler>,
    on_select: Option<SelectHandler>,
    on_jump: Option<JumpHandler>,
    month_names: Vec<SharedString>,
}

impl Calendar {
    pub fn new(
        id: impl Into<ElementId>,
        year: i32,
        month: u32,
        month_label: impl Into<SharedString>,
    ) -> Self {
        Self {
            id: id.into(),
            year,
            month,
            month_label: month_label.into(),
            weekdays: vec!["Mo".into(), "Tu".into(), "We".into(), "Th".into(), "Fr".into(), "Sa".into(), "Su".into()],
            selected: None,
            today: None,
            min: None,
            max: None,
            show_outside_days: true,
            cell_size: 36.0,
            on_month: None,
            on_select: None,
            on_jump: None,
            month_names: MONTH_NAMES.iter().map(|name| SharedString::from(*name)).collect(),
        }
    }

    /// Seven labels, Monday first.
    pub fn weekdays(mut self, weekdays: Vec<SharedString>) -> Self {
        self.weekdays = weekdays;
        self
    }

    pub fn selected(mut self, date: Option<CalendarDate>) -> Self {
        self.selected = date;
        self
    }

    pub fn today(mut self, date: Option<CalendarDate>) -> Self {
        self.today = date;
        self
    }

    pub fn min(mut self, date: Option<CalendarDate>) -> Self {
        self.min = date;
        self
    }

    pub fn max(mut self, date: Option<CalendarDate>) -> Self {
        self.max = date;
        self
    }

    pub fn show_outside_days(mut self, show: bool) -> Self {
        self.show_outside_days = show;
        self
    }

    pub fn cell_size(mut self, size: f32) -> Self {
        self.cell_size = size;
        self
    }

    /// The previous/next arrows: `-1` / `1`. The caller owns the shown month and its label.
    pub fn on_month(mut self, handler: impl Fn(&i32, &mut Window, &mut App) + 'static) -> Self {
        self.on_month = Some(Rc::new(handler));
        self
    }

    /// Enables the month / year wheels: pressing the title swaps the days for two wheels (month and year) that
    /// scroll row by row under a centre band, like the macOS / iOS date picker. The month wheel runs on through
    /// the years. A wheel step or a press on a row calls this with the new `(year, month)`.
    pub fn on_jump(mut self, handler: impl Fn(&(i32, u32), &mut Window, &mut App) + 'static) -> Self {
        self.on_jump = Some(Rc::new(handler));
        self
    }

    /// The twelve localized month names for the month list (January first).
    pub fn month_names(mut self, names: Vec<SharedString>) -> Self {
        if names.len() == 12 {
            self.month_names = names;
        }
        self
    }

    pub fn on_select(
        mut self,
        handler: impl Fn(&CalendarDate, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_select = Some(Rc::new(handler));
        self
    }
}

impl RenderOnce for Calendar {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let selected = self.selected;
        let today = self.today;
        // the month / year wheels: open flag and, per wheel, the fraction of a row it is scrolled past
        // (rows, last wheel event), which eases back to the centre when the wheel stops
        let open_state = window.use_keyed_state((self.id.clone(), "picker-open"), cx, |_, _| false);
        let months_slide = window.use_keyed_state((self.id.clone(), "months-slide"), cx, |_, _| WheelState::new());
        let years_slide = window.use_keyed_state((self.id.clone(), "years-slide"), cx, |_, _| WheelState::new());
        let picker_open = *open_state.read(cx) && self.on_jump.is_some();
        let (min, max) = (self.min, self.max);
        let size = self.cell_size;
        let cells = month_grid(self.year, self.month);
        // days: square cells with a 2px gap, no row margins
        let mut grid = div().flex().flex_col().gap(px(2.0));
        for week in cells.chunks(7) {
            let mut row = div().flex().gap(px(2.0));
            for cell in week {
                let date = cell.date;
                let disabled = min.is_some_and(|min| date < min) || max.is_some_and(|max| date > max);
                if !self.show_outside_days && cell.outside {
                    row = row.child(div().w(px(size)).h(px(size)).flex_none());
                    continue;
                }
                let is_selected = selected == Some(date);
                let is_today = today == Some(date);
                let mut day = div()
                    .id(ElementId::Name(SharedString::from(format!(
                        "{}-{}-{}-{}",
                        self.id, date.year, date.month, date.day
                    ))))
                    .relative()
                    .w(px(size))
                    .h(px(size))
                    .flex_none()
                    .flex()
                    .items_center()
                    .justify_center()
                    .radius(radius::LG)
                    .text_px(text::SM)
                    .text_color(if cell.outside { alpha(Theme::text_muted(), 0.6) } else { Theme::text_primary() })
                    .when(is_today && !is_selected, |day| {
                        day.text_color(Theme::accent_primary_text())
                            .medium()
                            .border_1()
                            .border_color(alpha(Theme::accent_primary(), 0.55))
                    })
                    .when(is_selected, |day| {
                        day.bg(Theme::accent_primary())
                            .text_color(Theme::on_accent_button())
                            .semibold()
                    })
                    .when(disabled, |day| day.text_color(alpha(Theme::text_muted(), 0.45)))
                    .when(!disabled && !is_selected, |day| {
                        day.cursor_pointer().hover(|style| style.bg(Theme::interactive_hover()))
                    })
                    .when(!disabled && is_selected, |day| day.cursor_pointer());
                if let Some(handler) = self.on_select.clone().filter(|_| !disabled) {
                    day = day.on_click(move |_: &ClickEvent, window: &mut Window, cx: &mut App| {
                        handler(&date, window, cx)
                    });
                }
                row = row.child(day.child(date.day.to_string()));
            }
            grid = grid.child(row);
        }
        // month navigation: two 28px icon buttons around the label
        let nav = |id: String, glyph: &'static str, handler: Option<MonthHandler>, delta: i32| {
            let mut button = div()
                .id(ElementId::Name(SharedString::from(id)))
                .size(px(28.0))
                .flex_none()
                .flex()
                .items_center()
                .justify_center()
                .radius(radius::MD)
                .cursor_pointer()
                .hover(|style| style.bg(Theme::interactive_hover()))
                .child(crate::icon(glyph, 16.0, Theme::text_tertiary()));
            if let Some(handler) = handler {
                button = button.on_click(move |_: &ClickEvent, window: &mut Window, cx: &mut App| handler(&delta, window, cx));
            }
            button
        };
        let width = size * 7.0 + 2.0 * 6.0;
        let mut weekdays = div().flex().gap(px(2.0));
        for day in &self.weekdays {
            weekdays = weekdays.child(
                div()
                    .w(px(size))
                    .h(px(28.0))
                    .flex_none()
                    .flex()
                    .items_center()
                    .justify_center()
                    .text_px(text::XS)
                    .medium()
                    .text_color(Theme::text_muted())
                    .child(day.clone()),
            );
        }
        let jump = self.on_jump.clone();
        let toggle = open_state.clone();
        let title = div()
            .id(ElementId::Name(SharedString::from(format!("{}-title", self.id))))
            .h(px(28.0))
            .px(px(8.0))
            .flex()
            .items_center()
            .gap(px(4.0))
            .radius(radius::MD)
            .text_px(text::SM)
            .semibold()
            .text_color(Theme::text_primary())
            .child(self.month_label.clone())
            .when(jump.is_some(), |title| {
                title
                    .cursor_pointer()
                    .hover(|style| style.bg(Theme::interactive_hover()))
                    .child(crate::icon(
                        if picker_open { "icons/lucide-chevron-up.svg" } else { "icons/lucide-chevron-down.svg" },
                        14.0,
                        Theme::text_tertiary(),
                    ))
                    .on_click(move |_: &ClickEvent, _, cx: &mut App| {
                        toggle.update(cx, |open, cx| {
                            *open = !*open;
                            cx.notify();
                        });
                    })
            });
        let mut header = div().h(px(32.0)).flex().items_center().justify_between();
        header = if picker_open {
            // while a list is open the arrows step nothing: keep their place so the title does not move
            header
                .child(div().size(px(28.0)).flex_none())
                .child(title)
                .child(div().size(px(28.0)).flex_none())
        } else {
            header
                .child(nav(format!("{}-previous", self.id), "icons/lucide-chevron-left.svg", self.on_month.clone(), -1))
                .child(title)
                .child(nav(format!("{}-next", self.id), "icons/lucide-chevron-right.svg", self.on_month.clone(), 1))
        };
        let body: gpui::AnyElement = if picker_open {
            // two wheels (month, year) drawn as the front of a cylinder, as on macOS / iOS: the row in the centre band
            // is the value, rows turn away from you above and below it (smaller, fainter, pulled together), the
            // wheel turns smoothly instead of jumping a row at a time, and a press on a row turns it there
            const ROW: f32 = 36.0;
            /// the angle between two neighbouring rows on the drum
            const STEP: f32 = 0.34;
            let height = 28.0 + 6.0 + size * 6.0 + 2.0 * 5.0;
            let radius_of_drum = ROW / STEP.sin();
            let (current_year, current_month) = (self.year, self.month);
            let (year_low, year_high) = (self.min.map_or(1, |min| min.year), self.max.map_or(9999, |max| max.year));
            let (min, max) = (self.min, self.max);
            let allowed = move |year: i32, month: u32| {
                !(min.is_some_and(|min| (year, month) < (min.year, min.month))
                    || max.is_some_and(|max| (year, month) > (max.year, max.month)))
            };
            // what a step of the month wheel / the year wheel does to the shown (year, month); false = not possible
            let jump_months = jump.clone();
            // the month wheel runs on through the years: after December comes January of the next year
            let month_index = current_year * 12 + current_month as i32 - 1;
            let step_months: Rc<dyn Fn(i32, &mut Window, &mut App) -> bool> = Rc::new(move |steps, window, cx| {
                let index = month_index + steps;
                let (year, month) = (index.div_euclid(12), index.rem_euclid(12) as u32 + 1);
                if year >= year_low && year <= year_high && allowed(year, month) {
                    if let Some(jump) = &jump_months { jump(&(year, month), window, cx); }
                    true
                } else {
                    false
                }
            });
            let jump_years = jump.clone();
            let step_years: Rc<dyn Fn(i32, &mut Window, &mut App) -> bool> = Rc::new(move |steps, window, cx| {
                let year = current_year + steps;
                if year < year_low || year > year_high { return false; }
                let mut month = current_month;
                if let Some(min) = min.filter(|min| (year, month) < (min.year, min.month)) { month = min.month; }
                if let Some(max) = max.filter(|max| (year, month) > (max.year, max.month)) { month = max.month; }
                if let Some(jump) = &jump_years { jump(&(year, month), window, cx); }
                true
            });
            // advance a wheel by one frame (outside rendering, where the parent may be updated)
            let advance = |slide: Entity<WheelState>, step: Rc<dyn Fn(i32, &mut Window, &mut App) -> bool>, edge: (bool, bool), window: &mut Window, cx: &mut App| {
                let mut state = *slide.read(cx);
                if !edge.1 { state.target = state.target.min(0.0); state.offset = state.offset.min(0.0); }
                if !edge.0 { state.target = state.target.max(0.0); state.offset = state.offset.max(0.0); }
                let seconds = state.tick.elapsed().as_secs_f32().clamp(0.0, 0.05);
                if state.target.abs() > 0.004 {
                    let share = 1.0 - (-seconds * 14.0).exp();
                    let moved = state.target * share;
                    state.offset += moved;
                    state.target -= moved;
                } else {
                    state.target = 0.0;
                    state.offset -= state.offset * (1.0 - (-seconds * 16.0).exp());
                    if state.offset.abs() < 0.004 { state.offset = 0.0; }
                }
                let mut steps = 0;
                while state.offset >= 0.5 { state.offset -= 1.0; steps += 1; }
                while state.offset <= -0.5 { state.offset += 1.0; steps -= 1; }
                state.tick = Instant::now();
                if steps != 0 && !step(steps, window, cx) {
                    // at the end of the range: stop there
                    state.offset = 0.0;
                    state.target = 0.0;
                }
                slide.update(cx, |current, _| *current = state);
            };
            // is there a row before / after the one in the centre? Without one the wheel must not turn that way
            let month_exists = move |index: i32| {
                let (year, month) = (index.div_euclid(12), index.rem_euclid(12) as u32 + 1);
                year >= year_low && year <= year_high && allowed(year, month)
            };
            let months_edge = (month_exists(month_index - 1), month_exists(month_index + 1));
            let years_edge = (current_year - 1 >= year_low, current_year + 1 <= year_high);
            let month_names = self.month_names.clone();
            let id = self.id.clone();
            let wheel = move |name: &'static str,
                              width: f32,
                              current: i32,
                              slide: Entity<WheelState>,
                              offset: f32,
                              edge: (bool, bool),
                              label: Rc<dyn Fn(i32) -> Option<SharedString>>,
                              step: Rc<dyn Fn(i32, &mut Window, &mut App) -> bool>|
                  -> AnyElement {
                let scroll_slide = slide.clone();
                let mut column = div()
                    .id(ElementId::Name(SharedString::from(format!("{id}-{name}-wheel"))))
                    .relative()
                    .w(px(width))
                    .h(px(height))
                    .flex_none()
                    .overflow_hidden()
                    .on_scroll_wheel(move |event: &ScrollWheelEvent, window: &mut Window, cx: &mut App| {
                        // a mouse notch reports 3 lines: one notch is one row (a touchpad reports pixels, used as they
                        // are); wheel down (negative delta) turns to the next value
                        let delta = f32::from(event.delta.pixel_delta(px(ROW / 3.0)).y);
                        scroll_slide.update(cx, |state, _| {
                            state.target -= delta / ROW;
                            state.tick = Instant::now();
                            // nothing before the first / after the last value: the wheel stays where it is
                            if !edge.1 { state.target = state.target.min(0.0); state.offset = state.offset.min(0.0); }
                            if !edge.0 { state.target = state.target.max(0.0); state.offset = state.offset.max(0.0); }
                        });
                        window.refresh();
                        cx.stop_propagation();
                    });
                for k in -5..=5_i32 {
                    let Some(text) = label(current + k) else { continue };
                    let angle = (k as f32 - offset) * STEP;
                    if angle.abs() >= 1.32 { continue; }
                    let depth = angle.cos();
                    let press = step.clone();
                    let press_slide = slide.clone();
                    column = column.child(
                        div()
                            .id(ElementId::Name(SharedString::from(format!("{id}-{name}-{k}"))))
                            .absolute()
                            .left_0()
                            .right_0()
                            .top(px(height / 2.0 + radius_of_drum * angle.sin() - ROW / 2.0))
                            .h(px(ROW))
                            .flex()
                            .items_center()
                            .justify_center()
                            .text_size(px(16.0))
                            .line_height(px(ROW))
                            .opacity(depth.powf(2.2))
                            .text_color(if angle.abs() < 0.21 { Theme::text_primary() } else { Theme::text_secondary() })
                            .when(angle.abs() < 0.21, |row| row.semibold())
                            .when(k != 0, |row| row.cursor_pointer())
                            // the drum's perspective is a scale of the row (as the buttons' press feedback), not a new font size
                            .child(gpui::uniform_scale(
                                div().w_full().h(px(ROW)).flex().items_center().justify_center().child(text),
                                depth.powf(0.9),
                            ))
                            .on_click(move |_: &ClickEvent, window: &mut Window, cx: &mut App| {
                                // turn there smoothly: the rows are applied one by one as the wheel eases
                                press_slide.update(cx, |state, _| {
                                    state.target += k as f32;
                                    state.tick = Instant::now();
                                });
                                let _ = &press;
                                window.refresh();
                            }),
                    );
                }
                column.into_any_element()
            };
            let month_label: Rc<dyn Fn(i32) -> Option<SharedString>> = Rc::new(move |index| {
                let (year, month) = (index.div_euclid(12), index.rem_euclid(12) as u32 + 1);
                (year >= year_low && year <= year_high && allowed(year, month))
                    .then(|| month_names[(month - 1) as usize].clone())
            });
            let year_label: Rc<dyn Fn(i32) -> Option<SharedString>> = Rc::new(move |year| {
                (year >= year_low && year <= year_high).then(|| SharedString::from(year.to_string()))
            });
            // keep both wheels turning while they move
            for (slide, step, edge) in [(&months_slide, &step_months, months_edge), (&years_slide, &step_years, years_edge)] {
                if slide.read(cx).moving() {
                    let (slide, step) = (slide.clone(), step.clone());
                    window.on_next_frame(move |window, cx| advance(slide, step, edge, window, cx));
                    window.request_animation_frame();
                }
            }
            let months_offset = months_slide.read(cx).offset;
            let years_offset = years_slide.read(cx).offset;
            div()
                .relative()
                .h(px(height))
                .flex()
                .justify_center()
                .gap(px(8.0))
                // the band that marks the value, behind both wheels
                .child(
                    div()
                        .absolute()
                        .left_0()
                        .right_0()
                        .top(px(height / 2.0 - ROW / 2.0))
                        .h(px(ROW))
                        .radius(radius::LG)
                        .bg(alpha(Theme::interactive_hover(), 0.9)),
                )
                .child(wheel("month", 150.0, month_index, months_slide.clone(), months_offset, months_edge, month_label, step_months))
                .child(wheel("year", 88.0, current_year, years_slide.clone(), years_offset, years_edge, year_label, step_years))
                .into_any_element()
        } else {
            div().flex().flex_col().gap(px(6.0)).child(weekdays).child(grid).into_any_element()
        };
        div()
            .w(px(width + 24.0))
            .p(px(12.0))
            .flex()
            .flex_col()
            .gap(px(6.0))
            .child(header)
            .child(body)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn leap_year_and_month_lengths() {
        assert_eq!(days_in_month(2024, 2), 29);
        assert_eq!(days_in_month(2023, 2), 28);
        assert_eq!(days_in_month(2000, 2), 29);
        assert_eq!(days_in_month(1900, 2), 28);
        assert_eq!(days_in_month(2024, 4), 30);
        assert_eq!(days_in_month(2024, 12), 31);
    }

    #[test]
    fn weekday_is_monday_based() {
        assert_eq!(weekday_monday(2024, 1, 1), 0);
        assert_eq!(weekday_monday(2024, 1, 7), 6);
        assert_eq!(weekday_monday(1970, 1, 1), 3);
        assert_eq!(weekday_monday(2000, 1, 1), 5);
    }

    #[test]
    fn grid_starts_on_monday_and_has_six_weeks() {
        let grid = month_grid(2024, 2);
        assert_eq!(grid.len(), 42);
        assert_eq!(grid[0].date, CalendarDate::new(2024, 1, 29));
        assert!(grid[0].outside);
        assert_eq!(grid[3].date, CalendarDate::new(2024, 2, 1));
        assert!(!grid[3].outside);
        assert_eq!(grid[41].date, CalendarDate::new(2024, 3, 10));
    }
}
