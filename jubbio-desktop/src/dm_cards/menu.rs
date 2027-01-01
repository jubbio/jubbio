//! DMItem.tsx context menu. Targets are channel IDs, never transient sidebar indices.
use crate::{
    app_api::DMChannel,
    auth::ToastKind,
    home::{dm_title, HomeView},
    menus::Owner,
    rest::services::dm::pins::DMPinState,
    ui::{ConfirmDialog, MenuEntry},
};
use crate::rest::services::dm::notifications::DMNotificationSettings;
use gpui::{prelude::*, AnyElement, ClipboardItem, Context, Pixels, Point, Window};
use std::collections::{HashMap, HashSet};

#[derive(Default)]
pub(crate) struct State {
    pub(super) notifications: HashMap<String, DMNotificationSettings>,
    pub(super) saving_notifications: HashSet<String>,
    pub(super) expiry: Option<gpui::Task<()>>,
    pin_busy: bool,
    busy: HashSet<String>,
    reading: HashSet<String>,
    pins: HashMap<String, DMPinState>,
    leave: Option<(String, String)>,
    block_readd: bool,
}

impl HomeView {
    fn menu_dm(&self, channel: &str) -> Option<DMChannel> {
        self.data()?.dms.iter().find(|dm| dm.channel_id == channel).cloned()
    }

    pub(crate) fn open_dm_card_menu(
        &mut self,
        channel: &str,
        at: Point<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(dm) = self.menu_dm(channel) else {
            return;
        };
        let person = dm.participant.as_ref();
        let mut rows = vec![
            MenuEntry::item("read", crate::i18n::tr("dm.markAsRead"))
                .icon(crate::ui::action_icons::READ)
                .accent()
                .disabled(self.unread.channel(channel).unread == 0 || self.dm_menu.reading.contains(channel)),
            MenuEntry::item(
                "pin",
                crate::i18n::tr(if dm.pinned_at.as_ref().is_some_and(|at| !at.is_empty()) {
                    "dm.unpinConversation"
                } else {
                    "dm.pinConversation"
                }),
            )
            .icon(super::PIN_ICON)
            .disabled(self.dm_menu.pin_busy),
        ];
        let (choices, mute) = self.dm_notification_entries(&dm);
        rows.push(MenuEntry::item("dm-notifications", crate::i18n::tr("notifications.settings"))
            .icon(super::notifications::BELL).submenu_width(256.0).submenu(choices));
        rows.push(mute);
        rows.push(MenuEntry::separator());
        if !dm.is_group {
            if person.is_some_and(|p| p.user_id > 0) {
                rows.push(
                    MenuEntry::item(
                        "profile",
                        crate::i18n::tr("friends.showProfile"),
                    )
                    .icon("icons/solar-user-bold-duotone.svg"),
                );
            }
            if person.is_some_and(|p| p.user_id > 0 && p.is_bot != Some(true)) {
                let servers = self
                    .data()
                    .map(|data| {
                        data.guilds
                            .iter()
                            .filter(|g| self.resolved_guild_access(&g.id).can_invite())
                            .map(|g| (g.id.clone(), g.name.clone(), g.avatar_url.clone()))
                            .collect::<Vec<_>>()
                    })
                    .unwrap_or_default();
                let invites = servers
                    .into_iter()
                    .map(|(id, name, avatar)| {
                        let image = avatar.as_deref().and_then(|url| self.images.get(url, 56, cx));
                        MenuEntry::item(format!("invite:{id}"), name.clone()).guild_avatar(image, name)
                    })
                    .collect::<Vec<_>>();
                if !invites.is_empty() {
                    rows.push(
                        MenuEntry::item("invite", crate::i18n::tr("dm.inviteToServer"))
                            .icon("icons/lucide-plus.svg")
                            .accent()
                            .submenu(invites),
                    );
                    rows.push(MenuEntry::separator());
                }
            }
        }
        if self.data().is_some_and(|data| {
            data.me
                .settings
                .pointer("/appearance/developerMode")
                .and_then(|v| v.as_bool())
                == Some(true)
        }) {
            rows.push(
                MenuEntry::item(
                    "copy",
                    crate::i18n::tr(if dm.is_group { "dm.copyGroupId" } else { "dm.copyDmId" }),
                )
                .icon(crate::ui::action_icons::COPY),
            );
            rows.push(MenuEntry::separator());
        }
        rows.push(
            MenuEntry::item("close", crate::i18n::tr("dm.closeDM"))
                .icon("icons/lucide-x.svg")
                .destructive()
                .disabled(self.dm_menu.busy.contains(channel)),
        );
        if dm.is_group {
            rows.push(
                MenuEntry::item("leave", crate::i18n::tr("dm.leaveGroup"))
                    .icon("icons/solar-logout-2-bold-duotone.svg")
                    .destructive()
                    .disabled(self.dm_menu.busy.contains(channel)),
            );
        }
        self.show_menu(Owner::DmCard(channel.to_owned()), rows, Vec::new(), at, window, cx);
    }

