use super::*;
use crate::guild_admin_tools::guild_action;
use crate::ui::{action_icons, Btn, BtnKind, SimpleTooltip};

fn attendance_width(window: &gpui::Window) -> gpui::Pixels {
    use crate::ui::tooltip::text_width;
    let join = text_width(window, tr("guildEvents.attend"), 14., FontWeight::SEMIBOLD);
    let leave = text_width(window, tr("guildEvents.leave"), 14., FontWeight::MEDIUM);
    // Reserve the wider label, plus the icon, gap, padding and outline in both states.
    px(join.max(leave).ceil() + 52.)
}

fn event_title(editing: Option<bool>, cancelling: bool) -> &'static str {
    match editing {
        Some(true) => "guildEvents.edit",
        Some(false) => "guildEvents.create",
        None if cancelling => "guildEvents.cancel",
        None => "guildEvents.title",
    }
}

fn attendance_preference(
    id: String,
    label: &'static str,
    icon: &'static str,
    enabled: bool,
    busy: bool,
    change: impl Fn(&mut HomeView, &mut Context<HomeView>) + 'static,
    cx: &mut Context<HomeView>,
) -> gpui::Stateful<gpui::Div> {
    let color = if enabled { Theme::accent_primary_text() } else { Theme::text_secondary() };
    Button::frame(SharedString::from(id.clone()))
        .debug_selector(|| id.clone())
        .gap(px(6.)).h(px(32.)).px(px(10.)).rounded(px(8.))
        .bg(if enabled { Theme::accent_subtle() } else { Theme::surface_overlay() })
        .text_size(px(12.)).font_weight(FontWeight::MEDIUM).text_color(color)
        .child(crate::ui::icon(icon, 16., color)).child(label)
        .when(busy, |b| b.opacity(0.5))
        .when(!busy, |b| jubbio_ui::focus::tabbable(b).cursor_pointer()
            .hover(move |s| s.bg(if enabled { crate::theme::alpha(Theme::accent_primary(), 0.16) }
                else { Theme::surface_inset() }))
            .on_click(cx.listener(move |this, _, _, cx| {
                cx.stop_propagation();
                change(this, cx)
            })))
}

fn counter(field: &Entity<TextInput>, limit: usize, cx: &Context<HomeView>) -> gpui::Div {
    let length = field.read(cx).text().chars().count();
    div().flex().justify_end().mt(px(8.)).px(px(2.)).text_size(px(11.))
        .text_color(if length * 10 > limit * 9 { crate::theme::tw::amber_400() } else { Theme::text_muted() })
        .child(SharedString::from(format!("{length}/{limit}")))
}

// Use the same emoji tokens and image cache as channel names and the editor.
pub(super) fn event_text(text: &str, key: &str, cx: &mut Context<HomeView>) -> AnyElement {
    use crate::chat::emoji::{segments, twemoji_url, Segment};
    let parts = segments(text);
    if !parts.iter().any(|part| matches!(part, Segment::Emoji(_))) {
        return SharedString::from(text.to_owned()).into_any_element();
    }
    let mut images = crate::media::Images;
    let mut line = div().flex().items_center().flex_wrap().min_w_0();
    for (index, part) in parts.into_iter().enumerate() {
        line = match part {
            Segment::Text(value) => line.child(SharedString::from(value.to_owned())),
            Segment::Emoji(token) => match images.get_fit_playing(&twemoji_url(token), 32, false, cx) {
                Some(image) => line.child(
                    crate::media::picture(image, format!("event-{key}-{index}"))
                        .size(px(16.)).flex_none().object_fit(gpui::ObjectFit::Contain),
                ),
                None => line.child(SharedString::from(token.to_owned())),
            },
        };
    }
    line.into_any_element()
}

fn event_location(prefix: String, event: &Event) -> gpui::Div {
    note(prefix)
        .flex()
        .items_center()
        .gap(px(6.))
        .child("·")
        .child(crate::ui::icon(
            crate::server::channel_type_icon(&event.channel_type),
            16.,
            Theme::text_secondary(),
        ))
        .child(SharedString::from(event.channel_name.clone()))
}

