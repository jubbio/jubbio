//! Localized dates and the Monday-first birth-date calendar.

#[derive(Clone, Copy)]
pub enum DateStyle {
    Long,
    LongWithWeekday,
    /// `d MMM yyyy` — the bans table's date cell (React `year: 'numeric', month: 'short', day: 'numeric'`).
    Medium,
    Short,
    DayMonth,
    MonthYear,
    /// `MMM` — the abbreviated month name alone.
    MonthShort,
    WeekdayShort,
}

#[cfg(windows)]
fn windows_date(value: Ymd, style: DateStyle) -> Option<String> {
    use windows_sys::Win32::{
        Foundation::SYSTEMTIME,
        Globalization::{GetDateFormatEx, DATE_LONGDATE, DATE_SHORTDATE},
    };
    let locale = match crate::i18n::language() {
        "az" => "az-Latn-AZ",
        "uz" => "uz-Latn-UZ",
        "pt" => "pt-BR",
        "ar" => "ar-EG",
        language => language,
    };
    let locale: Vec<u16> = locale.encode_utf16().chain(std::iter::once(0)).collect();
    let pattern = match style {
        DateStyle::Long if crate::i18n::language() == "en" => Some("MMMM d, yyyy"),
        DateStyle::Long => Some("d MMMM yyyy"),
        DateStyle::Medium => Some("d MMM yyyy"),
        DateStyle::LongWithWeekday | DateStyle::Short => None,
        DateStyle::DayMonth => Some("d MMM"),
        DateStyle::MonthYear => Some("MMMM yyyy"),
        DateStyle::MonthShort => Some("MMM"),
        DateStyle::WeekdayShort => Some("ddd"),
    };
    let pattern: Vec<u16> = pattern
        .unwrap_or_default()
        .encode_utf16()
        .chain(std::iter::once(0))
        .collect();
    let flags = match style {
        DateStyle::LongWithWeekday => DATE_LONGDATE,
        DateStyle::Short => DATE_SHORTDATE,
        _ => 0,
    };
    let date = SYSTEMTIME {
        wYear: value.y.try_into().ok()?,
        wMonth: value.m.try_into().ok()?,
        wDay: value.d.try_into().ok()?,
        ..Default::default()
    };
    let mut result = [0u16; 128];
    // Both strings are null terminated and the output buffer length is in UTF-16 units.
    let length = unsafe {
        GetDateFormatEx(
            locale.as_ptr(),
            flags,
            &date,
            if flags == 0 { pattern.as_ptr() } else { std::ptr::null() },
            result.as_mut_ptr(),
            result.len() as i32,
            std::ptr::null(),
        )
    };
    (length > 1).then(|| String::from_utf16_lossy(&result[..length as usize - 1]))
}

pub fn label(value: Ymd, style: DateStyle) -> String {
    #[cfg(windows)]
    if let Some(result) = windows_date(value, style) {
        return result;
    }
    let Some(date) = chrono::NaiveDate::from_ymd_opt(value.y, value.m, value.d) else {
        return String::new();
    };
    #[cfg(not(windows))]
    {
        let pattern = match style {
            DateStyle::Long if crate::i18n::language() == "en" => "%B %d, %Y",
            DateStyle::Long => "%d %B %Y",
            DateStyle::Medium => "%d %b %Y",
            DateStyle::LongWithWeekday => "%A, %d %B %Y",
            DateStyle::Short => "%x",
            DateStyle::DayMonth => "%d %b",
            DateStyle::MonthYear => "%B %Y",
            DateStyle::MonthShort => "%b",
            DateStyle::WeekdayShort => "%a",
        };
        return date
            .format_localized(pattern, locale_for(crate::i18n::language()))
            .to_string();
    }
    #[cfg(windows)]
    {
        let pattern = match style {
            DateStyle::Long => "%d %B %Y",
            DateStyle::Medium => "%d %b %Y",
            DateStyle::LongWithWeekday => "%A, %d %B %Y",
            DateStyle::Short => "%Y-%m-%d",
            DateStyle::DayMonth => "%d %b",
            DateStyle::MonthYear => "%B %Y",
            DateStyle::MonthShort => "%b",
            DateStyle::WeekdayShort => "%a",
        };
        date.format(pattern).to_string()
    }
}

