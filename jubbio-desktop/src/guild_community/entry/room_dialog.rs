use super::*;
use crate::ui::{
    action_icons,
    dialog::{dialog_body, dialog_footer, dialog_header},
    icon, Btn, BtnKind, Field,
};

// Focus the masked field once per newly opened dialog, including a retry.
// Subsequent redraws must preserve keyboard navigation to the footer.
#[derive(gpui::IntoElement)]
struct RoomField {
    input: Entity<TextInput>,
    field: Field,
}

impl gpui::RenderOnce for RoomField {
    fn render(self, window: &mut gpui::Window, cx: &mut gpui::App) -> impl IntoElement {
        let key = SharedString::from(format!("room-focus-{}", self.input.entity_id()));
        let focused = window.use_keyed_state(key, cx, |_, _| false);
        if !*focused.read(cx) {
            focused.update(cx, |flag, _| *flag = true);
            self.input.read(cx).focus(window);
        }
        self.field
    }
}

fn password_field(
    input: &Entity<TextInput>,
    label: &'static str,
    error: Option<&'static str>,
    manage: bool,
    cx: &Context<HomeView>,
) -> gpui::Div {
    let size = input.read(cx).text().len();
    let key = SharedString::from(format!("room-password-{}", input.entity_id()));
    let mut field = Field::new(key, input)
        .label(tr(label))
        .icon(action_icons::KEY)
        .password()
        .box_height(44.);
    if manage {
        let count = if size > 0 { format!(" {size}/72") } else { String::new() };
        field = field.label_right(note(format!("{}{count}", tr("guildTools.passwordSize")))
            .text_size(px(12.)).when(size > 0 && !password_valid(input.read(cx).text(), true), |n| n.text_color(Theme::status_error())));
    }
    if let Some(message) = error.or((size > 72).then_some("guildTools.passwordSize")) {
        field = field.error(tr(message));
    }
    div().debug_selector(|| "room-access-password".into()).child(RoomField {
        input: input.clone(),
        field,
    })
}

impl HomeView {
    fn room_name(&self, guild: &str, id: &str) -> Option<String> {
        self
            .protected_rooms(guild)
            .and_then(|rooms| rooms.iter().find(|room| room.id == id))
            .map(|room| room.name.clone())
            .or_else(|| self.current_room(guild, id).map(|channel| channel.name))
            .filter(|name| !name.is_empty())
    }

    fn age_heading(&self, guild: &str, id: &str, minor: bool) -> gpui::Div {
        let title = if minor { "guildTools.ageDenied" } else { "guildTools.restricted" };
        let symbol = if minor { "icons/solar-shield-cross-bold.svg" } else { action_icons::SECURITY_WARNING };
        use crate::theme::{alpha, tw};
        let orange = tw::orange_400();
        dialog_header()
            .items_center()
            .text_center()
            .pt(px(28.))
            .pb(px(8.))
            .child(
                div()
                    .size(px(64.))
                    .mb(px(16.))
                    .rounded_full()
                    .border_1()
                    .border_color(alpha(orange, 0.2))
                    .bg(alpha(orange, 0.12))
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(icon(symbol, 40., orange)),
            )
            .child(dialog_title(tr(title), 20.).line_height(px(24.)))
            .when_some(self.room_name(guild, id), |heading, name| {
                heading.child(note(name).w_full().mt(px(4.)).truncate().text_color(Theme::text_tertiary()))
            })
    }

    fn room_heading(&self, guild: &str, id: &str, title: &'static str, symbol: &'static str) -> gpui::Div {
        let name = self.room_name(guild, id);
        let mut heading = div().flex_1().min_w_0().flex().flex_col().gap(px(3.));
        let label = if let Some(name) = name {
            heading = heading.child(note(tr(title)).text_color(Theme::text_tertiary()));
            name
        } else {
            tr(title).to_owned()
        };
        dialog_header().pr(px(56.)).child(
            div()
                .flex()
                .items_center()
                .gap(px(12.))
                .child(
                    div()
                        .size(px(42.))
                        .flex_none()
                        .rounded(px(12.))
                        .flex()
                        .items_center()
                        .justify_center()
                        .bg(Theme::surface_inset())
                        .child(icon(symbol, 22., Theme::accent_primary_text())),
                )
                .child(heading.child(dialog_title(label, 18.).line_height(px(23.)).truncate())),
        )
    }

    fn set_remove_confirmation(&mut self, show: bool, cx: &mut Context<Self>) {
        if let Some(lock) = self
            .guild_community
            .lock
            .as_mut()
            .filter(|l| !l.busy && l.data.as_ref().is_some_and(|data| data.protected))
        {
            lock.confirm_remove = show;
            lock.error = None;
            lock.password = secret(cx);
            cx.notify();
        }
    }