fn event_heading(item: &Event, cx: &mut Context<HomeView>) -> gpui::Div {
    use chrono::Datelike;
    let mut row = div().flex().items_start().gap(px(14.)).min_w_0();
    let mut details = actions().text_size(px(12.)).text_color(Theme::text_secondary());
    if let Some(date) = item.starts() {
        let month = crate::dates::date(&date, crate::dates::DateStyle::MonthShort).to_uppercase();
        row = row.child(div().w(px(48.)).flex_none().flex().flex_col().items_center().gap(px(4.))
            .rounded(px(12.)).border_1().border_color(Theme::border_default()).bg(Theme::surface_raised()).py(px(6.))
            .font_weight(FontWeight::BOLD)
            .child(div().text_size(px(11.)).text_color(Theme::accent_primary_text()).child(month))
            .child(div().text_size(px(20.)).line_height(px(20.)).text_color(Theme::text_primary()).child(date.day().to_string())));
        details = if item.upcoming(chrono::Utc::now()) {
            details.child(crate::dates::weekday_label(date.weekday().num_days_from_monday()))
        } else {
            details.child(div().size(px(6.)).rounded_full().bg(Theme::accent_primary()))
                .child(div().text_color(Theme::accent_primary_text()).child(tr("guildEvents.started")))
        };
        details = details.child("·").child(crate::dates::time(&date));
    }
    row.child(div().flex_1().min_w_0().flex().flex_col().gap(px(4.)).child(details)
        .child(div().text_size(px(16.)).line_height(px(21.)).text_color(Theme::text_primary())
            .font_weight(FontWeight::SEMIBOLD).child(event_text(&item.title, &item.id, cx))))
}

impl HomeView {
    pub(super) fn guild_event_header(&self, panel: &Panel, cx: &mut Context<Self>) -> gpui::Div {
        let title = event_title(panel.edit.as_ref().map(|e| e.revision.is_some()), panel.cancel.is_some());
        let list = panel.edit.is_none() && panel.cancel.is_none();
        let mut heading = div().flex().items_center().gap(px(12.)).pr(px(40.))
            .child(div().size(px(40.)).flex_none().flex().items_center().justify_center()
                .rounded(px(12.)).bg(Theme::accent_subtle())
                .child(crate::ui::icon(action_icons::EVENT, 24., Theme::accent_primary_text())))
            .child(dialog_title(tr(title), 18.).line_height(px(23.)).flex_1().min_w_0());
        if let Some(agenda) = panel.content.data.as_ref().filter(|a| list && a.can_manage) {
            let blocked = if self.event_rooms(&panel.guild).is_empty() {
                Some("guildEvents.noRooms")
            } else if agenda.events.len() >= 50 {
                Some("guildEvents.limit")
            } else {
                None
            };
            heading = heading.child(guild_action(
                "event-create", tr("guildEvents.create"), "icons/lucide-plus.svg", false,
                panel.saving.is_some() || blocked.is_some(),
                |this, _, _, cx| this.event_edit(None, cx), cx,
            ).when_some(blocked, |b, key| b.simple_tooltip("event-create-reason", tr(key))));
        }
        column().px(px(20.)).pt(px(16.)).pb(px(16.)).gap(px(12.))
            .child(heading).child(note(tr("guildEvents.visibility")).text_size(px(12.)))
    }

