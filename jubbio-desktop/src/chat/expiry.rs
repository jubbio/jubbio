use crate::{dates::{self, DateStyle, Ymd}, home::HomeView, i18n::{format, tr}, input::{Edited, TextInput}, theme::{alpha, Theme}, ui::{Btn, Dialog, MenuEntry}};
use chrono::{Datelike, Local, NaiveDate, NaiveDateTime, TimeZone, Utc};
use gpui::{div, prelude::*, px, AnyElement, Context, Entity, SharedString, Window};

const OPTIONS: [i64; 6] = [0, 60, 300, 3600, 86400, 604800];
type Scope = (Option<String>, String);

#[derive(Default)]
pub(super) struct State {
    selection: Option<(Scope, Option<i64>, Option<String>)>,
    dialog: Option<CustomExpiry>,
    clock: Option<(Scope, gpui::Task<()>)>,
}

struct CustomExpiry {
    scope: Scope,
    input: Entity<TextInput>,
    month: NaiveDate,
    /// The date-time popover (the message scheduler's picker) is open.
    picker: bool,
    scroll: gpui::ScrollHandle,
}

fn local_input(value: NaiveDateTime) -> String {
    value.format("%Y-%m-%dT%H:%M").to_string()
}

fn parse_local(value: &str) -> Option<chrono::DateTime<Local>> {
    let date = NaiveDateTime::parse_from_str(value, "%Y-%m-%dT%H:%M").ok()?;
    Local.from_local_datetime(&date).earliest()
}

fn date_time(time: chrono::DateTime<Local>) -> String {
    let day = dates::label(Ymd { y: time.year(), m: time.month(), d: time.day() }, DateStyle::Long);
    format!("{day} {}", time.format("%H:%M"))
}

pub(super) fn message_expired(message: &crate::app_api::Message) -> bool {
    message.expires_at.as_deref().and_then(|at| chrono::DateTime::parse_from_rfc3339(at).ok())
        .is_some_and(|at| at <= Utc::now())
}

fn has_running_timer(message: &crate::app_api::Message, now: chrono::DateTime<Utc>) -> bool {
    let future = |at: &str| chrono::DateTime::parse_from_rfc3339(at).is_ok_and(|at| at > now);
    // Relative timestamp chips need a repaint even in an idle conversation.
    (message.content.contains("<t:") && message.content.contains(":R>"))
        || message.expires_at.as_deref().is_some_and(future) || message.poll.as_ref().is_some_and(|poll| {
        poll["is_finalized"] != true && poll["expires_at"].as_str().is_some_and(future)
    })
}

pub(super) fn expiry_tooltip(expires_at: &str) -> Option<String> {
    let time = chrono::DateTime::parse_from_rfc3339(expires_at).ok()?.with_timezone(&Local);
    Some(format("messageExpiry.until", &[("time", &date_time(time))]))
}

impl HomeView {
    pub(crate) fn composer_expiry(&self) -> (Option<i64>, Option<String>) {
        self.message_ui.expiry.selection.as_ref()
            .filter(|(scope, _, _)| self.open_scope().as_ref() == Some(scope))
            .map_or((None, None), |(_, seconds, at)| (*seconds, at.clone()))
    }

    pub(crate) fn clear_composer_expiry(&mut self) {
        self.message_ui.expiry.selection = None;
        self.message_ui.expiry.dialog = None;
    }

    pub(super) fn restore_composer_expiry(&mut self, scope: Scope, (seconds, at): (Option<i64>, Option<String>)) {
        self.message_ui.expiry.selection = (seconds.is_some() || at.is_some()).then_some((scope, seconds, at));
    }


