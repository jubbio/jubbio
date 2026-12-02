//! React `InviteServerDialog.tsx`: a fresh invite link is created on open, friends and other known people
//! get a "send invite" button, and the link's lifetime / use limit are edited in place.
use super::*;
use crate::theme::tw;
use crate::ui::icon;
use gpui::FontWeight;
use std::collections::HashSet;

const EXPIRES: [(Option<i64>, &str); 9] = [
    (Some(900), "invite.expires.15min"),
    (Some(1800), "invite.expires.30min"),
    (Some(3600), "invite.expires.1hour"),
    (Some(43200), "invite.expires.12hours"),
    (Some(86400), "invite.expires.1day"),
    (Some(604800), "invite.expires.7days"),
    (Some(2592000), "invite.expires.30days"),
    (Some(7776000), "invite.expires.90days"),
    (None, "invite.expires.never"),
];
const MAX_USES: [Option<i64>; 7] = [None, Some(1), Some(5), Some(10), Some(25), Some(50), Some(100)];

pub(super) struct ShareState {
    invite: Option<Invite>,
    loading: bool,
    updating: bool,
    expires_in: Option<i64>,
    max_uses: Option<i64>,
    advanced: bool,
    invited: HashSet<String>,
    copied: bool,
    search: Entity<TextInput>,
    request: u64,
}

struct Person {
    id: String,
    name: String,
    username: String,
    avatar: Option<String>,
}

impl HomeView {
    pub(super) fn ss_invite_share_open(&mut self, cx: &mut Context<Self>) {
        let Some(s) = self.server_settings.as_ref() else { return };
        let (guild, instance) = (s.guild_id.clone(), s.instance);
        let search = cx.new(|cx| TextInput::new(crate::i18n::tr("common.search"), false, cx));
        cx.subscribe(&search, |_, _, _: &Edited, cx| cx.notify()).detach();
        let request = crate::navigation::next_request_epoch();
        let Some(i) = self.server_settings.as_mut().and_then(|s| s.invites.as_mut()) else { return };
        i.share = Some(ShareState {
            invite: None,
            loading: true,
            updating: false,
            expires_in: None,
            max_uses: None,
            advanced: false,
            invited: HashSet::new(),
            copied: false,
            search,
            request,
        });
        let target = guild.clone();
        self.run_in_background(
            move |api| crate::rest::invites::create_guild_invite(&api, &target, None).map(|r| r.invite),
            move |this, result, cx| {
                let Some(share) = this
                    .server_settings
                    .as_mut()
                    .filter(|s| s.guild_id == guild && s.instance == instance)
                    .and_then(|s| s.invites.as_mut())
                    .and_then(|i| i.share.as_mut())
                    .filter(|share| share.request == request)
                else {
                    return;
                };
                share.loading = false;
                match result {
                    Ok(invite) => {
                        // the closest preset to the lifetime the server chose
                        share.expires_in = invite.expires_at.as_deref().and_then(|value| {
                            let left = chrono::DateTime::parse_from_rfc3339(value).ok()?.timestamp() - chrono::Utc::now().timestamp();
                            EXPIRES.iter().filter_map(|(secs, _)| *secs).min_by_key(|secs| (secs - left).abs())
                        });
                        share.max_uses = invite.max_uses.filter(|max| *max > 0);
                        share.invite = Some(invite);
                    }
                    Err(error) => this.toast(crate::auth::ToastKind::Error, &error.message, "", cx),
                }
                cx.notify();
            },
            cx,
        );
        cx.notify();
    }

    pub(super) fn ss_invite_share_close(&mut self, cx: &mut Context<Self>) -> bool {
        let Some(i) = self.server_settings.as_mut().and_then(|s| s.invites.as_mut()) else { return false };
        if i.share.as_ref().is_some_and(|share| share.loading) {
            return true;
        }
        let open = i.share.take().is_some();
        if open {
            cx.notify();
        }
        open
    }

