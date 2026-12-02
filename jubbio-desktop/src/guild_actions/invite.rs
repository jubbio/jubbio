use super::{HomeView, Modal};
use crate::{
    i18n::tr,
    input::{Edited, TextInput},
    theme::Theme,
    ui::{Btn, BtnKind, Dialog, Field, MenuEntry},
};
use gpui::{div, prelude::*, px, AnyElement, ClipboardItem, Context, Entity, SharedString};
use std::collections::{HashMap, HashSet};

pub(super) struct Invite {
    pub guild: String,
    search: Entity<TextInput>,
    link: Option<crate::rest::invites::Invite>,
    busy: bool,
    advanced: bool,
    sending: HashSet<i64>,
    sent: HashSet<i64>,
    expires: i64,
    uses: i64,
}
const EXPIRIES: &[(i64, &str)] = &[
    (900, "invite.expires.15min"),
    (1800, "invite.expires.30min"),
    (3600, "invite.expires.1hour"),
    (43200, "invite.expires.12hours"),
    (86400, "invite.expires.1day"),
    (604800, "invite.expires.7days"),
    (2592000, "invite.expires.30days"),
    (7776000, "invite.expires.90days"),
    (0, "invite.expires.never"),
];

impl HomeView {
    pub(crate) fn open_guild_invite(&mut self, guild: String, cx: &mut Context<Self>) {
        if !self.resolved_guild_access(&guild).can_invite() {
            return;
        }
        self.close_guild_action(cx);
        let search = cx.new(|cx| TextInput::new(crate::i18n::tr("common.search"), false, cx));
        cx.subscribe(&search, |_, _, _: &Edited, cx| cx.notify()).detach();
        self.guild_actions.modal = Some(Modal::Invite(Invite {
            guild,
            search,
            link: None,
            busy: false,
            advanced: false,
            sending: HashSet::new(),
            sent: HashSet::new(),
            expires: 0,
            uses: 0,
        }));
        self.create_guild_invite(cx);
    }
    fn create_guild_invite(&mut self, cx: &mut Context<Self>) {
        let Some(Modal::Invite(state)) = self.guild_actions.modal.as_mut() else {
            return;
        };
        if state.busy {
            return;
        }
        state.busy = true;
        let guild = state.guild.clone();
        let serial = self.guild_actions.serial;
        self.run_in_background(
            move |api| crate::rest::invites::create_guild_invite(&api, &guild, None),
            move |this, result, cx| {
                if this.guild_actions.serial != serial {
                    return;
                }
                let Some(Modal::Invite(state)) = this.guild_actions.modal.as_mut() else {
                    return;
                };
                state.busy = false;
                if let Ok(reply) = result {
                    state.uses = reply.invite.max_uses.unwrap_or(0);
                    state.expires = reply
                        .invite
                        .expires_at
                        .as_deref()
                        .and_then(|date| chrono::DateTime::parse_from_rfc3339(date).ok())
                        .map(|date| {
                            let remaining = date.timestamp() - chrono::Utc::now().timestamp();
                            EXPIRIES
                                .iter()
                                .filter(|(value, _)| *value > 0)
                                .min_by_key(|(value, _)| (value - remaining).abs())
                                .map_or(0, |(value, _)| *value)
                        })
                        .unwrap_or(0);
                    state.link = Some(reply.invite);
                }
                cx.notify();
            },
            cx,
        );
        cx.notify();
    }
    fn send_guild_invite_to(&mut self, user: i64, cx: &mut Context<Self>) {
        let Some(Modal::Invite(state)) = self.guild_actions.modal.as_ref() else {
            return;
        };
        if !self.resolved_guild_access(&state.guild).can_invite() {
            return;
        }
        let Some(Modal::Invite(state)) = self.guild_actions.modal.as_mut() else {
            return;
        };
        if state.sending.contains(&user) || state.sent.contains(&user) {
            return;
        }
        let Some(link) = state.link.as_ref() else { return };
        let payload = crate::rest::invites::SendInvitePayload {
            invite_code: Some(link.code.clone()),
        };
        let guild = state.guild.clone();
        let serial = self.guild_actions.serial;
        state.sending.insert(user);
        self.run_in_background(
            move |api| crate::rest::invites::send_guild_invite(&api, &guild, &user.to_string(), Some(&payload)),
            move |this, result, cx| {
                if this.guild_actions.serial != serial {
                    return;
                }
                if let Some(Modal::Invite(state)) = this.guild_actions.modal.as_mut() {
                    state.sending.remove(&user);
                    if result.is_ok() {
                        state.sent.insert(user);
                    }
                    cx.notify();
                }
            },
            cx,
        );
        cx.notify();
    }
    pub(crate) fn guild_invite_option(&mut self, action: &str, cx: &mut Context<Self>) {
        let Some(Modal::Invite(state)) = self.guild_actions.modal.as_ref() else {
            return;
        };
        let access = self.resolved_guild_access(&state.guild);
        if !access.can_applications() {
            return;
        }
        let Some(Modal::Invite(state)) = self.guild_actions.modal.as_mut() else {
            return;
        };
        if state.busy {
            return;
        }
        let Some(invite) = &state.link else { return };
        let mut payload = crate::rest::invites::UpdateInvitePayload::default();
        let old = (state.expires, state.uses);
        if let Some(seconds) = action
            .strip_prefix("expires:")
            .and_then(|v| v.parse::<i64>().ok())
            .filter(|v| EXPIRIES.iter().any(|(n, _)| n == v))
        {
            state.expires = seconds;
            payload.expires_at = Some((seconds > 0).then(|| {
                (chrono::Utc::now() + chrono::Duration::seconds(seconds))
                    .to_rfc3339_opts(chrono::SecondsFormat::Millis, true)
            }));
        } else if let Some(uses) = action
            .strip_prefix("uses:")
            .and_then(|v| v.parse::<i64>().ok())
            .filter(|v| [0, 1, 5, 10, 25, 50, 100].contains(v))
        {
            state.uses = uses;
            payload.max_uses = Some(uses);
        } else {
            return;
        }
        let guild = state.guild.clone();
        let id = invite.id.clone();
        let serial = self.guild_actions.serial;
        state.busy = true;
        self.run_in_background(
            move |api| crate::rest::invites::update_guild_invite(&api, &guild, &id, &payload),
            move |this, result, cx| {
                if this.guild_actions.serial != serial {
                    return;
                }
                if let Some(Modal::Invite(state)) = this.guild_actions.modal.as_mut() {
                    state.busy = false;
                    if let Ok(reply) = result {
                        state.link = Some(reply.invite);
                    } else {
                        (state.expires, state.uses) = old;
                    }
                    cx.notify();
                }
            },
            cx,
        );
        cx.notify();
    }
    pub(super) fn guild_invite_view(&mut self, cx: &mut Context<Self>) -> AnyElement {
        use crate::ui::dialog::{dialog_description, dialog_header, dialog_title};
        let Some(Modal::Invite(state)) = self.guild_actions.modal.as_ref() else {
            return div().into_any_element();
        };
        let query = state.search.read(cx).text().trim().to_lowercase();
        let guild = state.guild.clone();
        let search = state.search.clone();
        let busy = state.busy;
        let advanced = state.advanced;
        let (expires, uses) = (state.expires, state.uses);
        let code = state.link.as_ref().map(|i| i.code.clone());
        let ready = code.is_some();
        let sending = state.sending.clone();
        let sent = state.sent.clone();
        let can_manage = self.resolved_guild_access(&guild).can_applications();
        let mut people = HashMap::<i64, (String, String, Option<String>, bool)>::new();
        if let Some(data) = self.data() {
            for f in data
                .friends
                .iter()
                .filter(|f| !f.is_blocked && !f.is_blocked_by && f.friend_id != data.me.id)
            {
                let m = &f.friend_metadata;
                people.insert(
                    f.friend_id,
                    (m.display_name.clone(), m.username.clone(), m.avatar_url.clone(), true),
                );
            }
            for dm in &data.dms {
                for p in dm
                    .participant
                    .iter()
                    .chain(dm.participants.iter())
                    .filter(|p| p.user_id != data.me.id)
                {
                    people
                        .entry(p.user_id)
                        .or_insert_with(|| (p.display_name.clone(), p.username.clone(), p.avatar_url.clone(), false));
                }
            }
        }
        let mut people: Vec<_> = people
            .into_iter()
            .filter(|(_, (name, user, _, _))| {
                query.is_empty() || name.to_lowercase().contains(&query) || user.to_lowercase().contains(&query)
            })
            .collect();
        people.sort_by(|a, b| b.1 .3.cmp(&a.1 .3).then_with(|| a.1 .0.cmp(&b.1 .0)));
        let mut rows = div()
            .id("invite-people")
            .max_h(px(252.0))
            .overflow_y_scroll()
            .flex()
            .flex_col()
            .gap(px(4.0));
        let mut previous = None;
        for (id, (name, user, avatar, friend)) in people {
            if previous != Some(friend) {
                rows = rows.child(
                    div()
                        .py(px(6.0))
                        .text_size(px(12.0))
                        .text_color(Theme::text_secondary())
                        .child(tr(if friend { "sidebar.friends" } else { "sidebar.others" })),
                );
                previous = Some(friend);
            }
            let display = if name.is_empty() { user.clone() } else { name };
            let face = self.avatar(avatar.as_deref(), &display, 32.0, 12.0, cx);
            rows = rows.child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(12.0))
                    .py(px(6.0))
                    .child(face)
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .flex_col()
                            .child(div().truncate().text_size(px(13.0)).child(SharedString::from(display)))
                            .child(
                                div()
                                    .truncate()
                                    .text_size(px(12.0))
                                    .text_color(Theme::text_tertiary())
                                    .child(SharedString::from(format!("@{user}"))),
                            ),
                    )
                    .child(
                        div().w(px(92.0)).flex_none().child(
                            Btn::new(
                                SharedString::from(format!("invite-user-{id}")),
                                tr(if sent.contains(&id) {
                                    "invite.sent"
                                } else {
                                    "invite.sendInvite"
                                }),
                            )
                            .kind(BtnKind::Outline)
                            .loading(sending.contains(&id))
                            .disabled(!ready || sent.contains(&id))
                            .disabled_reason(tr(if ready { "invite.sent" } else { "invite.loading" }))
                            .on_click(cx.listener(move |this, _, _, cx| this.send_guild_invite_to(id, cx))),
                        ),
                    ),
            );
        }
        if previous.is_none() {
            rows = rows.child(
                div()
                    .py(px(16.0))
                    .text_center()
                    .text_size(px(13.0))
                    .text_color(Theme::text_tertiary())
                    .child(tr(if query.is_empty() {
                        "invite.friendListEmpty"
                    } else {
                        "common.noResults"
                    })),
            );
        }
        let mut body = div()
            .id("guild-invite-content")
            .max_h(px((self.viewport_h - 160.0).max(100.0)))
            .overflow_y_scroll()
            .px(px(24.0))
            .pb(px(24.0))
            .flex()
            .flex_col()
            .gap(px(16.0))
            .child(
                Field::new("guild-invite-search", &search)
                    .label(tr("invite.sendDirectInvite"))
                    .box_height(36.0),
            )
            .child(rows)
            .child(
                div()
                    .border_t_1()
                    .border_color(Theme::border_subtle())
                    .pt(px(16.0))
                    .text_size(px(12.0))
                    .text_color(Theme::text_tertiary())
                    .child(tr("invite.inviteCode")),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.0))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .p(px(10.0))
                            .rounded(px(6.0))
                            .bg(Theme::surface_inset())
                            .text_size(px(13.0))
                            .truncate()
                            .child(SharedString::from(
                                code.as_ref()
                                    .map(|code| format!("https://jubbio.com/invite/{code}"))
                                    .unwrap_or_else(|| tr("invite.loading").to_owned()),
                            )),
                    )
                    .child(
                        div().w(px(86.0)).child(
                            Btn::new(
                                "guild-invite-copy",
                                tr(if ready { "common.copy" } else { "common.retry" }),
                            )
                            .kind(BtnKind::Secondary)
                            .loading(busy)
                            .on_click(cx.listener(move |this, _, _, cx| {
                                if let Some(code) = &code {
                                    cx.write_to_clipboard(ClipboardItem::new_string(format!(
                                        "https://jubbio.com/invite/{code}"
                                    )));
                                } else {
                                    this.create_guild_invite(cx);
                                }
                            })),
                        ),
                    ),
            );
        if can_manage {
            body = body.child(
                div()
                    .id("invite-advanced-toggle")
                    .cursor_pointer()
                    .text_size(px(12.0))
                    .text_color(Theme::text_tertiary())
                    .child(tr(if advanced {
                        "invite.advancedOptions_hide"
                    } else {
                        "invite.advancedOptions_show"
                    }))
                    .on_click(cx.listener(|this, _, _, cx| {
                        if let Some(Modal::Invite(state)) = this.guild_actions.modal.as_mut() {
                            state.advanced = !state.advanced;
                        }
                        cx.notify();
                    })),
            );
            if advanced {
                let expiry_label = EXPIRIES
                    .iter()
                    .find(|(n, _)| *n == expires)
                    .map_or(tr("invite.expires.never"), |(_, key)| tr(key));
                let uses_label = if uses == 0 {
                    tr("invite.maxUses.unlimited").to_owned()
                } else {
                    crate::i18n::format("invite.maxUses.count", &[("count", &uses.to_string())])
                };
                body = body.child(
                    div().flex().gap(px(8.0)).children(
                        [("expires", expiry_label.to_owned()), ("uses", uses_label)]
                            .into_iter()
                            .map(|(kind, label)| {
                                div()
                                    .id(SharedString::from(format!("invite-select-{kind}")))
                                    .flex_1()
                                    .min_w_0()
                                    .p(px(8.0))
                                    .rounded(px(6.0))
                                    .border_1()
                                    .border_color(Theme::border_subtle())
                                    .bg(Theme::surface_inset())
                                    .text_size(px(12.0))
                                    .cursor_pointer()
                                    .child(label)
                                    .on_click(cx.listener(move |this, event: &gpui::ClickEvent, window, cx| {
                                        let Some(Modal::Invite(state)) = this.guild_actions.modal.as_ref() else {
                                            return;
                                        };
                                        if state.busy || state.link.is_none() {
                                            return;
                                        }
                                        let entries = if kind == "expires" {
                                            EXPIRIES
                                                .iter()
                                                .map(|(value, key)| {
                                                    MenuEntry::item(format!("expires:{value}"), tr(key))
                                                })
                                                .collect()
                                        } else {
                                            [0, 1, 5, 10, 25, 50, 100]
                                                .into_iter()
                                                .map(|value| {
                                                    MenuEntry::item(
                                                        format!("uses:{value}"),
                                                        if value == 0 {
                                                            tr("invite.maxUses.unlimited").to_owned()
                                                        } else {
                                                            crate::i18n::format(
                                                                "invite.maxUses.count",
                                                                &[("count", &value.to_string())],
                                                            )
                                                        },
                                                    )
                                                })
                                                .collect()
                                        };
                                        this.show_menu(
                                            crate::menus::Owner::GuildInvite,
                                            entries,
                                            Vec::new(),
                                            event.position(),
                                            window,
                                            cx,
                                        );
                                    }))
                            }),
                    ),
                );
            }
        }
        Dialog::new("guild-invite-dialog")
            .plain()
            .max_width(512.0)
            .dismiss_on_click()
            .on_dismiss({
                let view = cx.entity();
                move |_, cx| view.update(cx, |this, cx| this.close_guild_action(cx))
            })
            .child(
                dialog_header()
                    .gap(px(6.0))
                    .child(dialog_title(tr("invite.title"), 18.0))
                    .child(dialog_description(tr("invite.description"), 14.0)),
            )
            .child(body)
            .into_any_element()
    }
}
