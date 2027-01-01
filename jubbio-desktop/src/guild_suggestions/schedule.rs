use super::*;
use crate::ui::{Calendar, CalendarDate};
use chrono::{Datelike, Local, Months, NaiveDate, NaiveDateTime, Timelike};

/// The date is committed only on Apply. The picker stays in the dialog's own
/// layer, so its calendar and time controls also work in short windows.
pub(super) struct Picker {
    month: NaiveDate,
    value: NaiveDateTime,
    part: Option<bool>,
}

fn calendar_date(date: NaiveDate) -> CalendarDate {
    CalendarDate::new(date.year(), date.month(), date.day())
}

fn limits() -> (NaiveDateTime, NaiveDateTime) {
    let now = Local::now().naive_local();
    let minute = now.with_second(0).and_then(|n| n.with_nanosecond(0)).unwrap_or(now);
    (
        minute + chrono::Duration::minutes(1),
        minute.checked_add_months(Months::new(12)).unwrap_or(minute),
    )
}

/// A regular Select would defer another draw inside the deferred dialog.
/// Reuse the app's anchored Popover in the dialog's own foreground instead.
#[derive(IntoElement)]
struct EventMenu {
    trigger: &'static str,
    content: AnyElement,
    footer: Option<AnyElement>,
    owner: Entity<HomeView>,
}

/// Keep the time controls reachable even when the month grid has to scroll.
fn menu_layout(above: f32, below: f32, viewport: f32, calendar: bool) -> (bool, f32) {
    let preferred = if calendar { 378. } else { 256. };
    let open_above = below < preferred && above > below;
    let available = (if open_above { above } else { below })
        .max(210.).min((viewport - 20.).max(0.)).min(preferred);
    let footer = if calendar { 62. } else { 0. };
    (open_above, (available - footer).max(0.))
}

#[cfg(test)]
#[test]
fn event_picker_reserves_time_controls_on_short_screens_and_flips_only_when_needed() {
    assert_eq!(menu_layout(520., 420., 1000., true), (false, 316.));
    assert_eq!(menu_layout(252., 202., 530., true), (true, 190.));
    assert_eq!(menu_layout(252., 202., 530., false), (true, 252.));
    assert_eq!(menu_layout(128., 140., 344., true), (false, 148.));
    assert_eq!(menu_layout(12., 8., 80., true), (true, 0.));
}

impl RenderOnce for EventMenu {
    fn render(self, window: &mut gpui::Window, _: &mut gpui::App) -> impl IntoElement {
        let Self { trigger, content, footer, owner } = self;
        let Some(bounds) = crate::ui::anchor::bounds(trigger) else {
            // A restored draft can open directly on the calendar before the
            // trigger's first layout. Wait for its measured bounds.
            window.on_next_frame(move |_, cx| owner.update(cx, |_, cx| cx.notify()));
            return div().absolute().into_any_element();
        };
        let calendar = trigger == "event-date";
        let size = window.viewport_size();
        let width = if calendar { 312. } else { f32::from(bounds.size.width) };
        let width = width.min((f32::from(size.width) - 16.).max(0.));
        let above = f32::from(bounds.top()) - 16.;
        let below = f32::from(size.height - bounds.bottom()) - 16.;
        let (top, scroll_height) = menu_layout(above, below, f32::from(size.height), calendar);
        let (position, corner) = if top {
            (gpui::point(bounds.left(), bounds.top() - px(6.)), gpui::Corner::BottomLeft)
        } else {
            (gpui::point(bounds.left(), bounds.bottom() + px(6.)), gpui::Corner::TopLeft)
        };
        crate::ui::popover(position).anchor(corner).width(px(width)).defer(false)
            .on_dismiss(move |window, cx| {
                if !crate::ui::anchor::bounds(trigger).is_some_and(|b| b.contains(&window.mouse_position())) {
                    owner.update(cx, |this, cx| { this.dismiss_event_menu(cx); });
                }
            })
            .child(div().id("event-menu").w_full().rounded(px(12.)).bg(Theme::surface_raised())
                .flex().flex_col().on_click(|_, _, cx| cx.stop_propagation())
                .child(div().id("event-menu-scroll").debug_selector(|| "event-menu-scroll".into())
                    .w_full().max_h(px(scroll_height)).overflow_y_scroll().child(content))
                .children(footer))
            .into_any_element()
    }
}

impl Picker {
    pub(super) fn new(date: &str) -> Self {
        let (first, last) = limits();
        let value = NaiveDateTime::parse_from_str(date, DATE_FORMAT)
            .unwrap_or(first)
            .clamp(first, last);
        Self {
            month: value.date(),
            value,
            part: None,
        }
    }