    fn ss_invite_share_send(&mut self, user: String, cx: &mut Context<Self>) {
        let Some(s) = self.server_settings.as_ref() else { return };
        let (guild, instance) = (s.guild_id.clone(), s.instance);
        let Some(code) = s
            .invites
            .as_ref()
            .and_then(|i| i.share.as_ref())
            .and_then(|share| share.invite.as_ref())
            .map(|invite| invite.code.clone())
        else {
            return;
        };
        let target = guild.clone();
        let who = user.clone();
        self.run_in_background(
            move |api| {
                crate::rest::invites::send_guild_invite(
                    &api,
                    &target,
                    &who,
                    Some(&crate::rest::invites::SendInvitePayload { invite_code: Some(code) }),
                )
                .map(|_| ())
            },
            move |this, result, cx| {
                match result {
                    Ok(()) => {
                        if let Some(share) = this
                            .server_settings
                            .as_mut()
                            .filter(|s| s.guild_id == guild && s.instance == instance)
                            .and_then(|s| s.invites.as_mut())
                            .and_then(|i| i.share.as_mut())
                        {
                            share.invited.insert(user);
                        }
                    }
                    Err(error) => this.toast(crate::auth::ToastKind::Error, &error.message, "", cx),
                }
                cx.notify();
            },
            cx,
        );
    }

    /// `handleExpiresChange` / `handleMaxUsesChange`: the value shows at once, the PATCH follows.
    fn ss_invite_share_update(&mut self, expires: Option<Option<i64>>, max_uses: Option<Option<i64>>, cx: &mut Context<Self>) {
        let Some(s) = self.server_settings.as_ref() else { return };
        let (guild, instance) = (s.guild_id.clone(), s.instance);
        let Some(share) = self.server_settings.as_mut().and_then(|s| s.invites.as_mut()).and_then(|i| i.share.as_mut())
        else {
            return;
        };
        if let Some(value) = expires {
            share.expires_in = value;
        }
        if let Some(value) = max_uses {
            share.max_uses = value;
        }
        let Some(id) = share.invite.as_ref().map(|invite| invite.id.clone()) else {
            cx.notify();
            return;
        };
        share.updating = true;
        let payload = UpdateInvitePayload {
            max_uses: max_uses.map(|value| value.unwrap_or(0)),
            expires_at: expires.map(|value| {
                value.map(|secs| {
                    (chrono::Utc::now() + chrono::Duration::seconds(secs)).to_rfc3339_opts(chrono::SecondsFormat::Millis, true)
                })
            }),
        };
        let target = guild.clone();
        self.run_in_background(
            move |api| crate::rest::invites::update_guild_invite(&api, &target, &id, &payload).map(|_| ()),
            move |this, result, cx| {
                if let Some(share) = this
                    .server_settings
                    .as_mut()
                    .filter(|s| s.guild_id == guild && s.instance == instance)
                    .and_then(|s| s.invites.as_mut())
                    .and_then(|i| i.share.as_mut())
                {
                    share.updating = false;
                }
                if let Err(error) = result {
                    this.toast(crate::auth::ToastKind::Error, &error.message, "", cx);
                }
                cx.notify();
            },
            cx,
        );
        cx.notify();
    }

