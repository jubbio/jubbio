use super::*;
use crate::ui::{Btn, Calendar, CalendarDate, Dialog, Field, Select};
use chrono::{Datelike, Timelike};
use chrono::TimeZone;

pub(super) struct Editor {
    pub scheduled: bool,
    pub id: Option<String>,
    pub request: String,
    pub source: Option<String>,
    pub channel: String,
    pub text: Entity<TextInput>,
    pub date: Entity<TextInput>,
    pub busy: bool,
    pub from_composer: Option<((Option<String>, String), String)>,
    pub error: Option<String>,
    /// The date picker is open and shows this month (first day).
    pub picker: Option<chrono::NaiveDate>,
    /// The destination / channel dropdowns are open (hand-rolled like the server-profile select).
    pub picker_scroll: ScrollHandle,
}
type PickerWrite = std::rc::Rc<dyn Fn(&mut HomeView, Box<dyn FnOnce(chrono::NaiveDateTime) -> chrono::NaiveDateTime>, &mut Context<HomeView>)>;

/// What `datetime_picker_popover` needs: the anchor field, the shown month / value, the latest
/// selectable day and how a change reaches whoever owns the state.
pub(crate) struct PickerSpec {
    /// Anchor id of the trigger field (the popover opens next to it).
    pub field: &'static str,
    pub month: chrono::NaiveDate,
    pub selected: Option<chrono::NaiveDateTime>,
    pub max: chrono::NaiveDate,
    pub scroll: Option<ScrollHandle>,
    pub set_month: std::rc::Rc<dyn Fn(&mut HomeView, chrono::NaiveDate, &mut Context<HomeView>)>,
    pub write: PickerWrite,
    pub close: std::rc::Rc<dyn Fn(&mut HomeView, &mut Context<HomeView>)>,
}

/// A row of the schedule dropdowns: a text channel of the chosen server or a DM.
struct Destination {
    id: String,
    name: String,
    /// The "Kanal / Direkt mesaj" hint line, like the server-profile select's description.
    hint: SharedString,
    /// Picture url (channel avatar, participant or group icon), if any.
    avatar: Option<String>,
    kind: DestinationKind,
}

enum DestinationKind {
    /// A guild channel: the type icon (`#`, announcement…) as the fallback tile.
    Channel(&'static str),
    /// A 1:1 DM: a round person avatar.
    Direct,
    /// A group DM: a square avatar, else the group icon tile.
    Group,
}

pub(super) fn new_id() -> String {
    let mut b = rand::random::<[u8; 16]>();
    b[6] = (b[6] & 15) | 64;
    b[8] = (b[8] & 63) | 128;
    format!(
        "{:02x}{:02x}{:02x}{:02x}-{:02x}{:02x}-{:02x}{:02x}-{:02x}{:02x}-{:02x}{:02x}{:02x}{:02x}{:02x}{:02x}",
        b[0], b[1], b[2], b[3], b[4], b[5], b[6], b[7], b[8], b[9], b[10], b[11], b[12], b[13], b[14], b[15]
    )
}
fn date_value(text: &str) -> Option<chrono::DateTime<chrono::Utc>> {
    let date = chrono::NaiveDateTime::parse_from_str(text, "%Y-%m-%dT%H:%M").ok()?;
    chrono::Local
        .from_local_datetime(&date)
        .single()
        .map(|date| date.with_timezone(&chrono::Utc))
}
impl HomeView {
    pub(super) fn dashboard_edit_todo(&mut self, id: &str, cx: &mut Context<Self>) {
        let Some(todo) = self.home_dash.as_ref().and_then(|s| {
            if let Fetch::Ready(data) = &s.settings {
                data.todos.iter().find(|todo| todo.id == id).cloned()
            } else {
                None
            }
        }) else {
            return;
        };
        let text = cx.new(|cx| {
            let mut input = TextInput::new(crate::i18n::tr("dashboard.todoTitle"), false, cx).with_max_len(280);
            input.set_text(&todo.title, cx);
            input
        });
        let date = cx.new(|cx| {
            let mut input = TextInput::new("YYYY-MM-DD", false, cx);
            input.set_text(todo.due.as_deref().unwrap_or(""), cx);
            input
        });
        if let Some(state) = self.home_dash.as_mut() {
            state.editor = Some(Editor {
                scheduled: false,
                id: Some(todo.id),
                request: new_id(),
                source: None,
                channel: String::new(),
                text,
                date,
                busy: false,
                from_composer: None,
                error: None,
                picker: None,
                picker_scroll: ScrollHandle::new(),
            });
        }
        cx.notify();
    }
    pub(super) fn dashboard_schedule(&mut self, job: Option<ScheduledMessage>, cx: &mut Context<Self>) {
        let text = cx.new(|cx| {
            let mut input = TextInput::new(crate::i18n::tr("dashboard.writeMessage"), false, cx)
                .with_multiline()
                .with_max_len(2000);
            if let Some(job) = &job {
                input.set_text(&job.content, cx);
            }
            input
        });
        let at = job
            .as_ref()
            .and_then(|j| chrono::DateTime::parse_from_rfc3339(&j.scheduled_at).ok())
            .map(|date| date.with_timezone(&chrono::Local))
            .unwrap_or(chrono::Local::now() + chrono::Duration::minutes(15));
        let date = cx.new(|cx| {
            let mut input = TextInput::new("YYYY-MM-DDTHH:MM", false, cx);
            input.set_text(&at.format("%Y-%m-%dT%H:%M").to_string(), cx);
            input
        });
        let channel = job.as_ref().map(|j| j.channel_id.clone()).unwrap_or_default();
        let source = self.data().and_then(|d| {
            d.guilds
                .iter()
                .find(|g| {
                    self.known_channels(&g.id)
                        .is_some_and(|groups| groups.iter().flat_map(|g| &g.channels).any(|c| c.id == channel))
                })
                .map(|g| g.id.clone())
        });
        if let Some(state) = self.home_dash.as_mut() {
            state.editor = Some(Editor {
                scheduled: true,
                id: job.map(|j| j.id),
                request: new_id(),
                source,
                channel,
                text,
                date,
                busy: false,
                from_composer: None,
                error: None,
                picker: None,
                picker_scroll: ScrollHandle::new(),
            });
        }
        cx.notify();
    }