    pub(super) fn guild_event_footer(&self, p: &Panel, cx: &mut Context<Self>) -> Option<gpui::Div> {
        let agenda = p.content.data.as_ref()?;
        let busy = p.saving.is_some();
        if let Some(edit) = &p.edit {
            if !agenda.can_manage || edit.revision.as_ref().is_some_and(|v| agenda.lookup(&p.guild, v).is_none())
                || !self.event_rooms(&p.guild).iter().any(|r| r.id == edit.channel) {
                return None;
            }
            let valid = edit.calendar.is_none() && !edit.title.read(cx).text().trim().is_empty()
                && local_time(&edit.date).is_some_and(|when| when > chrono::Utc::now());
            let label = tr(if edit.revision.is_some() { "guildEvents.save" } else { "guildEvents.create" });
            let submit = Btn::new("event-save", label).loading(busy).disabled(!valid)
                .when(!valid, |b| b.disabled_reason(tr("guildEvents.invalid")))
                .on_click(cx.listener(|this, _, _, cx| this.event_submit(cx)));
            return Some(crate::ui::dialog::dialog_footer().px(px(20.)).gap(px(8.))
                .child(div().w(px(116.)).child(Btn::new("event-back", tr("guildEvents.back"))
                    .kind(BtnKind::Secondary).disabled(busy)
                    .on_click(cx.listener(|this, _, _, cx| this.suggestions_back(cx)))))
                .child(div().flex_1().min_w_0().child(submit)));
        }
        if p.cancel.is_some() {
            return None;
        }
        // The timing hint belongs to the list. Toggling the last reminder only changes its icon.
        let enabled = agenda.upcoming_reminders(chrono::Utc::now())?;
        let icon = if enabled { action_icons::REMINDER } else { action_icons::REMINDER_OFF };
        Some(div().flex().items_center().gap(px(8.)).px(px(20.)).py(px(12.))
            .border_t_1().border_color(Theme::border_default())
            .child(crate::ui::icon(icon, 16., Theme::text_secondary()))
            .child(note(tr("guildEvents.timing")).text_size(px(12.)).flex_1().min_w_0()))
    }

    pub(crate) fn guild_event_button(&self, guild: &str, cx: &mut Context<Self>) -> AnyElement {
        let Some(panel) = self.guild_suggestions.panel.as_ref()
            .filter(|p| p.guild == guild && self.suggestions_allowed(p)) else {
            return div().into_any_element();
        };
        let agenda = panel.content.data.as_ref();
        let next = agenda.and_then(|a| a.next(chrono::Utc::now()));
        if !panel.content.failed && next.is_none() && !agenda.is_some_and(|a| a.can_manage) {
            return div().into_any_element();
        }
        let count = agenda.map_or(0, |a| a.events.len());
        let title = next.map_or_else(|| tr(if panel.content.failed { "guildEvents.retry" } else { "guildEvents.create" }), |e| e.title.as_str());
        let guild = guild.to_owned();
        div()
            .mx(px(12.))
            .my(px(4.))
            .child(
                div().id("guild-events").debug_selector(|| "guild-events-entry".into())
                    .flex().items_center().gap(px(10.)).px(px(10.)).py(px(8.)).rounded(px(8.))
                    .cursor_pointer().hover(|s| s.bg(Theme::interactive_hover()))
                    .on_mouse_down(gpui::MouseButton::Right, |_,_,cx| cx.stop_propagation())
                    .on_click(cx.listener(move |this, _, _, cx| this.suggestions_show(guild.clone(), cx)))
                    .child(div().size(px(32.)).rounded(px(8.)).flex_none().flex().items_center().justify_center()
                        .bg(Theme::accent_subtle()).child(crate::ui::icon(crate::ui::action_icons::EVENT, 16., Theme::accent_primary_text())))
                    .child(div().flex_1().min_w_0().flex().flex_col()
                        .child(div().truncate().text_color(Theme::text_primary()).text_size(px(14.))
                            .font_weight(FontWeight::SEMIBOLD).child(event_text(title, "sidebar", cx)))
                        .when_some(next.and_then(Event::starts), |d, start| {
                            d.child(note(format!("{} · {}", crate::dates::date(&start, crate::dates::DateStyle::DayMonth),
                                crate::dates::time(&start))).truncate().text_size(px(12.)))
                        }))
                    .when(count > 1, |d| d.child(note(format!("+{}", count - 1)).text_size(px(12.))))
                    .when(count <= 1, |d| d.child(crate::ui::icon(if count == 1 { "icons/lucide-chevron-right.svg" }
                        else if panel.content.failed { "icons/solar-refresh-bold-duotone.svg" } else { "icons/lucide-plus.svg" },
                        16., Theme::text_tertiary()))),
            )
            .into_any_element()
    }