    pub(crate) fn dm_card_picked(&mut self, channel: String, action: &str, cx: &mut Context<Self>) {
        let Some(dm) = self.menu_dm(&channel) else {
            return;
        };
        match action {
            "profile" if !dm.is_group => {
                if let Some(person) = dm.participant {
                    let own = self.data().is_some_and(|data| data.me.id == person.user_id);
                    self.open_profile_modal_for(person.user_id, crate::chat::conversation_tools::bot(&person), own, cx);
                }
            }
            "copy" => {
                cx.write_to_clipboard(ClipboardItem::new_string(channel));
                self.toast(
                    ToastKind::Success,
                    crate::i18n::tr(if dm.is_group {
                        "dm.groupIdCopied"
                    } else {
                        "dm.dmIdCopied"
                    }),
                    "",
                    cx,
                );
            }
            _ if action.starts_with("dm-notify-") => self.dm_notification_picked(&dm, action, cx),
            "read" => self.mark_dm_read(channel, cx),
            "pin" => self.toggle_dm_card_pin(channel, cx),
            "close" => self.close_dm_card(channel, false, cx),
            "leave" if dm.is_group => {
                if self.data().is_some_and(|data| dm.owner_id == Some(data.me.id)) {
                    self.toast(ToastKind::Error, crate::i18n::tr("dm.ownerMustTransfer"), "", cx);
                } else {
                    self.dm_menu.block_readd = false;
                    self.dm_menu.leave = Some((channel, dm_title(&dm)));
                }
            }
            _ => {
                let Some(guild) = action.strip_prefix("invite:").map(str::to_owned) else {
                    return;
                };
                let Some(person) = dm
                    .participant
                    .filter(|p| !dm.is_group && p.user_id > 0 && p.is_bot != Some(true))
                else {
                    return;
                };
                if !self.resolved_guild_access(&guild).can_invite() {
                    return;
                }
                let key = format!("invite:{channel}:{guild}");
                if !self.dm_menu.busy.insert(key.clone()) {
                    return;
                }
                self.run_in_background(
                    move |api| crate::rest::invites::send_guild_invite(&api, &guild, &person.user_id.to_string(), None),
                    move |this, _, cx| {
                        this.dm_menu.busy.remove(&key);
                        cx.notify();
                    },
                    cx,
                );
            }
        }
        cx.notify();
    }

    fn mark_dm_read(&mut self, channel: String, cx: &mut Context<Self>) {
        if self.unread.channel(&channel).unread == 0 || !self.dm_menu.reading.insert(channel.clone()) {
            return;
        }
        let checkpoint = self.unread.begin_read(&channel);
        let target = channel.clone();
        self.run_in_background(
            move |api| crate::rest::unread::acknowledge_dm_message(&api, &target, None),
            move |this, result, cx| {
                this.dm_menu.reading.remove(&channel);
                match result {
                    Ok(ack) => {
                        this.unread.finish_read(
                            &channel,
                            checkpoint,
                            ack.unread_count.unwrap_or(0).max(0) as u64,
                            ack.mention_count.unwrap_or(0).max(0) as u64,
                        );
                        if let Some(marker) = ack.last_read_message_id {
                            if let Some(dm) = this
                                .data_mut()
                                .and_then(|d| d.dms.iter_mut().find(|dm| dm.channel_id == channel))
                            {
                                if dm.last_read_message_id.as_ref().is_none_or(|old| {
                                    marker
                                        .parse::<u64>()
                                        .ok()
                                        .is_some_and(|next| old.parse::<u64>().ok().is_none_or(|old| next >= old))
                                }) {
                                    dm.last_read_message_id = Some(marker);
                                }
                            }
                        }
                    }
                    Err(_) => this.unread.rollback_read(&channel, checkpoint),
                }
                cx.notify();
            },
            cx,
        );
        cx.notify();
    }

