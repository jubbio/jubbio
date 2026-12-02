use super::*;
use crate::ui::{Calendar, CalendarDate};

impl HomeView {
    pub(super) fn ss_template_calendar(&mut self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let ts = self.server_settings.as_ref()?.template.as_ref()?;
        let (month, at) = ts.calendar?;
        let view = cx.entity();
        let jump = view.clone();
        let pick = view.clone();
        let close = view.clone();
        let calendar = Calendar::new(
            "ss-template-calendar",
            month.year(),
            month.month(),
            crate::dates::caption(month.year(), month.month()),
        )
        .weekdays(
            (0..7)
                .map(|i| SharedString::from(crate::dates::weekday_label(i)))
                .collect(),
        )
        .month_names(
            (1..=12)
                .map(|m| {
                    SharedString::from(crate::dates::label(
                        crate::dates::Ymd {
                            y: month.year(),
                            m,
                            d: 1,
                        },
                        crate::dates::DateStyle::MonthYear,
                    ))
                })
                .collect(),
        )
        .selected(ts.expiry.map(|d| CalendarDate {
            year: d.year(),
            month: d.month(),
            day: d.day(),
        }))
        .on_month(move |delta, _, cx| {
            view.update(cx, |this, cx| {
                if let Some((month, _)) = this
                    .server_settings
                    .as_mut()
                    .and_then(|s| s.template.as_mut())
                    .and_then(|t| t.calendar.as_mut())
                {
                    let next = if *delta < 0 {
                        month.checked_sub_months(chrono::Months::new(1))
                    } else {
                        month.checked_add_months(chrono::Months::new(1))
                    };
                    if let Some(next) = next.filter(|d| (1..=9999).contains(&d.year())) {
                        *month = next;
                        cx.notify();
                    }
                }
            })
        })
        .on_jump(move |target, _, cx| {
            jump.update(cx, |this, cx| {
                if let Some((month, _)) = this
                    .server_settings
                    .as_mut()
                    .and_then(|s| s.template.as_mut())
                    .and_then(|t| t.calendar.as_mut())
                {
                    if let Some(next) = NaiveDate::from_ymd_opt(target.0, target.1, 1) {
                        *month = next;
                        cx.notify();
                    }
                }
            })
        })
        .on_select(move |date, _, cx| {
            pick.update(cx, |this, cx| {
                if let Some(ts) = this
                    .server_settings
                    .as_mut()
                    .and_then(|s| s.template.as_mut())
                    .filter(|t| !t.busy)
                {
                    ts.expiry = NaiveDate::from_ymd_opt(date.year, date.month, date.day);
                    ts.calendar = None;
                    cx.notify();
                }
            })
        });
        Some(
            crate::ui::popover(at)
                .width(px(300.0))
                .on_dismiss(move |_, cx| {
                    close.update(cx, |this, cx| {
                        this.ss_template_close_overlay(cx);
                    })
                })
                .child(calendar)
                .into_any_element(),
        )
    }
}