    pub(super) fn event_rooms(&self, guild: &str) -> Vec<Room> {
        if self.channel_sidebar_guild().as_deref() != Some(guild) {
            return Vec::new();
        }
        let Some(state) = self.server.as_ref() else {
            return Vec::new();
        };
        let Fetch::Ready(groups) = &state.channels else {
            return Vec::new();
        };
        groups
            .iter()
            .flat_map(|g| &g.channels)
            .filter(|ch| {
                ch.parent_id.is_none()
                    && matches!(ch.channel_type.as_str(), "text" | "announcement" | "voice" | "stage")
                    && ch
                        .effective_permissions
                        .is_none_or(|mask| crate::permissions::has(mask, crate::permissions::VIEW_CHANNEL))
            })
            .map(|ch| Room {
                id: ch.id.clone(),
                name: ch.name.clone(),
                kind: ch.channel_type.clone(),
            })
            .collect()
    }

    pub(super) fn event_edit(&mut self, revision: Option<Revision>, cx: &mut Context<Self>) {
        let Some(p) = self.guild_suggestions.panel.as_ref() else {
            return;
        };
        let rooms = self.event_rooms(&p.guild);
        let Some(agenda) = p.content.data.as_ref() else {
            return;
        };
        if !agenda.can_manage || rooms.is_empty() || p.saving.is_some() || revision.is_none() && agenda.events.len() >= 50 {
            return;
        }
        let item = revision.as_ref().and_then(|rev| agenda.lookup(&p.guild, rev));
        if revision.is_some() && !item.is_some_and(|e| e.upcoming(chrono::Utc::now())) {
            return;
        }
        let edit = EventEditor {
            room_open: false,
            channel: item
                .map(|e| e.channel_id.clone())
                .unwrap_or_else(|| rooms[0].id.clone()),
            title: field(
                item.map(|i| i.title.as_str()).unwrap_or_default(),
                tr("guildEvents.name"),
                100,
                false,
                cx,
            ),
            description: field(
                item.map(|i| i.description.as_str()).unwrap_or_default(),
                tr("guildEvents.description"),
                600,
                true,
                cx,
            ),
            date: form_date(item),
            calendar: None,
            revision,
        };
        cx.subscribe(&edit.title, |this, field, _: &crate::input::Submit, cx| {
            let can_submit = this.guild_suggestions.panel.as_ref()
                .filter(|p| p.opened && p.saving.is_none()).and_then(|p| p.edit.as_ref())
                .is_some_and(|e| e.title == field && e.calendar.is_none() && !e.room_open);
            if can_submit {
                this.event_submit(cx);
            }
        }).detach();
        let panel = self.guild_suggestions.panel.as_mut().unwrap();
        panel.edit = Some(edit);
        panel.cancel = None;
        panel.error = None;
        cx.notify();
    }

    fn event_submit(&mut self, cx: &mut Context<Self>) {
        let Some(p) = self.guild_suggestions.panel.as_ref() else {
            return;
        };
        let Some(agenda) = p.content.data.as_ref() else {
            return;
        };
        let Some(EventEditor {
            channel,
            title,
            description,
            date,
            revision,
            ..
        }) = p.edit.as_ref()
        else {
            return;
        };
        let op = agenda.save(
            &p.guild,
            Draft {
                channel,
                title: title.read(cx).text(),
                description: description.read(cx).text(),
                when: date,
                revision: revision.as_ref(),
            },
            &self.event_rooms(&p.guild),
            chrono::Utc::now(),
        );
        self.suggestions_save(op, cx);
    }