    fn toggle_dm_card_pin(&mut self, channel: String, cx: &mut Context<Self>) {
        if self.dm_menu.pin_busy {
            return;
        }
        let Some(dm) = self.menu_dm(&channel) else {
            return;
        };
        self.dm_menu.pin_busy = true;
        let pinned = dm.pinned_at.as_ref().is_none_or(|at| at.is_empty());
        self.run_in_background(
            move |api| crate::rest::services::dm::pins::set_dm_pin(&api, &channel, pinned),
            move |this, result, cx| {
                this.dm_menu.pin_busy = false;
                if let Ok(pin) = result {
                    this.apply_dm_pin(pin);
                }
                cx.notify();
            },
            cx,
        );
    }

    pub(crate) fn apply_dm_pin(&mut self, pin: DMPinState) {
        if !pin.valid() {
            return;
        }
        if self
            .dm_menu
            .pins
            .get(&pin.channel_id)
            .is_some_and(|old| !pin.newer_than(Some(&old.pin_updated_at)))
        {
            return;
        }
        self.dm_menu.pins.insert(pin.channel_id.clone(), pin);
        self.merge_dm_pins();
    }

    pub(crate) fn merge_dm_pins(&mut self) {
        let pins = self.dm_menu.pins.clone();
        if let Some(data) = self.data_mut() {
            for dm in &mut data.dms {
                if let Some(pin) = pins
                    .get(&dm.channel_id)
                    .filter(|pin| pin.newer_than(dm.pin_updated_at.as_deref()))
                {
                    dm.pinned_at = pin.pinned_at.clone();
                    dm.pin_updated_at = Some(pin.pin_updated_at.clone());
                }
            }
        }
    }

    fn close_dm_card(&mut self, channel: String, leave: bool, cx: &mut Context<Self>) {
        let Some(dm) = self.menu_dm(&channel) else {
            self.dm_menu.leave = None;
            return;
        };
        if leave && (!dm.is_group || self.data().is_some_and(|d| dm.owner_id == Some(d.me.id))) {
            self.toast(ToastKind::Error, crate::i18n::tr("dm.ownerMustTransfer"), "", cx);
            return;
        }
        if !self.dm_menu.busy.insert(channel.clone()) {
            return;
        }
        let block = self.dm_menu.block_readd && self.dm_menu.leave.as_ref().is_some_and(|(id, _)| id == &channel);
        let target = channel.clone();
        self.run_in_background(
            move |api| {
                if leave {
                    let url = crate::chat::conversation_tools::leave_url(&target, block);
                    api.request_json::<serde_json::Value>(reqwest::Method::POST, &url, &serde_json::json!({})).map(|_| ())
                } else {
                    crate::rest::dm::close_dm(&api, &target).map(|_| ())
                }
            },
            move |this, result, cx| {
                this.dm_menu.busy.remove(&channel);
                if result.is_ok() {
                    this.remove_dm_card(&channel, cx);
                    if this.dm_menu.leave.as_ref().is_some_and(|(id, _)| id == &channel) {
                        this.dm_menu.leave = None;
                    }
                } else {
                    this.toast(ToastKind::Error, crate::i18n::tr("dm.operationFailed"), "", cx);
                }
                cx.notify();
            },
            cx,
        );
        cx.notify();
    }