    pub(crate) fn composer_schedule(&mut self, cx: &mut Context<Self>) {
        let Some(scope) = self.open_scope() else { return };
        if self.editing.is_some() || self.composer_is_restricted() || self.has_composer_command(cx) { return; }
        let draft = self.composer.read(cx).text().to_owned();
        self.home_dash.get_or_insert_with(|| DashboardState::new(cx));
        self.dashboard_schedule(None, cx);
        if let Some(editor) = self.home_dash.as_mut().and_then(|state| state.editor.as_mut()) {
            editor.source = scope.0.clone();
            editor.channel = scope.1.clone();
            editor.text.update(cx, |input, cx| input.set_text(&draft, cx));
            editor.from_composer = Some((scope, draft));
        }
        cx.notify();
    }

    pub(crate) fn composer_schedule_layer(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        self.home_dash.as_ref()?.editor.as_ref()?.from_composer.as_ref()?;
        Some(self.dashboard_editor_dialog(window, cx))
    }


    pub(crate) fn dismiss_composer_schedule(&mut self, cx: &mut Context<Self>) -> bool {
        let Some(state) = self.home_dash.as_mut() else { return false };
        let Some(editor) = state.editor.as_ref().filter(|editor| editor.from_composer.is_some()) else { return false };
        if !editor.busy {
            state.editor = None;
            cx.notify();
        }
        true
    }
    pub(crate) fn dashboard_editor_pick(&mut self, action: &str, cx: &mut Context<Self>) {
        if let Some(editor) = self.home_dash.as_mut().and_then(|s| s.editor.as_mut()) {
            if editor.busy {
                return;
            }
            if let Some(source) = action.strip_prefix("source:") {
                editor.source = (!source.is_empty()).then(|| source.to_owned());
                editor.channel.clear();
            }
            if let Some(channel) = action.strip_prefix("channel:") {
                editor.channel = channel.to_owned();
            }
        }
        cx.notify();
    }
    fn dashboard_destinations(&self, source: &Option<String>) -> Vec<Destination> {
        let mut rows = Vec::new();
        if let Some(guild) = source {
            if let Some(groups) = self.known_channels(guild) {
                for row in groups.into_iter().flat_map(|g| g.channels) {
                    if !["text", "announcement"].contains(&row.channel_type.as_str())
                        || !row.effective_permissions.is_some_and(|mask| {
                            crate::permissions::has_all(mask, &[crate::permissions::VIEW_CHANNEL, 1 << 11])
                        })
                    {
                        continue;
                    }
                    let kind = DestinationKind::Channel(crate::server::channel_icon(&row));
                    rows.push(Destination {
                        id: row.id,
                        name: row.name,
                        hint: crate::i18n::tr("dashboard.channel").into(),
                        avatar: row.avatar_url.filter(|url| !url.is_empty()),
                        kind,
                    });
                }
            }
        } else if let Some(data) = self.data() {
            for dm in &data.dms {
                let name = if dm.is_group {
                    dm.name.clone().unwrap_or_else(|| crate::i18n::tr("sidebar.groupChat").into())
                } else {
                    dm.participant
                        .as_ref()
                        .map(|p| {
                            if p.display_name.is_empty() {
                                p.username.clone()
                            } else {
                                p.display_name.clone()
                            }
                        })
                        .unwrap_or_else(|| crate::i18n::tr("nav.friends").into())
                };
                rows.push(Destination {
                    id: dm.channel_id.clone(),
                    name,
                    hint: crate::i18n::tr("dashboard.directMessage").into(),
                    avatar: if dm.is_group {
                        dm.icon.clone().filter(|url| !url.is_empty())
                    } else {
                        dm.participant.as_ref().and_then(|p| p.avatar_url.clone()).filter(|url| !url.is_empty())
                    },
                    kind: if dm.is_group { DestinationKind::Group } else { DestinationKind::Direct },
                });
            }
        }
        rows
    }
    pub(super) fn dashboard_editor_dialog(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        // Cloned out of the editor first: the dropdown row builders below need `&mut self`.
        let (scheduled, busy, source, channel, editor_id, picker, error, text_entity, date_entity, content, date) = {
            let editor = self.home_dash.as_ref().and_then(|s| s.editor.as_ref()).unwrap();
            (
                editor.scheduled,
                editor.busy,
                editor.source.clone(),
                editor.channel.clone(),
                editor.id.clone(),
                editor.picker,
                editor.error.clone(),
                editor.text.clone(),
                editor.date.clone(),
                editor.text.read(cx).text().trim().to_owned(),
                editor.date.read(cx).text().trim().to_owned(),
            )
        };
        let destinations = self.dashboard_destinations(&source);
        let valid_channel = destinations.iter().any(|dest| dest.id == channel);
        let date_valid = if scheduled {
            date_value(&date).is_some_and(|date| {
                let diff = date - chrono::Utc::now();
                diff >= chrono::Duration::minutes(1) && diff <= chrono::Duration::days(90)
            })
        } else {
            date.is_empty()
                || chrono::NaiveDate::parse_from_str(&date, "%Y-%m-%d")
                    .is_ok_and(|d| d.format("%Y-%m-%d").to_string() == date)
        };
        let valid = !content.is_empty() && date_valid && (!scheduled ||
            (valid_channel || !channel.is_empty()) && content.encode_utf16().count() <= 2000);
        let reason = if content.is_empty() {
            "dashboard.writeMessage"
        } else if scheduled && content.encode_utf16().count() > 2000 {
            "chat.upload.tooLong"
        } else if !date_valid {
            "dashboard.timeRange"
        } else {
            "dashboard.chooseChannel"
        };
        let view = cx.entity();
        let mut body = div().flex().flex_col().gap(px(18.0)).p(px(24.0));
        let caption = |text: String| div().text_size(px(12.0)).text_color(Theme::text_secondary()).child(text);
        if scheduled {
            let source_value = source.clone().unwrap_or_else(|| "dm".to_owned());
            let guilds = self
                .data()
                .map(|data| {
                    data.guilds
                        .iter()
                        .map(|guild| (guild.id.clone(), guild.name.clone(), guild.avatar_url.clone()))
                        .collect::<Vec<_>>()
                })
                .unwrap_or_default();
            // the kit's Select: options carry the server picture / channel tile and the Kanal / DM hint
            let mut source_select = crate::ui::Select::new("schedule-source-select", Some(SharedString::from(source_value.clone())))
                .full_width()
                .height(48.0)
                .disabled(busy)
                .option("dm", tr("dashboard.directMessages"))
                .option_visual(crate::ui::SelectLeading::Tile { icon: "icons/solar-chat-round-bold-duotone.svg", size: 32.0 });
            for (id, name, avatar) in &guilds {
                let visual = self.server_leading(avatar.as_deref(), name, cx);
                source_select = source_select.option(id.clone(), name.clone()).option_visual(visual);
            }
            let source_select = source_select.on_change({
                let view = view.clone();
                move |value, _, cx| {
                    let action = if value.as_ref() == "dm" { "source:".to_owned() } else { format!("source:{value}") };
                    view.update(cx, |this, cx| this.dashboard_editor_pick(&action, cx));
                }
            });
            let mut channel_select = crate::ui::Select::new(
                "schedule-channel-select",
                destinations.iter().any(|dest| dest.id == channel).then(|| SharedString::from(channel.clone())),
            )
            .full_width()
            .height(48.0)
            .disabled(busy)
            .placeholder(tr("dashboard.chooseChannel"))
            .empty_text(tr("dashboard.noChannels"));
            for dest in &destinations {
                let visual = self.destination_visual(dest, cx);
                channel_select = channel_select
                    .option(dest.id.clone(), dest.name.clone())
                    .option_visual(visual)
                    .option_hint(dest.hint.clone());
            }
            let channel_select = channel_select.on_change({
                let view = view.clone();
                move |value, _, cx| {
                    let action = format!("channel:{value}");
                    view.update(cx, |this, cx| this.dashboard_editor_pick(&action, cx));
                }
            });
            body = body
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(8.0))
                        .child(caption(tr("dashboard.destination").to_string()))
                        .child(source_select),
                )
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(8.0))
                        .child(caption(tr("dashboard.channel").to_string()))
                        .child(channel_select),
                );
        }
        // the message / title: the shared `Input` (a multi-line editor gets the textarea frame)
        body = body.child(
            Field::new("dashboard-editor-text", &text_entity)
                .label(tr(if scheduled { "dashboard.message" } else { "dashboard.todoTitle" }))
                .label_size(12.0)
                .box_height(if scheduled { 112.0 } else { 48.0 }),
        );
        if scheduled {
            // date and time: a picker, not a typed ISO string
            let parsed = chrono::NaiveDateTime::parse_from_str(&date, "%Y-%m-%dT%H:%M").ok();
            let shown = parsed
                .map(|value| {
                    let day = crate::dates::label(
                        crate::dates::Ymd { y: value.year(), m: value.month(), d: value.day() },
                        crate::dates::DateStyle::Long,
                    );
                    format!("{day} {}", value.format("%H:%M"))
                })
                .unwrap_or_else(|| tr("dashboard.sendAt").to_string());
            let open = picker.is_some();
            let toggle = view.clone();
            let trigger = jubbio_ui::Input::new("schedule-date-field")
                .icon("icons/solar-calendar-bold-duotone.svg")
                .focused(open)
                .disabled(busy)
                .on_press(move |_, _, cx| {
                    toggle.update(cx, |this, cx| this.dashboard_toggle_picker(cx));
                })
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .truncate()
                        .text_size(px(14.0))
                        .text_color(if parsed.is_some() { Theme::text_primary() } else { Theme::text_muted() })
                        .cursor_pointer()
                        .child(shown),
                );
            // the probe must sit outside the Input: inside it, inset_0 measures the centred text
            // row (after the icon), so the picker would anchor ~14px too low, onto the field
            let trigger = div()
                .relative()
                .w_full()
                .child(trigger)
                .child(crate::ui::anchor::surface_probe("schedule-date-field"));
            let mut field = div().flex().flex_col().gap(px(8.0))
                .child(caption(tr("dashboard.sendAt").to_string()))
                .child(trigger);
            if let Some(month) = picker {
                field = field.child(self.dashboard_picker(month, parsed, window, cx));
            }
            body = body.child(field);
        } else {
            body = body.child(
                Field::new("dashboard-editor-date", &date_entity)
                    .label(tr("dashboard.dueDate"))
                    .label_size(12.0)
                    .box_height(48.0),
            );
        }
        if scheduled {
            body = body.child(
                div()
                    .text_size(px(11.0))
                    .text_color(Theme::text_muted())
                    .child(crate::i18n::format("dashboard.timezone", &[("zone", &chrono::Local::now().format("%:z").to_string())])),
            );
        }
        if let Some(error) = &error {
            body = body.child(div().text_size(px(12.0)).text_color(Theme::danger()).child(error.clone()));
        }
        Dialog::new("dashboard-editor")
            .plain()
            .max_width(480.0)
            .on_dismiss(move |_, cx| {
                view.update(cx, |this, cx| {
                    if let Some(s) = this.home_dash.as_mut() {
                        if !s.editor.as_ref().is_some_and(|e| e.busy) {
                            s.editor = None;
                        }
                    }
                    cx.notify();
                })
            })
            .child(
                div()
                    .px(px(24.0))
                    .pt(px(24.0))
                    .text_size(px(18.0))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(Theme::text_primary())
                    .child(tr(if scheduled {
                        if editor_id.is_some() {
                            "dashboard.editMessage"
                        } else {
                            "dashboard.scheduleMessage"
                        }
                    } else {
                        "dashboard.editTodo"
                    })),
            )
            .child(body)
            .child(
                div()
                    .px(px(24.0))
                    .py(px(16.0))
                    .border_t_1()
                    .border_color(Theme::border_subtle())
                    .bg(Theme::surface_base())
                    .flex()
                    .child(
                        div().w_full().child(
                            Btn::new("dashboard-editor-save", tr(if scheduled && editor_id.is_none() { "dashboard.scheduleMessage" } else { "common.save" }))
                                .disabled(!valid || busy)
                                .disabled_reason(tr(reason))
                                .loading(busy)
                                .on_click(cx.listener(|this, _, _, cx| this.dashboard_save_editor(cx))),
                        ),
                    ),
            )
            .into_any_element()
    }
    /// The schedule dropdowns' leading visual: the channel avatar / type-icon tile for channels,
    /// the round participant avatar for DMs and the square group avatar for group DMs.
    /// The picture of a destination for the kit's Select options.
    fn destination_visual(&mut self, dest: &Destination, cx: &mut Context<Self>) -> crate::ui::SelectLeading {
        use crate::ui::SelectLeading;
        if let Some(image) = dest.avatar.as_deref().filter(|url| url.starts_with("http")).and_then(|url| self.images.get(url, 32, cx)) {
            let radius = match dest.kind {
                DestinationKind::Direct => None,
                DestinationKind::Channel(_) => Some(4.0),
                _ => Some(6.0),
            };
            return SelectLeading::Picture { image, radius, size: 32.0 };
        }
        match dest.kind {
            DestinationKind::Channel(icon_path) => SelectLeading::Tile { icon: icon_path, size: 32.0 },
            DestinationKind::Group => SelectLeading::Tile { icon: "icons/solar-users-group-rounded-bold-duotone.svg", size: 32.0 },
            DestinationKind::Direct => SelectLeading::Letter {
                text: SharedString::from(dest.name.chars().next().map(|c| c.to_uppercase().to_string()).unwrap_or_default()),
                radius: None,
                size: 32.0,
                gradient: false,
            },
        }
    }

    pub(super) fn dashboard_toggle_picker(&mut self, cx: &mut Context<Self>) {
        let Some(editor) = self.home_dash.as_mut().and_then(|state| state.editor.as_mut()) else { return };
        if editor.busy { return; }
        if editor.picker.is_some() {
            editor.picker = None;
        } else {
            let value = chrono::NaiveDateTime::parse_from_str(editor.date.read(cx).text(), "%Y-%m-%dT%H:%M")
                .map(|value| value.date())
                .unwrap_or_else(|_| chrono::Local::now().date_naive());
            editor.picker = value.with_day(1);
        }
        cx.notify();
    }

    /// Writes a changed day / hour / minute back to the date field, keeping the rest.
    fn dashboard_picker_write(&mut self, change: impl FnOnce(chrono::NaiveDateTime) -> chrono::NaiveDateTime, cx: &mut Context<Self>) {
        let Some(editor) = self.home_dash.as_ref().and_then(|state| state.editor.as_ref()) else { return };
        let current = chrono::NaiveDateTime::parse_from_str(editor.date.read(cx).text(), "%Y-%m-%dT%H:%M")
            .unwrap_or_else(|_| (chrono::Local::now() + chrono::Duration::minutes(15)).naive_local());
        let text = change(current).format("%Y-%m-%dT%H:%M").to_string();
        editor.date.update(cx, |input, cx| input.set_text(&text, cx));
        cx.notify();
    }

    /// The popover under (or above, when it fits there) the date field: the shared calendar and
    /// hour / minute selects.
    fn dashboard_picker(&self, month: chrono::NaiveDate, selected: Option<chrono::NaiveDateTime>, window: &Window, cx: &mut Context<Self>) -> AnyElement {
        let spec = PickerSpec {
            field: "schedule-date-field",
            month,
            selected,
            max: chrono::Local::now().date_naive() + chrono::Duration::days(90),
            scroll: self.home_dash.as_ref().and_then(|state| state.editor.as_ref()).map(|editor| editor.picker_scroll.clone()),
            set_month: std::rc::Rc::new(|this, month, _| {
                if let Some(editor) = this.home_dash.as_mut().and_then(|state| state.editor.as_mut()) {
                    editor.picker = Some(month);
                }
            }),
            write: std::rc::Rc::new(|this, change, cx| this.dashboard_picker_write(change, cx)),
            close: std::rc::Rc::new(|this, _| {
                if let Some(editor) = this.home_dash.as_mut().and_then(|state| state.editor.as_mut()) {
                    editor.picker = None;
                }
            }),
        };
        self.datetime_picker_popover(spec, window, cx)
    }

    /// The calendar + hour / minute popover shared by the message scheduler and the custom
    /// message-expiry dialog; `spec` says where its state lives.
    pub(crate) fn datetime_picker_popover(&self, spec: PickerSpec, window: &Window, cx: &mut Context<Self>) -> AnyElement {
        let PickerSpec { month, selected, .. } = spec;
        let today = chrono::Local::now().date_naive();
        let last = spec.max;
        let as_calendar = |day: chrono::NaiveDate| CalendarDate::new(day.year(), day.month(), day.day());
        let weekdays = (1..=7)
            .map(|d| SharedString::from(crate::dates::label(crate::dates::Ymd { y: 2024, m: 1, d }, crate::dates::DateStyle::WeekdayShort)))
            .collect();
        let (month_view, pick_view, hour_view, minute_view, dismiss_view, jump_view) =
            (cx.entity(), cx.entity(), cx.entity(), cx.entity(), cx.entity(), cx.entity());
        let (set_jump, set_month, write_pick, write_hour, write_minute, close) = (
            spec.set_month.clone(), spec.set_month.clone(), spec.write.clone(), spec.write.clone(), spec.write.clone(), spec.close.clone(),
        );
        let calendar = Calendar::new(
            "schedule-calendar",
            month.year(),
            month.month(),
            crate::dates::label(crate::dates::Ymd { y: month.year(), m: month.month(), d: 1 }, crate::dates::DateStyle::MonthYear),
        )
        .weekdays(weekdays)
        .month_names(
            (1..=12)
                .map(|m| {
                    SharedString::from(
                        crate::dates::label(crate::dates::Ymd { y: 2024, m, d: 1 }, crate::dates::DateStyle::MonthYear)
                            .split_whitespace()
                            .next()
                            .unwrap_or("")
                            .to_owned(),
                    )
                })
                .collect(),
        )
        .on_jump(move |target, _, cx| {
            let Some(first) = chrono::NaiveDate::from_ymd_opt(target.0, target.1, 1) else { return };
            jump_view.update(cx, |this, cx| {
                set_jump(this, first, cx);
                cx.notify();
            });
        })
        .today(Some(as_calendar(today)))
        .min(Some(as_calendar(today)))
        .max(Some(as_calendar(last)))
        .selected(selected.map(|value| as_calendar(value.date())))
        .on_month(move |delta, _, cx| {
            month_view.update(cx, |this, cx| {
                let next = if *delta < 0 {
                    month.checked_sub_months(chrono::Months::new(1))
                } else {
                    month.checked_add_months(chrono::Months::new(1))
                };
                if let Some(next) = next.filter(|next| next.year() <= 9999) {
                    set_month(this, next, cx);
                }
                cx.notify();
            })
        })
        .on_select(move |day, _, cx| {
            let Some(day) = chrono::NaiveDate::from_ymd_opt(day.year, day.month, day.day) else { return };
            pick_view.update(cx, |this, cx| write_pick(this, Box::new(move |current| day.and_time(current.time())), cx));
        });
        let hour = selected.map_or(chrono::Local::now().hour(), |value| value.hour());
        let minute = selected.map_or(chrono::Local::now().minute(), |value| value.minute());
        let mut hours = Select::new("schedule-hour", Some(SharedString::from(format!("{hour:02}")))).full_width().small()
            .on_change(move |value, _, cx| {
                let Ok(hour) = value.as_str().parse::<u32>() else { return };
                hour_view.update(cx, |this, cx| write_hour(this, Box::new(move |current| current.with_hour(hour).unwrap_or(current)), cx));
            });
        for value in 0..24 {
            hours = hours.option(format!("{value:02}"), format!("{value:02}"));
        }
        let mut minutes = Select::new("schedule-minute", Some(SharedString::from(format!("{minute:02}")))).full_width().small()
            .on_change(move |value, _, cx| {
                let Ok(minute) = value.as_str().parse::<u32>() else { return };
                minute_view.update(cx, |this, cx| write_minute(this, Box::new(move |current| current.with_minute(minute).unwrap_or(current)), cx));
            });
        for value in 0..60 {
            minutes = minutes.option(format!("{value:02}"), format!("{value:02}"));
        }
        // Open above the field (the dialog sits low in the window); fall back below when the room
        // above can't fit it, else the roomier side. PICKER_H is measured: 2 chrome border +
        // p(12)×2 + gap(12) + calendar (24 + 6 + header 32 + 6 + weekdays 28 + 6×36 + 5×2 gaps
        // = 322) + 32 time selects = 392. When even the roomier side is shorter than that, cap the
        // calendar to what's left (minus PICKER_CHROME) and let it scroll instead of covering the
        // field. Horizontally the picker is centred on the field, clamped to the snap margin.
        const PICKER_H: f32 = 392.0;
        const PICKER_W: f32 = 296.0;
        const PICKER_CHROME: f32 = 70.0; // border 2 + p(12)×2 + gap(12) + time row 32
        let (at, anchor, avail) = match crate::ui::anchor::bounds(spec.field) {
            Some(field) => {
                let viewport = window.viewport_size();
                let above = f32::from(field.top()) - 8.0;
                let below = f32::from(viewport.height) - f32::from(field.bottom()) - 8.0;
                let fits_above = above >= PICKER_H + 4.0;
                let fits_below = below >= PICKER_H + 4.0;
                let open_above = if fits_above || fits_below { fits_above } else { above >= below };
                let avail = (if open_above { above } else { below } - 4.0).max(320.0);
                let left = (f32::from(field.left()) + (f32::from(field.size.width) - PICKER_W) / 2.0)
                    .clamp(8.0, (f32::from(viewport.width) - 8.0 - PICKER_W).max(8.0));
                if open_above {
                    (gpui::point(px(left), field.top() - px(4.0)), gpui::Corner::BottomLeft, avail)
                } else {
                    (gpui::point(px(left), field.bottom() + px(4.0)), gpui::Corner::TopLeft, avail)
                }
            }
            None => (Default::default(), gpui::Corner::TopLeft, PICKER_H),
        };
        let picker_scroll = spec.scroll.clone();
        let field = spec.field;
        crate::ui::popover(at)
            .anchor(anchor)
            .width(px(PICKER_W))
            .on_dismiss(move |window, cx| {
                // a press on the field itself toggles the picker through its own handler
                if crate::ui::anchor::bounds(field).is_some_and(|bounds| bounds.contains(&window.mouse_position())) {
                    return;
                }
                dismiss_view.update(cx, |this, cx| {
                    close(this, cx);
                    cx.notify();
                });
            })
            .child(
                div().flex().flex_col().gap(px(12.0)).p(px(12.0))
                    .child(
                        div()
                            .id("schedule-picker-scroll")
                            .flex_none()
                            .max_h(px(avail - PICKER_CHROME))
                            .overflow_y_scroll()
                            .when_some(picker_scroll, |scroll, handle| scroll.track_scroll(&handle))
                            .child(div().flex().justify_center().child(calendar)),
                    )
                    .child(
                        div().flex_none().flex().items_center().gap(px(8.0))
                            .child(div().flex_1().child(hours))
                            .child(div().text_color(Theme::text_muted()).child(":"))
                            .child(div().flex_1().child(minutes)),
                    ),
            )
            .into_any_element()
    }

    fn dashboard_save_editor(&mut self, cx: &mut Context<Self>) {
        let Some(editor) = self.home_dash.as_ref().and_then(|s| s.editor.as_ref()) else {
            return;
        };
        if editor.busy {
            return;
        }
        let content = editor.text.read(cx).text().trim().to_owned();
        if content.is_empty() {
            return;
        }
        let date = editor.date.read(cx).text().trim().to_owned();
        if !editor.scheduled {
            if !date.is_empty() && chrono::NaiveDate::parse_from_str(&date, "%Y-%m-%d").is_err() {
                return;
            }
            let Some(id) = editor.id.clone() else { return };
            let Some(Fetch::Ready(data)) = self.home_dash.as_ref().map(|s| &s.settings) else {
                return;
            };
            let mut todos = data.todos.clone();
            if let Some(todo) = todos.iter_mut().find(|t| t.id == id) {
                todo.title = content;
                todo.due = (!date.is_empty()).then_some(date);
            }
            self.persist_todos(todos, cx);
            if let Some(s) = self.home_dash.as_mut() {
                s.editor = None;
            }
            return;
        }
        if editor.channel.is_empty() || content.encode_utf16().count() > 2000 {
            return;
        }
        let Some(at) = date_value(&date) else { return };
        let diff = at - chrono::Utc::now();
        if diff < chrono::Duration::minutes(1) || diff > chrono::Duration::days(90) {
            return;
        }
        let input = crate::rest::scheduled_messages::ScheduleInput {
            channel_id: editor.channel.clone(),
            content,
            scheduled_at: at.to_rfc3339(),
            request_id: editor.request.clone(),
        };
        let id = editor.id.clone();
        let request = editor.request.clone();
        let from_composer = editor.from_composer.clone();
        let guild = editor.source.clone();
        let action = if guild.is_none() && self.data().is_some_and(|data| data.dms.iter().any(|dm| dm.channel_id == input.channel_id)) {
            crate::moderation_ui::Action::DmSend
        } else {
            crate::moderation_ui::Action::MessageSend
        };
        if !self.guard_moderation(action, guild.as_deref(), cx) || !self.guard_guild_timeout(guild.as_deref(), cx) { return; }
        let generation = self.realtime.generation;
        self.home_dash.as_mut().unwrap().editor.as_mut().unwrap().busy = true;
        self.home_dash.as_mut().unwrap().editor.as_mut().unwrap().error = None;
        self.run_in_background(
            move |api| {
                if id.is_some() {
                    crate::rest::scheduled_messages::update_scheduled_message(&api, &input, id.as_deref())
                } else {
                    crate::rest::scheduled_messages::create_scheduled_message(&api, &input, None)
                }
            },
            move |this, result, cx| {
                if generation != this.realtime.generation {
                    return;
                }
                if let Some(state) = this.home_dash.as_mut() {
                    if state.editor.as_ref().is_some_and(|e| e.request == request) {
                        state.editor.as_mut().unwrap().busy = false;
                        match result {
                            Ok(response) => {
                                if let Fetch::Ready(data) = &mut state.scheduled {
                                    data.items.retain(|j| j.id != response.item.id);
                                    data.items.insert(0, response.item);
                                }
                                state.editor = None;
                                if let Some((scope, draft)) = from_composer {
                                    if this.open_scope().as_ref() == Some(&scope) && this.composer.read(cx).text() == draft {
                                        this.clear_message_draft(&scope.1, cx);
                                    }
                                }
                            }
                            Err(error) => {
                                let message = match error.code.as_deref() {
                                    Some(code @ ("SCHEDULE_LIMIT" | "SCHEDULE_RATE_LIMIT" | "SCHEDULE_CHANNEL_LIMIT"
                                        | "SCHEDULE_DUPLICATE" | "SCHEDULE_TOO_CLOSE")) => {
                                        crate::i18n::format(&format!("dashboard.scheduleErrors.{code}"), &[])
                                    }
                                    _ => crate::i18n::tr("dashboard.scheduleSaveFailed").to_owned(),
                                };
                                state.editor.as_mut().unwrap().error = Some(message);
                            }
                        }
                    }
                }
                cx.notify();
            },
            cx,
        );
    }
    pub(super) fn dashboard_cancel_schedule(&mut self, id: String, cx: &mut Context<Self>) {
        let key = id.clone();
        let account = self.realtime.generation;
        self.run_in_background(
            move |api| crate::rest::scheduled_messages::cancel_scheduled_message(&api, &id),
            move |this, result, cx| {
                if account != this.realtime.generation {
                    return;
                }
                if let Some(state) = this.home_dash.as_mut() {
                    if result.is_ok() {
                        if let Fetch::Ready(data) = &mut state.scheduled {
                            data.items.retain(|j| j.id != key);
                        }
                    } else {
                        state.scheduled_error = true;
                    }
                }
                cx.notify();
            },
            cx,
        );
    }
}