    pub(super) fn update_expiry_clock(&mut self, cx: &mut Context<Self>) {
        let Some(scope) = self.open_scope() else { return };
        if self.message_ui.expiry.clock.as_ref().is_some_and(|(current, _)| current == &scope) { return; }
        self.message_ui.expiry.clock = None;
        let now = Utc::now();
        let has_timer = self.open_rows().is_some_and(|rows| rows.iter().any(|row| has_running_timer(row, now)));
        if !has_timer { return; }
        let active = scope.clone();
        let generation = self.realtime.generation;
        let timer = cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(std::time::Duration::from_secs(1)).await;
                let keep_ticking = this.update(cx, |this, cx| this.in_pane(Some(&active.1), |this| {
                    if this.realtime.generation != generation || this.open_scope().as_ref() != Some(&active) {
                        this.message_ui.expiry.clock = None;
                        return false;
                    }
                    let now = Utc::now();
                    let has_timer = this.open_rows().is_some_and(|rows| rows.iter().any(|row| has_running_timer(row, now)));
                    if !has_timer { this.message_ui.expiry.clock = None; }
                    cx.notify();
                    has_timer
                })).unwrap_or(false);
                if !keep_ticking { break; }
            }
        });
        self.message_ui.expiry.clock = Some((scope, timer));
    }

    pub(super) fn composer_expiry_label(&self) -> (bool, String) {
        let (seconds, at) = self.composer_expiry();
        if let Some(at) = at.and_then(|value| chrono::DateTime::parse_from_rfc3339(&value).ok()) {
            return (true, date_time(at.with_timezone(&Local)));
        }
        let value = seconds.unwrap_or(0);
        (value > 0, format(&format!("messageExpiry.options.{value}"), &[]))
    }

    pub(super) fn show_expiry_menu(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.editing.is_some() || self.composer_is_restricted() { return; }
        let (seconds, at) = self.composer_expiry();
        // React `MessageExpiryMenu`: a muted title (`px-2 py-1.5 text-xs`), items with a leading check slot, and a
        // `max-w-52 px-2 pt-2 pb-1 text-[11px] leading-relaxed` note.
        let note = tr("messageExpiry.nextMessage");
        // The menu panel's height is fixed from entry heights, so the note's line count must match
        // the real render: measure it (a char estimate either leaves a blank line or clips).
        let lines = note_lines(&note, 11.0, 192.0, window);
        let mut entries = vec![MenuEntry::item("", tr("messageExpiry.title")).note(12.0, 16.0, 6.0, 6.0, 1)];
        for value in OPTIONS {
            entries.push(MenuEntry::item(format!("expiry:{value}"), format(&format!("messageExpiry.options.{value}"), &[]))
                .selected(at.is_none() && seconds.unwrap_or(0) == value));
        }
        entries.push(MenuEntry::item("expiry:custom", tr("messageExpiry.custom")).selected(at.is_some()));
        entries.push(MenuEntry::item("", note).note(11.0, 17.875, 8.0, 4.0, lines));
        self.show_menu(crate::menus::Owner::ComposerExpiry, entries, Vec::new(), window.mouse_position(), window, cx);
    }

    pub(super) fn pick_composer_expiry(&mut self, value: &str, cx: &mut Context<Self>) {
        let Some(scope) = self.open_scope() else { return };
        if self.editing.is_some() || self.composer_is_restricted() { return; }
        if value == "custom" {
            let now = Local::now();
            let deadline = self.composer_expiry().1
                .and_then(|value| chrono::DateTime::parse_from_rfc3339(&value).ok())
                .map(|date| date.with_timezone(&Local))
                .unwrap_or(now + chrono::Duration::hours(1));
            let input = cx.new(|cx| {
                let mut input = TextInput::new("YYYY-MM-DDTHH:MM", false, cx);
                input.set_text(&local_input(deadline.naive_local()), cx);
                input
            });
            cx.subscribe(&input, |this, input, _: &Edited, cx| {
                if let Some(date) = parse_local(input.read(cx).text()) {
                    if let Some(dialog) = &mut this.message_ui.expiry.dialog {
                        dialog.month = date.date_naive().with_day(1).unwrap_or(date.date_naive());
                    }
                }
                cx.notify();
            }).detach();
            let date = deadline.date_naive();
            self.message_ui.expiry.dialog = Some(CustomExpiry { scope, input, month: date.with_day(1).unwrap_or(date), picker: false, scroll: gpui::ScrollHandle::new() });
        } else if let Ok(seconds) = value.parse::<i64>() {
            if OPTIONS.contains(&seconds) {
                self.message_ui.expiry.selection = (seconds > 0).then_some((scope, Some(seconds), None));
            }
        }
        cx.notify();
    }

    pub(super) fn dismiss_expiry(&mut self, cx: &mut Context<Self>) -> bool {
        let dismissed = self.message_ui.expiry.dialog.take().is_some();
        if dismissed { cx.notify(); }
        dismissed
    }

    fn apply_expiry(&mut self, cx: &mut Context<Self>) {
        let Some(dialog) = &self.message_ui.expiry.dialog else { return };
        if self.open_scope().as_ref() != Some(&dialog.scope) || self.editing.is_some() { return; }
        let Some(at) = parse_local(dialog.input.read(cx).text()).filter(valid_deadline) else { return };
        self.message_ui.expiry.selection = Some((dialog.scope.clone(), None, Some(at.with_timezone(&Utc).to_rfc3339())));
        self.dismiss_expiry(cx);
    }

    fn toggle_expiry_picker(&mut self, cx: &mut Context<Self>) {
        let Some(dialog) = &mut self.message_ui.expiry.dialog else { return };
        if !dialog.picker {
            let day = parse_local(dialog.input.read(cx).text()).map_or_else(|| Local::now().date_naive(), |date| date.date_naive());
            dialog.month = day.with_day(1).unwrap_or(day);
        }
        dialog.picker = !dialog.picker;
        cx.notify();
    }

    pub(super) fn expiry_layer(&self, window: &Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        let dialog = self.message_ui.expiry.dialog.as_ref()?;
        if self.open_scope().as_ref() != Some(&dialog.scope) { return None; }
        let date = parse_local(dialog.input.read(cx).text());
        let now = Local::now();
        let open = dialog.picker;
        // The message scheduler's send-time field: a calendar icon and the date written out, which opens the
        // shared calendar + hour / minute popover.
        let shown = date.as_ref().map(|date| date_time(*date));
        let toggle = cx.entity();
        let trigger = jubbio_ui::Input::new("expiry-date-field")
            .icon("icons/solar-calendar-bold-duotone.svg")
            .focused(open)
            .on_press(move |_, _, cx| toggle.update(cx, |this, cx| this.toggle_expiry_picker(cx)))
            .child(div().flex_1().min_w_0().truncate().text_size(px(14.0))
                .text_color(if shown.is_some() { Theme::text_primary() } else { Theme::text_muted() })
                .cursor_pointer()
                .child(shown.unwrap_or_else(|| tr("messageExpiry.dateLabel").to_string())));
        // the probe sits outside the Input so the popover anchors to the field, not to its centred text row
        let trigger = div().relative().w_full().child(trigger).child(crate::ui::anchor::surface_probe("expiry-date-field"));
        let mut field = div().flex().flex_col().gap(px(8.0))
            .child(note(tr("messageExpiry.dateLabel"), 12.0, 16.0, Theme::text_secondary()))
            .child(trigger);
        if open {
            let input = dialog.input.clone();
            let write_input = input.clone();
            field = field.child(self.datetime_picker_popover(crate::dashboard::editor::PickerSpec {
                field: "expiry-date-field",
                month: dialog.month,
                selected: date.as_ref().map(|date| date.naive_local()),
                max: NaiveDate::from_ymd_opt(9999, 12, 31).unwrap_or(now.date_naive()),
                scroll: Some(dialog.scroll.clone()),
                set_month: std::rc::Rc::new(|this, month, _| {
                    if let Some(dialog) = &mut this.message_ui.expiry.dialog { dialog.month = month; }
                }),
                write: std::rc::Rc::new(move |_, change, cx| {
                    let current = parse_local(write_input.read(cx).text())
                        .map_or_else(|| (Local::now() + chrono::Duration::hours(1)).naive_local(), |date| date.naive_local());
                    let value = local_input(change(current));
                    write_input.update(cx, |input, cx| input.set_text(&value, cx));
                    cx.notify();
                }),
                close: std::rc::Rc::new(|this, _| {
                    if let Some(dialog) = &mut this.message_ui.expiry.dialog { dialog.picker = false; }
                }),
            }, window, cx));
        }
        let dismiss = cx.entity();
        Some(Dialog::new("expiry-dialog").plain().max_width(384.0)
            .on_dismiss(move |_, cx| dismiss.update(cx, |this, cx| { this.dismiss_expiry(cx); }))
            .child(div().flex().flex_col()
                // `DialogHeader px-5 pt-5 pb-4 pr-12` + `DialogTitle text-lg leading-none font-semibold`
                .child(div().px(px(20.0)).pt(px(20.0)).pb(px(16.0)).pr(px(48.0))
                    .child(jubbio_ui::dialog::dialog_title(tr("messageExpiry.custom"), 18.0)))
                // `space-y-3 px-5 pb-5`
                .child(div().flex().flex_col().gap(px(12.0)).px(px(20.0)).pb(px(20.0))
                    .child(field)
                    .child(note(format("messageExpiry.timezone", &[("zone", &now.format("%:z").to_string())]), 11.0, 16.5, Theme::text_muted()))
                    .child(note(tr("messageExpiry.range"), 12.0, 16.0, Theme::text_muted())))
                // `DialogFooter border-t border-border-subtle bg-surface-base/50 px-5 py-4`
                .child(div().flex().px(px(20.0)).py(px(16.0)).border_t_1().border_color(Theme::border_subtle())
                    .bg(alpha(Theme::surface_base(), 0.5))
                    .child(Btn::new("expiry-apply", tr("messageExpiry.apply"))
                        .disabled(!date.as_ref().is_some_and(valid_deadline))
                        .on_click(cx.listener(|this, _, _, cx| this.apply_expiry(cx))))))
            .into_any_element())
    }
}