    fn event_attend(&mut self, rev: &Revision, remind: Option<bool>, cx: &mut Context<Self>) {
        let Some(p) = self.guild_suggestions.panel.as_ref() else {
            return;
        };
        let Some(agenda) = p.content.data.as_ref() else {
            return;
        };
        let op = agenda.lookup(&p.guild, rev)
            .filter(|item| item.upcoming(chrono::Utc::now()) || item.attending && remind.is_none())
            .and_then(|e| e.attend(remind));
        self.suggestions_save(op, cx);
    }

    fn event_cancel(&mut self, cx: &mut Context<Self>) {
        let Some(p) = self.guild_suggestions.panel.as_ref() else {
            return;
        };
        let Some(agenda) = p.content.data.as_ref() else {
            return;
        };
        let op = p.cancel.as_ref().and_then(|rev| agenda.cancel(&p.guild, rev));
        self.suggestions_save(op, cx);
    }

    pub(super) fn guild_event_list(&self, p: &Panel, agenda: &Agenda, window: &gpui::Window, cx: &mut Context<Self>) -> AnyElement {
        let busy = p.saving.is_some();
        let rooms = self.event_rooms(&p.guild);
        let mut body = column().gap(px(12.));
        if let Some(EventEditor {
            channel,
            title,
            description,
            date,
            revision,
            room_open,
            calendar,
        }) = &p.edit
        {
            let stale = revision
                .as_ref()
                .is_some_and(|rev| agenda.lookup(&p.guild, rev).is_none());
            if stale || !agenda.can_manage || !rooms.iter().any(|r| &r.id == channel) {
                return body
                    .child(note(tr("guildEvents.changed")))
                    .child(actions().child(action(
                        "event-form-back",
                        tr("guildEvents.back"),
                        busy,
                        HomeView::suggestions_back,
                        cx,
                    )))
                    .into_any_element();
            }
            let zone = local_time(date).map(|dt| dt.with_timezone(&chrono::Local))
                .unwrap_or_else(chrono::Local::now).format("%:z").to_string();
            let controls = div().w_full().flex().flex_wrap().items_start().gap(px(16.))
                .child(div().flex_1().min_w(px(235.)).child(self.event_schedule(date, calendar.as_ref(), busy, cx)))
                .child(div().flex_1().min_w(px(206.))
                    .child(Self::dialog_field_label(tr("guildEvents.channel")))
                    .child(self.suggestions_pick_room(&rooms, channel, tr("guildEvents.select"), *room_open, cx)));
            return body.gap(px(16.))
                .child(self.dialog_input(
                    "event-title", tr("guildEvents.name"), title,
                    crate::ui::action_icons::EVENT, Some("event-title-emoji"), cx,
                ).child(counter(title, 100, cx)))
                .child(controls)
                .child(note(translate("guildEvents.timezone", &[("zone", &zone)])).mt(px(-6.))
                    .text_size(px(11.)).text_color(Theme::text_muted()))
                .child(self.dialog_input(
                    "event-description", tr("guildEvents.description"), description,
                    "icons/solar-notes-bold-duotone.svg", Some("event-description-emoji"), cx,
                ).child(counter(description, 600, cx)))
                .into_any_element();
        }
        if let Some(rev) = &p.cancel {
            let mut buttons = actions().justify_end().child(action(
                "event-cancel-back",
                tr("guildEvents.back"),
                busy,
                HomeView::suggestions_back,
                cx,
            ));
            if let Some(item) = agenda.lookup(&p.guild, rev).filter(|_| agenda.can_manage) {
                let confirmation = translate("guildEvents.confirm", &[("title", &item.title)]);
                body = body.child(div().text_size(px(14.)).line_height(px(20.))
                    .text_color(Theme::text_primary()).child(event_text(&confirmation, "cancel", cx)));
                buttons = buttons.child(
                    action(
                        "event-cancel-confirm",
                        tr("guildEvents.cancel"),
                        busy,
                        HomeView::event_cancel,
                        cx,
                    )
                    .variant(ButtonVariant::Destructive),
                );
            } else {
                body = body.child(note(tr("guildEvents.changed")));
            }
            return body.child(buttons).into_any_element();
        }
        if agenda.can_manage {
            if rooms.is_empty() {
                body = body.child(note(tr("guildEvents.noRooms")));
            } else if agenda.events.len() >= 50 {
                body = body.child(note(tr("guildEvents.limit")));
            }
        }
        if agenda.events.is_empty() {
            body = body.child(note(tr("guildEvents.empty")).py(px(32.)).text_center());
        }
        let attend_width = attendance_width(window);
        for item in agenda.events.iter().filter(|item| item.guild_id == p.guild) {
            let rev = item.revision();
            let open = rev.clone();
            let attend = rev.clone();
            let remind = rev.clone();
            let edit = rev.clone();
            let attending = item.attending;
            let alert = item.remind;
            let guild = p.guild.clone();
            let upcoming = item.upcoming(chrono::Utc::now());
            let mut buttons = actions().min_h(px(36.));
            if attending && upcoming {
                buttons = buttons.child(
                    attendance_preference(
                        format!("event-remind-{}", item.id), tr("guildEvents.remind"),
                        if alert { action_icons::REMINDER } else { action_icons::REMINDER_OFF },
                        alert, busy, move |this, cx| this.event_attend(&remind, Some(!alert), cx), cx,
                    ).simple_tooltip(format!("event-remind-hint-{}", item.id),
                        tr(if alert { "guildEvents.reminderOn" } else { "guildEvents.reminderOff" })),
                );
                if let (true, Some(email)) = (alert, item.remind_email) {
                    let change = rev.clone();
                    buttons = buttons.child(attendance_preference(
                        format!("event-email-{}", item.id), tr("guildEvents.email"),
                        "icons/solar-letter-bold-duotone.svg", email, busy,
                        move |this, cx| {
                            let op = this.guild_suggestions.panel.as_ref().and_then(|panel| {
                                panel.content.data.as_ref()?.lookup(&panel.guild, &change)?.set_event_email(!email)
                            });
                            this.suggestions_save(op, cx);
                        }, cx,
                    ));
                }
            }
            buttons = buttons.child(div().flex_1());
            if attending {
                buttons = buttons.child(action(
                    format!("event-attend-{}", item.id), tr("guildEvents.leave"), busy,
                    move |this, cx| this.event_attend(&attend, None, cx), cx,
                ).variant(ButtonVariant::Outline).flat().icon(action_icons::CHECK)
                    .size(ButtonSize::Default).into_div()
                    .when(upcoming, |b| b.w(attend_width))
                    .debug_selector(|| format!("event-attend-{}", item.id)));
            } else if upcoming {
                buttons = buttons.child(guild_action(
                    format!("event-attend-{}", item.id), tr("guildEvents.attend"), "icons/lucide-plus.svg",
                    false, busy, move |this, _, _, cx| this.event_attend(&attend, Some(true), cx), cx,
                ).w(attend_width).flex_none());
            }
            if !upcoming {
                let group = guild.clone();
                let current = rev.clone();
                buttons = buttons.child(guild_action(
                    format!("event-join-{}", item.id), tr("guildEvents.open"), "icons/lucide-chevron-right.svg",
                    false, busy, move |this, _, _, cx| this.open_event_room(&group, &current, false, cx), cx,
                ));
            }
            let mut heading = event_heading(item, cx);
            if agenda.can_manage {
                let manage = div().flex().flex_none()
                    .when(upcoming, |row| row.child(
                        crate::ui::IconButton::new(SharedString::from(format!("event-edit-{}", item.id)), crate::ui::action_icons::EDIT)
                            .tooltip(tr("guildEvents.edit")).disabled(busy)
                            .on_click(cx.listener(move |this, _, _, cx| this.event_edit(Some(edit.clone()), cx)))))
                    .child(crate::ui::IconButton::new(SharedString::from(format!("event-cancel-{}", item.id)), crate::ui::action_icons::REMOVE)
                        .tooltip(tr("guildEvents.cancel")).disabled(busy)
                        .on_click(cx.listener(move |this, _, _, cx| {
                                if let Some(p) = this.guild_suggestions.panel.as_mut() {
                                    p.cancel = Some(rev.clone());
                                    p.error = None;
                                    cx.notify();
                                }
                        })));
                heading = heading.child(manage);
            }
            body = body.child(
                column()
                    .min_w_0().border_1().border_color(Theme::border_default())
                    .bg(crate::theme::alpha(Theme::surface_overlay(), 0.35))
                    .rounded(px(16.)).p(px(16.)).gap(px(12.))
                    .child(heading)
                    .when(!item.description.is_empty(), |d| {
                        d.child(div().text_size(px(14.)).line_height(px(22.)).text_color(Theme::text_secondary())
                            .child(event_text(&item.description, &format!("description-{}", item.id), cx)))
                    })
                    .child({
                        // Growing participant counts should shorten the channel label, not add a row.
                        let info = div().flex().items_center().min_w_0().gap(px(16.))
                            .child(div().id(SharedString::from(format!("event-open-{}", item.id)))
                                .min_w_0().max_w_full().flex().items_center().gap(px(6.)).cursor_pointer().text_size(px(12.))
                                .text_color(Theme::text_secondary()).hover(|s| s.text_color(Theme::text_primary()).underline())
                                .child(crate::ui::icon(crate::server::channel_type_icon(&item.channel_type), 16., Theme::text_secondary()))
                                .child(div().min_w_0().truncate().child(event_text(&item.channel_name, &format!("channel-{}",item.id),cx)))
                                .when(!busy, |el| el.on_click(cx.listener(move |this, _, _, cx| this.open_event_room(&guild, &open, false, cx)))))
                            .child(div().flex().flex_none().items_center().gap(px(6.))
                                .child(crate::ui::icon(action_icons::MEMBERS, 16., Theme::text_secondary()))
                                .child(note(translate("guildEvents.participants",
                                    &[("number", &item.participants.to_string())])).text_size(px(12.))));
                        column().gap(px(12.))
                            .child(info.border_b_1().border_color(Theme::border_default()).pb(px(12.)))
                            .child(buttons)
                    }),
            );
        }
        body.into_any_element()
    }