    pub(crate) fn remove_dm_card(&mut self, channel: &str, cx: &mut Context<Self>) {
        if self.edit_group.as_ref().is_some_and(|editor| editor.channel == channel) { self.close_edit_group(cx); }
        self.forget_chat_suggestions(channel, cx);
        if self.dm_card_menu_open(channel) {
            self.open_menu = None;
        }
        if self.dm_menu.leave.as_ref().is_some_and(|(id, _)| id == channel) {
            self.dm_menu.leave = None;
        }
        let open = self
            .dm
            .as_ref()
            .and_then(|state| self.data()?.dms.get(state.index))
            .map(|dm| dm.channel_id.clone());
        if let Some(data) = self.data_mut() {
            data.dms.retain(|dm| dm.channel_id != channel);
        }
        self.nav.dm_reload_epoch = self.nav.dm_reload_epoch.wrapping_add(1);
        if self.nav.pending_dm.as_deref() == Some(channel) {
            self.nav.pending_dm = None;
        }
        self.unread.clear(channel);
        self.stores.reads.remove(channel);
        self.stores.new_message_markers.remove(channel);
        if open.as_deref() == Some(channel) {
            self.select(None, cx);
            self.nav.replace_current(crate::navigation::Route::Friends);
        } else if let Some(open) = open {
            if let Some(index) = self
                .data()
                .and_then(|data| data.dms.iter().position(|dm| dm.channel_id == open))
            {
                if let Some(state) = self.dm.as_mut() {
                    state.index = index;
                }
            }
        }
    }

    pub(crate) fn dm_card_dialog(&mut self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let (channel, name) = self.dm_menu.leave.clone()?;
        let busy = self.dm_menu.busy.contains(&channel);
        let view = cx.entity();
        Some(
            ConfirmDialog::new("dm-leave-confirm", crate::i18n::tr("groupDM.leaveGroupTitle"))
                .icon("icons/lucide-log-out.svg")
                .danger()
                .description(format!("{name} {}", crate::i18n::tr("groupDM.leaveConfirm")))
                .subject(name)
                .body(
                    gpui::div()
                        .text_size(gpui::px(13.0))
                        .text_color(crate::theme::Theme::text_muted())
                        .child(gpui::SharedString::from(crate::i18n::tr("groupDM.leaveGroupWarning")))
                        .child(gpui::div().id("dm-block-readd").debug_selector(|| "dm-block-readd".into()).mt(gpui::px(10.)).p(gpui::px(8.))
                            .rounded(gpui::px(8.)).bg(crate::theme::Theme::surface_inset())
                            .text_color(crate::theme::Theme::text_primary())
                            .flex().items_center().gap(gpui::px(6.))
                            .child(crate::ui::icon(crate::ui::action_icons::choice(self.dm_menu.block_readd), 16., crate::theme::Theme::text_secondary()))
                            .child(crate::i18n::tr("groupAccess.block"))
                            .when(busy, |row| row.opacity(0.55))
                            .when(!busy, |row| row.cursor_pointer().hover(|style| style.bg(crate::theme::Theme::interactive_hover()))
                                .on_click(cx.listener(|this, _, _, cx| {
                                this.dm_menu.block_readd = !this.dm_menu.block_readd;
                                cx.notify();
                            })))),
                )
                .confirm_label(crate::i18n::tr(if busy {
                    "dm.leaving"
                } else {
                    "groupDM.leaveGroupBtn"
                }))
                .cancel_label(crate::i18n::tr("common.cancel"))
                .loading(busy)
                .cancel_disabled(busy)
                .disabled_reason(crate::i18n::tr("auth.pleaseWait"))
                .on_dismiss(move |_, cx| {
                    view.update(cx, |this, cx| {
                        this.dismiss_dm_leave(cx);
                    });
                })
                .on_cancel(cx.listener(|this, _, _, cx| this.dismiss_dm_leave(cx)))
                .on_confirm(cx.listener(move |this, _, _, cx| this.close_dm_card(channel.clone(), true, cx)))
                .into_any_element(),
        )
    }

    fn dismiss_dm_leave(&mut self, cx: &mut Context<Self>) {
        if self
            .dm_menu
            .leave
            .as_ref()
            .is_some_and(|(id, _)| self.dm_menu.busy.contains(id))
        {
            return;
        }
        self.dm_menu.leave = None;
        cx.notify();
    }
}