/// Wrapped line count of `text`, shaped in Inter at `size` and greedily wrapped to `width` —
/// matching how the menu's note row renders.
fn note_lines(text: &str, size: f32, width: f32, window: &Window) -> u32 {
    let shape = |word: &str| {
        let shared: SharedString = word.to_owned().into();
        let run = gpui::TextRun {
            len: shared.len(),
            font: crate::theme::inter(gpui::FontWeight::NORMAL),
            color: gpui::black().into(),
            background_color: None,
            underline: None,
            strikethrough: None,
        };
        f32::from(window.text_system().shape_line(shared, px(size), &[run], None).width)
    };
    let space = shape(" ");
    let (mut lines, mut used) = (1u32, 0.0f32);
    for word in text.split_whitespace() {
        let word = shape(word);
        let next = if used > 0.0 { used + space + word } else { word };
        if next > width && used > 0.0 {
            lines += 1;
            used = word;
        } else {
            used = next;
        }
    }
    lines
}

/// A line of body text in the app font (a bare `div` would fall back to the system font).
fn note(text: impl Into<SharedString>, size: f32, line: f32, color: gpui::Rgba) -> gpui::Div {
    div().text_size(px(size)).line_height(px(line)).font(crate::theme::inter(gpui::FontWeight::NORMAL))
        .text_color(color).child(text.into())
}

fn valid_deadline(date: &chrono::DateTime<Local>) -> bool {
    date.with_timezone(&Utc).year() <= 9999 && *date >= Local::now() + chrono::Duration::minutes(1)
}