    pub(super) fn refresh_event_reminders(&mut self, invalidate: bool, cx: &mut Context<Self>) {
        let online = self.suggestions_online();
        let feed = &mut self.guild_suggestions.reminders;
        if !invalidate && feed.loading {
            return;
        }
        let token = next_request_epoch();
        feed.begin(token, invalidate);
        if !online {
            feed.finish(token, None);
            return;
        }
        self.run_in_background(
            |api| api.silent_json::<Agenda>(Method::GET, "/api/v1/guild-event-reminders", None),
            move |this, result, cx| {
                let feed = &mut this.guild_suggestions.reminders;
                let visible = feed.data.as_ref().is_some_and(|v| !v.events.is_empty());
                if feed.finish(token, result.ok())
                    && (visible || feed.data.as_ref().is_some_and(|v| !v.events.is_empty()))
                {
                    cx.notify();
                }
            },
            cx,
        );
    }

    fn open_event_room(&mut self, guild: &str, rev: &Revision, reminder: bool, cx: &mut Context<Self>) {
        if !self.suggestions_online() {
            return;
        }
        let Some(idx) = self.data().and_then(|d| d.guilds.iter().position(|g| g.id == guild)) else {
            return;
        };
        let events = if reminder {
            self.guild_suggestions.reminders.data.as_ref()
        } else {
            self.guild_suggestions
                .panel
                .as_ref()
                .and_then(|p| p.content.data.as_ref())
        };
        let Some(item) = events.and_then(|a| a.lookup(guild, rev)) else {
            return;
        };
        let Some(room) = id(&item.channel_id).map(str::to_owned) else {
            return;
        };
        if reminder {
            self.dismiss_event_reminder(guild, rev, cx);
        }
        self.hide_guild_events(cx);
        if self.channel_sidebar_guild().as_deref() == Some(guild) {
            if self.event_rooms(guild).iter().any(|c| c.id == room) {
                self.open_channel_by_user(room, cx);
            } else {
                self.toast(crate::auth::ToastKind::Error, tr("guildEvents.changed"), "", cx);
            }
        } else {
            // Reuse the same pending target as a navigation-history selection.
            // The normal server fetch resolves access before opening the room.
            self.nav.pending_guild = Some((guild.into(), room.clone()));
            self.select(Some(idx), cx);
            self.nav
                .record(crate::navigation::Route::Guild(guild.into(), Some(room)));
        }
        cx.notify();
    }