    fn ss_invite_share_copy(&mut self, cx: &mut Context<Self>) {
        let Some(code) = self
            .server_settings
            .as_ref()
            .and_then(|s| s.invites.as_ref())
            .and_then(|i| i.share.as_ref())
            .and_then(|share| share.invite.as_ref())
            .map(|invite| invite.code.clone())
        else {
            return;
        };
        cx.write_to_clipboard(gpui::ClipboardItem::new_string(format!("jubbio.net/{code}")));
        let instance = self.server_settings.as_ref().map_or(0, |s| s.instance);
        if let Some(share) = self.server_settings.as_mut().and_then(|s| s.invites.as_mut()).and_then(|i| i.share.as_mut()) {
            share.copied = true;
        }
        self.toast(crate::auth::ToastKind::Success, crate::i18n::tr("invite.linkCopied"), "", cx);
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(std::time::Duration::from_secs(2)).await;
            let _ = this.update(cx, |this, cx| {
                if let Some(share) = this
                    .server_settings
                    .as_mut()
                    .filter(|s| s.instance == instance)
                    .and_then(|s| s.invites.as_mut())
                    .and_then(|i| i.share.as_mut())
                {
                    share.copied = false;
                    cx.notify();
                }
            });
        })
        .detach();
        cx.notify();
    }

    /// Friends first, then people known from direct and group chats (`useFriendDirectory` + `useDMChannels`).
    fn ss_invite_people(&self) -> (Vec<Person>, Vec<Person>) {
        let Some(data) = self.data() else { return (Vec::new(), Vec::new()) };
        let me = data.me.id;
        let friends: Vec<Person> = data
            .friends
            .iter()
            .filter(|f| !f.is_blocked && f.friend_id != me)
            .map(|f| {
                let meta = &f.friend_metadata;
                Person {
                    id: f.friend_id.to_string(),
                    name: if meta.display_name.is_empty() { meta.username.clone() } else { meta.display_name.clone() },
                    username: meta.username.clone(),
                    avatar: meta.avatar_url.clone(),
                }
            })
            .collect();
        let friend_ids: HashSet<&str> = friends.iter().map(|p| p.id.as_str()).collect();
        let mut seen: HashSet<i64> = HashSet::new();
        let mut others = Vec::new();
        for dm in &data.dms {
            let people = if dm.is_group { dm.participants.iter().collect::<Vec<_>>() } else { dm.participant.iter().collect() };
            for p in people {
                if p.user_id == me || friend_ids.contains(p.user_id.to_string().as_str()) || !seen.insert(p.user_id) {
                    continue;
                }
                others.push(Person {
                    id: p.user_id.to_string(),
                    name: if p.display_name.is_empty() { p.username.clone() } else { p.display_name.clone() },
                    username: p.username.clone(),
                    avatar: p.avatar_url.clone().filter(|u| !u.is_empty()),
                });
            }
        }
        (friends, others)
    }

    pub(super) fn ss_invite_share_dialog(&mut self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let tr = crate::i18n::tr;
        let guild = self.server_settings.as_ref()?.guild_id.clone();
        let manage = self.resolved_guild_access(&guild).has(1 << 5);
        let (friends, others) = self.ss_invite_people();
        let share = self.server_settings.as_ref()?.invites.as_ref()?.share.as_ref()?;
        let query = share.search.read(cx).text().trim().to_lowercase();
        let search = share.search.clone();
        let (loading, updating, advanced, copied) = (share.loading, share.updating, share.advanced, share.copied);
        let (expires_in, max_uses) = (share.expires_in, share.max_uses);
        let invited = share.invited.clone();
        let link = share.invite.as_ref().map(|invite| format!("jubbio.net/{}", invite.code));
        let has_link = link.is_some();
        let keep = |p: &Person| query.is_empty() || p.name.to_lowercase().contains(&query) || p.username.to_lowercase().contains(&query);
        let friends: Vec<Person> = friends.into_iter().filter(keep).collect();
        let others: Vec<Person> = others.into_iter().filter(keep).collect();

        let mut list = div().flex().flex_col();
        let mut first = true;
        for (title_key, people) in [("sidebar.friends", friends), ("sidebar.others", others)] {
            if people.is_empty() {
                continue;
            }
            let _ = std::mem::replace(&mut first, false);
            list = list.child(
                div()
                    .px(px(12.0))
                    .py(px(8.0))
                    .border_t_1()
                    .border_color(Theme::border_subtle())
                    .bg(alpha(Theme::surface_inset(), 0.3))
                    .text_size(px(12.0))
                    .font(crate::theme::inter(FontWeight::MEDIUM))
                    .text_color(Theme::text_secondary())
                    .child(crate::i18n::tr(title_key)),
            );
            for person in people {
                let sent = invited.contains(&person.id);
                let id = person.id.clone();
                let picture = self.avatar(person.avatar.as_deref(), &person.name, 36.0, 12.0, cx);
                let status = self
                    .stores
                    .presence
                    .get(&person.id)
                    .map(|row| match row["status"].as_str() {
                        Some("online") => 1,
                        Some("idle") => 2,
                        Some("dnd") => 3,
                        _ => 0,
                    })
                    .unwrap_or(0);
                let button = div()
                    .id(SharedString::from(format!("ss-share-send-{}", person.id)))
                    .h(px(32.0))
                    .px(px(12.0))
                    .flex()
                    .items_center()
                    .rounded(px(6.0))
                    .text_size(px(12.0))
                    .font(crate::theme::inter(FontWeight::MEDIUM))
                    .child(tr(if sent { "invite.sent" } else { "invite.sendInvite" }));
                let button = if sent {
                    button.bg(gpui::rgb(0x10b981)).text_color(gpui::white()).opacity(0.5).cursor_not_allowed()
                } else if !has_link {
                    button.bg(Theme::accent_primary()).text_color(Theme::on_accent_button()).opacity(0.5).cursor_not_allowed()
                } else {
                    button
                        .bg(Theme::accent_primary())
                        .text_color(Theme::on_accent_button())
                        .cursor_pointer()
                        .hover(|s| s.bg(Theme::accent_primary_hover()))
                        .on_click(cx.listener(move |this, _, _, cx| this.ss_invite_share_send(id.clone(), cx)))
                };
                list = list.child(
                    div()
                        .id(SharedString::from(format!("ss-share-row-{}", person.id)))
                        .flex()
                        .items_center()
                        .gap(px(12.0))
                        .px(px(12.0))
                        .py(px(10.0))
                        .border_t_1()
                        .border_color(Theme::border_subtle())
                        .hover(|s| s.bg(Theme::interactive_muted()))
                        .child(
                            div().relative().size(px(36.0)).flex_none().child(picture).child(
                                div().absolute().bottom(px(-4.0)).right(px(-4.0)).child(crate::ui::presence::presence_badge(
                                    status,
                                    false,
                                    16.0,
                                    3.0,
                                    Theme::surface_raised(),
                                )),
                            ),
                        )
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .child(
                                    div()
                                        .truncate()
                                        .text_size(px(14.0))
                                        .font(crate::theme::inter(FontWeight::MEDIUM))
                                        .text_color(Theme::text_primary())
                                        .child(SharedString::from(person.name.clone())),
                                )
                                .child(
                                    div()
                                        .truncate()
                                        .text_size(px(12.0))
                                        .text_color(Theme::text_muted())
                                        .child(SharedString::from(format!("@{}", person.username))),
                                ),
                        )
                        .child(button),
                );
            }
        }
        let empty = first;
        let users = div()
            .id("ss-share-users")
            .max_h(px(288.0))
            .overflow_y_scroll()
            .rounded(px(10.0))
            .border_1()
            .border_color(Theme::border_subtle())
            .bg(alpha(Theme::surface_inset(), 0.3))
            .child(if empty {
                div()
                    .p(px(16.0))
                    .text_size(px(14.0))
                    .text_color(Theme::text_muted())
                    .flex()
                    .justify_center()
                    .child(if query.is_empty() { tr("invite.friendListEmpty") } else { crate::i18n::tr("common.noResults") })
                    .into_any_element()
            } else {
                list.into_any_element()
            });

        let label = |key: &'static str| {
            div()
                .text_size(px(12.0))
                .font(crate::theme::inter(FontWeight::MEDIUM))
                .text_color(Theme::text_muted())
                .child(tr(key))
        };
        let select_look = |select: Select| select.small().full_width();
        let mut expires_select = Select::new(
            "ss-share-expires",
            Some(SharedString::from(expires_in.map_or("never".to_owned(), |v| v.to_string()))),
        );
        for (value, key) in EXPIRES {
            expires_select = expires_select.option(value.map_or("never".to_owned(), |v| v.to_string()), tr(key));
        }
        let view = cx.entity();
        let expires_select = select_look(expires_select)
            .disabled(loading || updating)
            .on_change(move |value, _, cx| {
                let parsed = if value.as_ref() == "never" { None } else { value.parse::<i64>().ok() };
                view.update(cx, |this, cx| this.ss_invite_share_update(Some(parsed), None, cx))
            });
        let mut uses_select = Select::new(
            "ss-share-max-uses",
            Some(SharedString::from(max_uses.map_or("unlimited".to_owned(), |v| v.to_string()))),
        );
        for value in MAX_USES {
            let text = match value {
                None => tr("invite.maxUses.unlimited").to_owned(),
                Some(n) => crate::i18n::format("invite.maxUses.count", &[("count", &n.to_string())]),
            };
            uses_select = uses_select.option(value.map_or("unlimited".to_owned(), |v| v.to_string()), text);
        }
        let view = cx.entity();
        let uses_select = select_look(uses_select)
            .disabled(loading || updating)
            .on_change(move |value, _, cx| {
                let parsed = if value.as_ref() == "unlimited" { None } else { value.parse::<i64>().ok() };
                view.update(cx, |this, cx| this.ss_invite_share_update(None, Some(parsed), cx))
            });
        let expires_note = match expires_in {
            Some(secs) => {
                let text = EXPIRES.iter().find(|(v, _)| *v == Some(secs)).map(|(_, k)| tr(k)).unwrap_or_default();
                crate::i18n::format("invite.linkExpiresIn", &[("duration", text)])
            }
            None => tr("invite.linkNeverExpires").to_owned(),
        };
        let uses_note = match max_uses {
            Some(n) => crate::i18n::format("invite.linkMaxUses", &[("count", &n.to_string())]),
            None => tr("invite.linkUnlimitedUses").to_owned(),
        };
        let note = |text: String| div().px(px(2.0)).text_size(px(11.0)).text_color(Theme::text_muted()).child(SharedString::from(text));

        let mut footer = div()
            .px(px(20.0))
            .py(px(16.0))
            .border_t_1()
            .border_color(Theme::border_subtle())
            .bg(alpha(Theme::surface_base(), 0.5))
            .flex()
            .flex_col()
            .gap(px(6.0))
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(label("invite.inviteCode"))
                    .child(div().text_size(px(14.0)).text_color(Theme::text_muted()).child(tr("invite.inviteWithLink"))),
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
                            .h(px(40.0))
                            .px(px(12.0))
                            .flex()
                            .items_center()
                            .rounded(px(10.0))
                            .border_1()
                            .border_color(Theme::border_subtle())
                            .bg(alpha(Theme::surface_inset(), 0.3))
                            .overflow_hidden()
                            .text_size(px(12.0))
                            .text_color(if has_link { Theme::text_secondary() } else { Theme::text_muted() })
                            .child(div().truncate().child(SharedString::from(link.clone().unwrap_or_else(|| tr("invite.loading").to_owned())))),
                    )
                    .child({
                        let button = div()
                            .id("ss-share-copy")
                            .size(px(40.0))
                            .flex_none()
                            .flex()
                            .items_center()
                            .justify_center()
                            .rounded(px(10.0))
                            .border_1()
                            .border_color(Theme::border_subtle())
                            .bg(Theme::surface_inset())
                            .child(icon(
                                if copied { "icons/lucide-check.svg" } else { "icons/solar-copy-bold-duotone.svg" },
                                16.0,
                                if copied { tw::green_400() } else { Theme::text_secondary() },
                            ));
                        if has_link {
                            button
                                .cursor_pointer()
                                .hover(|s| s.bg(Theme::interactive_muted()))
                                .on_click(cx.listener(|this, _, _, cx| this.ss_invite_share_copy(cx)))
                        } else {
                            button.opacity(0.4).cursor_not_allowed()
                        }
                    }),
            );
        if manage {
            footer = footer.child(
                div()
                    .id("ss-share-advanced")
                    .mt(px(2.0))
                    .flex()
                    .items_center()
                    .gap(px(4.0))
                    .cursor_pointer()
                    .text_size(px(12.0))
                    .text_color(Theme::text_muted())
                    .hover(|s| s.text_color(Theme::text_secondary()))
                    .child(icon(
                        if advanced { "icons/lucide-chevron-up.svg" } else { "icons/lucide-chevron-down.svg" },
                        12.0,
                        Theme::text_muted(),
                    ))
                    .child(tr(if advanced { "invite.advancedOptions_hide" } else { "invite.advancedOptions_show" }))
                    .on_click(cx.listener(|this, _, _, cx| {
                        if let Some(share) =
                            this.server_settings.as_mut().and_then(|s| s.invites.as_mut()).and_then(|i| i.share.as_mut())
                        {
                            share.advanced = !share.advanced;
                            cx.notify();
                        }
                    })),
            );
            if advanced {
                footer = footer.child(
                    div()
                        .pt(px(4.0))
                        .flex()
                        .gap(px(8.0))
                        .child(div().flex_1().flex().flex_col().gap(px(4.0)).child(expires_select).child(note(expires_note)))
                        .child(div().flex_1().flex().flex_col().gap(px(4.0)).child(uses_select).child(note(uses_note)))
                        .when(updating, |row| {
                            row.child(div().pt(px(6.0)).child(crate::ui::spinner("ss-share-updating", 14.0, Theme::text_muted())))
                        }),
                );
            }
        }

        let close = cx.entity();
        Some(
            Dialog::new("ss-invite-share")
                .max_width(512.0)
                .on_dismiss(move |_, cx| {
                    close.update(cx, |this, cx| {
                        this.ss_invite_share_close(cx);
                    })
                })
                .child(
                    div()
                        .px(px(20.0))
                        .pt(px(20.0))
                        .pb(px(16.0))
                        .flex()
                        .flex_col()
                        .gap(px(6.0))
                        .child(crate::ui::dialog::dialog_title(tr("invite.title"), 18.0))
                        .child(crate::ui::dialog::dialog_description(tr("invite.description"), 14.0)),
                )
                .child(
                    div()
                        .px(px(20.0))
                        .pb(px(20.0))
                        .flex()
                        .flex_col()
                        .gap(px(12.0))
                        .child(label("invite.sendDirectInvite"))
                        .child(Field::new("ss-share-search", &search).icon("icons/solar-magnifer-bold.svg"))
                        .child(users),
                )
                .child(footer)
                .into_any_element(),
        )
    }
}