    fn change(&mut self, date: NaiveDateTime) {
        let (first, last) = limits();
        self.value = date.clamp(first, last);
        self.month = self.value.date();
        self.part = None;
    }
}

#[cfg(test)]
#[test]
fn schedule_keeps_the_draft_within_local_minute_and_month_limits() {
    let (first, last) = limits();
    let mut picker = Picker::new("invalid");
    assert!((first..=first + chrono::Duration::minutes(1)).contains(&picker.value));
    assert_eq!(picker.value.second(), 0);
    picker.part = Some(true);
    picker.change(last + chrono::Duration::days(3));
    assert!((last..=last + chrono::Duration::minutes(1)).contains(&picker.value));
    assert_eq!(picker.month, picker.value.date());
    assert!(picker.part.is_none());
    let valid = first + chrono::Duration::days(2);
    picker.change(valid);
    assert_eq!(picker.value, valid);
    assert_eq!(Picker::new(&valid.format(DATE_FORMAT).to_string()).value, valid);
}

impl HomeView {
    pub(super) fn event_menu(&self, panel: &Panel, cx: &mut Context<Self>) -> Option<AnyElement> {
        let edit = panel.edit.as_ref()?;
        if panel.saving.is_some() || !edit.room_open && edit.calendar.is_none() {
            return None;
        }
        let agenda = panel.content.data.as_ref().filter(|a| a.can_manage)?;
        let rooms = self.event_rooms(&panel.guild);
        if !rooms.iter().any(|r| r.id == edit.channel)
            || edit.revision.as_ref().is_some_and(|v| agenda.lookup(&panel.guild, v).is_none()) {
            return None;
        }
        let (trigger, content, footer) = if let Some(picker) = &edit.calendar {
            let (days, controls) = self.event_calendar(picker, cx);
            ("event-date", days, Some(controls))
        } else {
            ("event-room", self.event_room_options(&rooms, &edit.channel, cx), None)
        };
        Some(EventMenu { trigger, content, footer, owner: cx.entity() }.into_any_element())
    }

    fn update_schedule(&mut self, update: impl FnOnce(&mut EventEditor), cx: &mut Context<Self>) {
        if let Some(panel) = self
            .guild_suggestions
            .panel
            .as_mut()
            .filter(|p| p.opened && p.saving.is_none() && p.content.data.as_ref().is_some_and(|a| a.can_manage))
        {
            if let Some(edit) = panel.edit.as_mut() {
                update(edit);
                panel.error = None;
                cx.notify();
            }
        }
    }