/// Month and weekday names are not in the UI catalogs; chrono's built-in locale tables format them.
#[cfg_attr(windows, allow(dead_code))]
pub(crate) fn locale_for(language: &str) -> chrono::Locale {
    use chrono::Locale;
    match language {
        "tr" => Locale::tr_TR,
        "az" => Locale::az_AZ,
        "uz" => Locale::uz_UZ,
        "es" => Locale::es_ES,
        "ru" => Locale::ru_RU,
        "de" => Locale::de_DE,
        "nl" => Locale::nl_NL,
        "el" => Locale::el_GR,
        "pl" => Locale::pl_PL,
        "fr" => Locale::fr_FR,
        "pt" => Locale::pt_BR,
        "uk" => Locale::uk_UA,
        "ar" => Locale::ar_EG,
        _ => Locale::en_US,
    }
}

pub fn weekday_label(monday_index: u32) -> String {
    // 2024-01-01 was a Monday.
    label(
        Ymd {
            y: 2024,
            m: 1,
            d: monday_index + 1,
        },
        DateStyle::WeekdayShort,
    )
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct Ymd {
    pub y: i32,
    pub m: u32, // 1..=12
    pub d: u32, // 1..=31
}

/// Shared server-settings timestamps, using the selected app language and local timezone.
pub(crate) fn timestamp(value: &str) -> String {
    use chrono::{Datelike, Timelike};
    let Ok(date) = chrono::DateTime::parse_from_rfc3339(value) else {
        return value.to_owned();
    };
    let date = date.with_timezone(&chrono::Local);
    format!(
        "{} {:02}:{:02}",
        label(
            Ymd {
                y: date.year(),
                m: date.month(),
                d: date.day()
            },
            DateStyle::Short
        ),
        date.hour(),
        date.minute()
    )
}

pub fn days_in_month(y: i32, m: u32) -> u32 {
    match m {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        _ => {
            if (y % 4 == 0 && y % 100 != 0) || y % 400 == 0 {
                29
            } else {
                28
            }
        }
    }
}

/// Today's date (local time, from the OS clock).
pub fn today() -> Ymd {
    ymd_of(&chrono::Local::now())
}

/// The registration service evaluates the birthday on the UTC calendar.
pub fn max_birth_date() -> Ymd {
    let t = ymd_of(&chrono::Utc::now());
    let y = t.y - 15;
    let d = t.d.min(days_in_month(y, t.m));
    Ymd { y, m: t.m, d }
}

pub fn min_birth_date() -> Ymd {
    Ymd { y: 1900, m: 1, d: 1 }
}

/// `date.toLocaleDateString(tr, { year, month: long, day })` → "5 Kasım 2000"
pub fn long_label(v: Ymd) -> String {
    label(v, DateStyle::Long)
}

/// `YYYY-MM-DD` for the API (`format(date, 'yyyy-MM-dd')`).
pub fn iso(v: Ymd) -> String {
    format!("{:04}-{:02}-{:02}", v.y, v.m, v.d)
}

/// Age-gate messages from the register page.
pub fn birth_error(v: Ymd) -> Option<String> {
    if v > max_birth_date() {
        Some(crate::i18n::tr("auth.ageRestriction").into())
    } else if v < min_birth_date() {
        Some(crate::i18n::tr("auth.invalidBirthDate").into())
    } else {
        None
    }
}

pub fn caption(view_y: i32, view_m: u32) -> String {
    label(
        Ymd {
            y: view_y,
            m: view_m,
            d: 1,
        },
        DateStyle::MonthYear,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn locale_tables_name_months_in_every_ui_language() {
        let date = chrono::NaiveDate::from_ymd_opt(2000, 11, 5).unwrap();
        let month = |language| date.format_localized("%B", locale_for(language)).to_string();
        assert_eq!(month("tr"), "Kasım");
        assert_eq!(month("en"), "November");
        assert_eq!(month("de"), "November");
        assert_eq!(month("fr"), "novembre");
        // An unknown language must not panic or fall back to a numeric month.
        assert_eq!(month("xx"), "November");
    }
}

fn ymd_of<T: chrono::TimeZone>(date: &chrono::DateTime<T>) -> Ymd {
    use chrono::Datelike;
    Ymd { y: date.year(), m: date.month(), d: date.day() }
}

/// The date in the interface language and the user's locale pattern (`DateStyle::Short` is the OS short date).
pub fn date(date: &chrono::DateTime<chrono::Local>, style: DateStyle) -> String {
    label(ymd_of(date), style)
}

/// "HH:MM" of the local time.
pub fn time(date: &chrono::DateTime<chrono::Local>) -> String {
    use chrono::Timelike;
    format!("{:02}:{:02}", date.hour(), date.minute())
}

/// The localized date followed by "HH:MM".
pub fn date_time(value: &chrono::DateTime<chrono::Local>, style: DateStyle) -> String {
    format!("{} {}", date(value, style), time(value))
}

/// The localized short date followed by "HH:MM:SS".
pub fn date_time_seconds(value: &chrono::DateTime<chrono::Local>) -> String {
    use chrono::Timelike;
    format!("{} {:02}:{:02}:{:02}", date(value, DateStyle::Short), value.hour(), value.minute(), value.second())
}

/// React `formatRelativeTime` (utils/dateUtils.ts): "Yeni", "1 dakika", "N saat", "N gün", "N hafta" (under five),
/// then "N ay". It never falls back to an absolute date, and every word comes from the locale files (`common.*`),
/// so it follows the interface language.
pub fn relative_time(iso: &str) -> String {
    match chrono::DateTime::parse_from_rfc3339(iso) {
        Ok(then) => relative_seconds((chrono::Utc::now() - then.with_timezone(&chrono::Utc)).num_seconds()),
        Err(_) => crate::i18n::tr("common.new").to_owned(),
    }
}

/// `relative_time` of a timestamp in milliseconds since the epoch.
pub fn relative_time_ms(created: i64) -> String {
    relative_seconds((chrono::Utc::now().timestamp_millis() - created).div_euclid(1000))
}

fn relative_seconds(seconds: i64) -> String {
    use crate::i18n::{format, tr};
    if seconds < 60 {
        return tr("common.new").to_owned();
    }
    let (minutes, hours, days) = (seconds / 60, seconds / 3600, seconds / 86_400);
    let (weeks, months) = (days / 7, days / 30);
    let count = |key: &str, n: i64| format(key, &[("count", &n.to_string())]);
    if minutes == 1 {
        tr("common.oneMinute").to_owned()
    } else if minutes < 60 {
        count("common.minutes", minutes)
    } else if hours == 1 {
        tr("common.oneHour").to_owned()
    } else if hours < 24 {
        count("common.hours", hours)
    } else if days == 1 {
        tr("common.oneDay").to_owned()
    } else if days < 7 {
        count("common.days", days)
    } else if weeks == 1 {
        tr("common.oneWeek").to_owned()
    } else if weeks < 5 {
        count("common.weeks", weeks)
    } else if months == 1 {
        tr("common.oneMonth").to_owned()
    } else {
        count("common.months", months)
    }
}

/// The AM / PM marker of the interface language ("AM", "ÖÖ", "上午"...).
pub fn meridiem(pm: bool) -> String {
    let hour = if pm { 13 } else { 1 };
    use chrono::TimeZone;
    chrono::Utc
        .with_ymd_and_hms(2024, 1, 1, hour, 0, 0)
        .single()
        .map(|time| time.format_localized("%p", locale_for(crate::i18n::language())).to_string())
        .unwrap_or_default()
}

/// Chat timestamp markup uses the same seven styles as the web renderer.
pub(crate) fn chat_timestamp(value: &chrono::DateTime<chrono::Local>, style: &str) -> String {
    match style {
        "t" => time(value),
        "T" => value.format("%H:%M:%S").to_string(),
        "d" => date(value, DateStyle::Short),
        "D" => date(value, DateStyle::Long),
        "F" => date_time(value, DateStyle::LongWithWeekday),
        "R" => relative_timestamp(value.timestamp() - chrono::Utc::now().timestamp()),
        _ => date_time(value, DateStyle::Long),
    }
}

fn relative_timestamp(delta: i64) -> String {
    let seconds = delta.unsigned_abs().max(1);
    let (unit, divisor) = [("year", 31536000), ("month", 2592000), ("day", 86400),
        ("hour", 3600), ("minute", 60)].into_iter().find(|(_, n)| seconds >= *n).unwrap_or(("second", 1));
    let direction = if delta > 0 { "future" } else { "past" };
    crate::i18n::format(&format!("chatTimestamp.{direction}.{unit}"), &[("count", &(seconds / divisor).to_string())])
}

#[test]
fn chat_timestamp_styles_and_relative_directions() {
    let date = chrono::DateTime::from_timestamp(1700000000, 0).unwrap().with_timezone(&chrono::Local);
    let labels: std::collections::HashSet<_> = ["t", "T", "d", "D", "f", "F", "R"]
        .map(|style| chat_timestamp(&date, style)).into_iter().collect();
    assert_eq!(labels.len(), 7);
    assert_eq!(chat_timestamp(&date, "t"), time(&date));
    assert_eq!(chat_timestamp(&date, "D"), self::date(&date, DateStyle::Long));
    assert_ne!(relative_timestamp(7200), relative_timestamp(-7200));
    assert!(relative_timestamp(7200).contains('2'));
    assert!(!relative_timestamp(7200).contains("chatTimestamp"));
}