    fn dismiss_event_reminder(&mut self, guild: &str, rev: &Revision, cx: &mut Context<Self>) {
        let s = &mut self.guild_suggestions;
        if s.dismissing.is_some() {
            return;
        }
        let Some(op) = s
            .reminders
            .data
            .as_ref()
            .and_then(|data| data.lookup(guild, rev))
            .and_then(Event::dismiss)
        else {
            return;
        };
        let token = next_request_epoch();
        s.dismissing = Some(token);
        cx.notify();
        self.run_in_background(
            move |api| send(api, op),
            move |this, result, cx| {
                if this.guild_suggestions.dismissing != Some(token) {
                    return;
                }
                this.guild_suggestions.dismissing = None;
                if result.is_err() {
                    this.toast(crate::auth::ToastKind::Error, tr("guildEvents.failed"), "", cx);
                }
                this.refresh_event_reminders(true, cx);
                cx.notify();
            },
            cx,
        )
    }

    pub(super) fn guild_event_reminder(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        if !self.suggestions_online()
            || self.server_settings.is_some()
            || self.guild_preview.is_some()
            || self.settings.is_some()
        {
            return None;
        }
        let data = self.data()?;
        let e = self
            .guild_suggestions
            .reminders
            .data
            .as_ref()?
            .events
            .iter()
            .find(|e| e.attending && e.remind && data.guilds.iter().any(|g| g.id == e.guild_id))?;
        let rev = e.revision();
        let dismiss = rev.clone();
        let guild = e.guild_id.clone();
        let group = guild.clone();
        let busy = self.guild_suggestions.dismissing.is_some();
        Some(
            div()
                .absolute()
                .bottom(px(24.))
                .right(px(24.))
                .w(px(340.))
                .rounded(px(12.))
                .bg(Theme::surface_raised())
                .border_1()
                .border_color(Theme::accent_border())
                .p(px(14.))
                .child(
                    column()
                        .child(note(tr(if e.phase == "start" {
                            "guildEvents.started"
                        } else {
                            "guildEvents.soon"
                        })))
                        .child(event_location(e.guild_name.clone(), e))
                        .child(
                            div()
                                .text_size(px(15.))
                                .font_weight(FontWeight::SEMIBOLD)
                                .child(event_text(&e.title, "reminder", cx)),
                        )
                        .child(note(crate::dates::timestamp(&e.starts_at)).text_color(Theme::accent_primary_text()))
                        .child(
                            actions()
                                .child(
                                    guild_action("guild-reminder-open", tr("guildEvents.open"),
                                        "icons/lucide-chevron-right.svg", false, busy,
                                        move |this, _, _, cx| this.open_event_room(&guild, &rev, true, cx), cx),
                                )
                                .child(action(
                                    "guild-reminder-dismiss",
                                    tr("guildEvents.dismiss"),
                                    busy,
                                    move |this, cx| this.dismiss_event_reminder(&group, &dismiss, cx),
                                    cx,
                                )),
                        ),
                )
                .into_any_element(),
        )
    }
}