    pub(super) fn event_schedule(
        &self,
        value: &str,
        picker: Option<&Picker>,
        busy: bool,
        cx: &mut Context<Self>,
    ) -> gpui::Div {
        let label = local_time(value)
            .map(|utc| {
                let local = utc.with_timezone(&Local);
                format!(
                    "{} · {}",
                    crate::dates::date(&local, crate::dates::DateStyle::Medium),
                    local.format("%H:%M")
                )
            })
            .unwrap_or_else(|| value.to_owned());
        div().w_full().child(Self::dialog_field_label(tr("guildEvents.date"))).child(
            div()
                .id("event-date")
                .debug_selector(|| "event-date".into())
                .relative()
                .h(px(44.))
                .w_full()
                .px(px(10.))
                .rounded(px(8.))
                .flex()
                .items_center()
                .gap(px(8.))
                .bg(crate::ui::field_surface::field_background(picker.is_some(), false))
                .children(crate::ui::field_surface::field_rings(picker.is_some(), false))
                .child(crate::ui::anchor::surface_probe("event-date"))
                .child(crate::ui::icon(
                    crate::ui::action_icons::DURATION,
                    20.,
                    Theme::text_muted(),
                ))
                .child(note(label).flex_1().min_w_0().truncate().text_color(Theme::text_primary()))
                .child(crate::ui::icon(
                    if picker.is_some() {
                        "icons/lucide-chevron-up.svg"
                    } else {
                        "icons/lucide-chevron-down.svg"
                    },
                    16.,
                    Theme::text_muted(),
                ))
                .when(busy, |d| d.opacity(0.5))
                .when(!busy, |d| {
                    jubbio_ui::focus::tabbable(d).cursor_pointer()
                        .hover(|s| s.bg(Theme::interactive_hover()))
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.update_schedule(
                                |edit| {
                                    edit.room_open = false;
                                    edit.calendar = edit.calendar.is_none().then(|| Picker::new(&edit.date));
                                },
                                cx,
                            )
                        }))
                }),
        )
    }

    fn event_calendar(&self, picker: &Picker, cx: &mut Context<Self>) -> (AnyElement, AnyElement) {
        let month = picker.month;
        let (first, last) = limits();
        let view = cx.entity();
        let pick = view.clone();
        let calendar = Calendar::new(
            "schedule-calendar",
            month.year(),
            month.month(),
            crate::dates::caption(month.year(), month.month()),
        )
        .weekdays(
            (0..7)
                .map(|i| SharedString::from(crate::dates::weekday_label(i)))
                .collect(),
        )
        .selected(Some(calendar_date(picker.value.date())))
        .today(Some(calendar_date(Local::now().date_naive())))
        .min(Some(calendar_date(first.date())))
        .max(Some(calendar_date(last.date())))
        .cell_size(32.)
        .on_month(move |direction, _, cx| {
            view.update(cx, |this, cx| {
                this.update_schedule(
                    |edit| {
                        let Some(p) = &mut edit.calendar else { return };
                        let next = if *direction < 0 {
                            p.month.checked_sub_months(Months::new(1))
                        } else {
                            p.month.checked_add_months(Months::new(1))
                        };
                        if let Some(next) = next {
                            p.month = next.clamp(first.date(), last.date());
                        }
                    },
                    cx,
                )
            });
        })
        .on_select(move |day, _, cx| {
            pick.update(cx, |this, cx| {
                this.update_schedule(
                    |edit| {
                        let Some(p) = &mut edit.calendar else { return };
                        if let Some(date) = NaiveDate::from_ymd_opt(day.year, day.month, day.day) {
                            p.change(date.and_time(p.value.time()));
                        }
                    },
                    cx,
                )
            });
        });
        let time_part = |hour: bool, cx: &mut Context<Self>| {
            let n = if hour {
                picker.value.hour()
            } else {
                picker.value.minute()
            };
            action(
                if hour { "event-hour" } else { "event-minute" },
                format!("{n:02}"),
                false,
                move |this, cx| {
                    this.update_schedule(
                        |edit| {
                            if let Some(p) = &mut edit.calendar {
                                p.part = (p.part != Some(hour)).then_some(hour);
                            }
                        },
                        cx,
                    )
                },
                cx,
            )
            .variant(ButtonVariant::Outline)
            .flat()
            .icon_right("icons/lucide-chevron-down.svg")
            .into_div()
            .w(px(68.))
            .debug_selector(|| if hour { "event-hour".into() } else { "event-minute".into() })
            .when(picker.part == Some(hour), |d| d.border_color(Theme::accent_primary()).bg(Theme::accent_subtle()))
        };
        let valid = (first..=last).contains(&picker.value)
            && local_time(&picker.value.format(DATE_FORMAT).to_string()).is_some();
        let controls = actions().w_full().justify_center().border_t_1().border_color(Theme::border_subtle()).py(px(12.))
            .child(time_part(true, cx))
            .child(note(":"))
            .child(time_part(false, cx))
            .child(
                crate::guild_admin_tools::guild_action(
                    "event-date-done", tr("common.apply"), crate::ui::action_icons::CHECK,
                    false, !valid, |this, _, _, cx| {
                        this.update_schedule(
                            |edit| {
                                if let Some(p) = edit.calendar.take() {
                                    edit.date = p.value.format(DATE_FORMAT).to_string();
                                }
                            },
                            cx,
                        )
                    },
                    cx,
                ),
            );
        let content = if let Some(hour) = picker.part {
            let mut grid = actions().gap(px(6.)).p(px(10.)).justify_center();
            for n in 0..if hour { 24 } else { 60 } {
                let Some(next) = (if hour {
                    picker.value.with_hour(n)
                } else {
                    picker.value.with_minute(n)
                }) else {
                    continue;
                };
                let in_range = if hour {
                    next.with_minute(59).is_some_and(|v| v >= first) && next.with_minute(0).is_some_and(|v| v <= last)
                } else {
                    (first..=last).contains(&next)
                };
                grid = grid.child(
                    action(
                        format!("event-part-{n}"),
                        format!("{n:02}"),
                        !in_range,
                        move |this, cx| {
                            this.update_schedule(
                                |edit| {
                                    if let Some(p) = &mut edit.calendar {
                                        p.change(next);
                                    }
                                },
                                cx,
                            );
                        },
                        cx,
                    )
                    .variant(ButtonVariant::Ghost).flat().into_div()
                    .debug_selector(|| format!("event-part-{n}"))
                    .when(next == picker.value, |d| d.bg(Theme::accent_subtle()).text_color(Theme::accent_primary_text())),
                );
            }
            div().id("event-time-options").min_h(px(298.)).w_full().child(grid).into_any_element()
        } else {
            div().w_full().flex().justify_center().child(calendar).into_any_element()
        };
        (content, controls.into_any_element())
    }
}