    pub(super) fn room_lock_settings(
        &self, guild: String, id: String, saving: bool, cx: &mut Context<Self>,
    ) -> gpui::Div {
        let lock = self.guild_community.lock.as_ref().filter(|l| l.guild == guild && l.id == id);
        let enabled = lock.and_then(|l| l.data.as_ref()).map(|data| data.protected)
            .or_else(|| self.protected_rooms(&guild).map(|rooms| rooms.iter().any(|room| room.id == id)));
        let active = enabled.unwrap_or(false);
        let expanded = lock.is_some();
        let disabled = saving || lock.is_some_and(|l| l.busy);
        let mut box_view = column().gap(px(0.)).rounded(px(12.)).border_1().border_color(Theme::border_default())
            .bg(crate::theme::alpha(Theme::surface_overlay(), 0.2))
            .child(div().id("edit-room-password").debug_selector(|| "edit-room-password".into())
                .w_full().min_w_0().flex().items_center().gap(px(10.)).px(px(16.)).py(px(12.)).rounded(px(12.))
                .child(div().size(px(36.)).rounded(px(12.)).flex_none().flex().items_center().justify_center()
                    .bg(if active { Theme::accent_subtle() } else { Theme::surface_inset() })
                    .child(icon(action_icons::LOCK_PASSWORD, 20., if active { Theme::accent_primary_text() } else { Theme::text_tertiary() })))
                .child(note(tr("guildTools.password")).flex_1().min_w_0().font_weight(gpui::FontWeight::SEMIBOLD))
                .when_some(enabled, |row, on| row.child(note(tr(if on { "common.enabled" } else { "common.disabled" }))
                    .rounded(px(6.)).px(px(8.)).py(px(3.)).text_size(px(12.))
                    .bg(if on { Theme::accent_subtle() } else { Theme::surface_inset() })
                    .text_color(if on { Theme::accent_primary_text() } else { Theme::text_tertiary() })))
                .child(icon(if expanded { "icons/lucide-chevron-up.svg" } else { "icons/lucide-chevron-down.svg" },
                    16., Theme::text_tertiary()))
                .when(!disabled, |row| row.cursor_pointer().hover(|s| s.bg(Theme::interactive_hover()))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if expanded {
                            this.guild_community.lock = None;
                            cx.notify();
                        } else {
                            this.show_lock(&guild, &id, cx);
                        }
                    }))));
        let Some(lock) = lock else { return box_view };
        let mut body = column().gap(px(14.)).border_t_1().border_color(Theme::border_default()).p(px(16.));
        if let Some(data) = &lock.data {
            let removing = lock.confirm_remove;
            body = body.child(note(tr("guildTools.passwordHint")));
            if let Some(n) = data.admissions.filter(|_| data.protected && self.resolved_guild_access(&lock.guild).owner) {
                body = body.child(row().child(icon(action_icons::MEMBERS, 16., Theme::text_tertiary()))
                    .child(note(translate("guildTools.admissions", &[("number", &n.to_string())])).text_size(px(12.))));
            }
            let mut actions = row().justify_end();
            if removing {
                body = body.child(row().p(px(12.)).rounded(px(12.)).bg(crate::theme::alpha(Theme::status_error(), 0.08))
                    .child(icon(action_icons::SECURITY_WARNING, 18., Theme::status_error()))
                    .child(note(tr("guildTools.removePasswordConfirm")).flex_1()));
                if let Some(error) = lock.error {
                    body = body.child(note(tr(error)).text_color(Theme::status_error()));
                }
                actions = actions.child(button("room-remove-cancel", tr("common.cancel"), disabled,
                    |this, cx| this.set_remove_confirmation(false, cx), cx)
                    .into_div().debug_selector(|| "room-access-cancel".into()));
            } else {
                let label = if data.protected { "guildTools.newPassword" } else { "guildTools.password" };
                body = body.child(if lock.busy {
                    div().h(px(70.)).child(note(tr("common.loading")))
                } else {
                    password_field(&lock.password, label, lock.error, true, cx)
                });
                if data.protected {
                    actions = actions.child(button("remove-room", tr("guildTools.removePassword"), disabled,
                        |this, cx| this.set_remove_confirmation(true, cx), cx)
                        .icon(action_icons::REMOVE).variant(crate::ui::ButtonVariant::Ghost)
                        .into_div().debug_selector(|| "room-remove-password".into()).text_color(Theme::status_error()));
                }
            }
            actions = actions.child(div().min_w_0().w(px(if removing { 180. } else { 122. }))
                .debug_selector(|| "room-save-password".into())
                .child(Btn::new("save-room", tr(if removing { "guildTools.removePassword" } else { "common.save" }))
                    .height(38.).kind(if removing { BtnKind::Danger } else { BtnKind::Default })
                    .icon(if removing { action_icons::REMOVE } else { action_icons::CHECK })
                    .disabled(disabled || !removing && !password_valid(lock.password.read(cx).text(), true))
                    .loading(lock.busy)
                    .on_click(cx.listener(move |this, _, _, cx| this.save_lock(removing, cx)))));
            body = body.child(actions);
        } else if let Some(error) = lock.error {
            let guild = lock.guild.clone();
            let id = lock.id.clone();
            body = body.child(row()
                .child(note(tr(error)).text_color(Theme::status_error()).flex_1())
                .child(button("retry-room-lock", tr("common.retry"), disabled,
                    move |this, cx| this.show_lock(&guild, &id, cx), cx)));
        } else {
            body = body.child(note(tr("common.loading")));
        }
        box_view = box_view.child(body);
        box_view
    }

    pub(in crate::guild_community) fn room_layer(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        // Like the web's room page, the gate stays beneath an open settings panel.
        // Marking the open room 18+ must not cover the switch that was just used.
        if self.settings_overlay_open() {
            return None;
        }
        let door = self.guild_community.door.as_ref()?;
        if door.stage == Step::CheckingAge && self.remembers_age_prompt(&door.guild, &door.id) {
            return None;
        }
        let mut body = dialog_body().gap(px(14.));
        let ask_age = door.stage.age_message().is_some();
        let back_only = ask_age && matches!(door.stage, Step::Minor | Step::MissingBirth | Step::CheckingAge);
        let actions = if ask_age {
            div().flex().gap(px(10.)).px(px(24.)).pb(px(24.))
        } else {
            dialog_footer()
        };
        let mut footer = actions.child(
            div().min_w_0()
                .when(!ask_age || back_only, |cancel| cancel.flex_1())
                .when(ask_age && !back_only, |cancel| cancel.flex_none().w(px(112.)))
                .debug_selector(|| "room-access-cancel".into())
                .child(Btn::new("dismiss-door", tr(if back_only { "common.back" } else { "common.cancel" }))
                    .height(40.).kind(BtnKind::Secondary)
                    .on_click(cx.listener(|this, _, _, cx| this.close_room_layer(cx)))),
        );
        let header;
        {
            if door.busy && !door.submitting {
                return None;
            }
            let (action, enabled) = if ask_age {
                header = self.age_heading(&door.guild, &door.id, door.stage == Step::Minor);
                body = body.text_center().child(
                    note(tr(door.stage.age_message().unwrap_or("guildTools.ageUnavailable"))).text_size(px(14.)).line_height(px(22.)),
                );
                if door.stage == Step::AskAge {
                    let token = door.token;
                    body = body.child(crate::guild_community::remember_age_checkbox(door.remember_age, move |this| {
                        if let Some(door) = this.guild_community.door.as_mut().filter(|d| d.token == token && d.stage == Step::AskAge) {
                            door.remember_age = !door.remember_age;
                        }
                    }, cx));
                }
                if door.stage == Step::AgeUnavailable { ("common.retry", true) } else { ("guildTools.confirmAge", true) }
            } else {
                header = self.room_heading(
                    &door.guild,
                    &door.id,
                    "guildTools.protectedRoom",
                    action_icons::LOCK_PASSWORD,
                );
                body = body.child(note(tr("guildTools.enterHint"))).child(if door.busy {
                    div().h(px(70.)).child(note(tr("common.loading")))
                } else {
                    password_field(&door.password, "guildTools.password", door.error, false, cx)
                });
                (
                    "guildTools.enter",
                    password_valid(door.password.read(cx).text(), false),
                )
            };
            let confirm = Btn::new("allow-room", tr(action)).height(40.);
            let confirm = if ask_age { confirm } else { confirm.icon(action_icons::KEY) };
            if !back_only {
                footer = footer.child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .debug_selector(|| "room-access-confirm".into())
                        .child(
                            confirm
                                .disabled(!enabled)
                                .loading(door.busy)
                                .on_click(cx.listener(|this, _, _, cx| this.room_confirm(cx))),
                        ),
                );
            }
        }
        let view = cx.entity();
        let dialog = Dialog::new("room-access").priority(305);
        let dialog = if ask_age {
            dialog.plain().max_width(416.).corner_radius(16.).show_close(false)
        } else {
            dialog.max_width(456.)
        };
        Some(
            dialog
                .header(header)
                .child(body)
                .footer(footer)
                .on_dismiss(move |_, cx| view.update(cx, |this, cx| this.close_room_layer(cx)))
                .into_any_element(),
        )
    }
}
