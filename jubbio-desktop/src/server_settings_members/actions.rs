use super::*;
use crate::ui::ConfirmDialog;

impl HomeView {

    pub(super) fn ss_member_menu(
        &mut self,
        user: i64,
        at: gpui::Point<gpui::Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(state) = self.server_settings.as_ref() else {
            return;
        };
        let guild = state.guild_id.clone();
        let access = self.resolved_guild_access(&guild);
        // the web's menu opens with its "İşlemler" label over a separator
        let mut items = vec![
            crate::ui::MenuEntry::heading(crate::i18n::tr("serverSettings.members.actions")),
            crate::ui::MenuEntry::separator(),
            crate::ui::MenuEntry::item("moderate", crate::i18n::tr("serverSettings.members.memberModeration"))
                .icon("icons/solar-shield-bold-duotone.svg"),
        ];
        if access.has(1 << 1) {
            items.push(
                crate::ui::MenuEntry::item("kick", crate::i18n::tr("serverSettings.members.kickFromServer"))
                    .destructive()
                    .icon("icons/solar-user-minus-bold-duotone.svg"),
            );
        }
        self.show_menu(
            crate::menus::Owner::SettingsMember(guild, user),
            items,
            Vec::new(),
            at,
            window,
            cx,
        );
    }

    pub(crate) fn ss_member_menu_picked(&mut self, guild: &str, user: i64, action: &str, cx: &mut Context<Self>) {
        if !self.server_settings.as_ref().is_some_and(|s| s.guild_id == guild) {
            return;
        }
        match action {
            "moderate" => {
                // React passes the table row as the sheet's `member`
                let member = self
                    .server_settings
                    .as_ref()
                    .and_then(|s| s.members.as_ref())
                    .and_then(|ms| ms.members.as_ref())
                    .and_then(|rows| rows.iter().find(|m| m.user_id == user))
                    .map(|m| crate::chat::message_overlays::ModMember {
                        username: m.username.clone(),
                        display_name: m.display_name.clone().filter(|name| !name.is_empty()),
                        avatar_url: m.avatar_url.clone(),
                        is_owner: m.is_owner == Some(true),
                        is_timed_out: None,
                        roles: m.roles.as_ref().map(|roles| {
                            roles
                                .iter()
                                .map(|role| {
                                    (
                                        role.name.clone().unwrap_or_default(),
                                        role.color.as_deref().and_then(|c| c.parse::<u32>().ok()),
                                    )
                                })
                                .collect()
                        }),
                        joined_at: m.joined_at.clone(),
                    })
                    .unwrap_or_default();
                self.open_member_moderation(guild.into(), user, member, cx)
            }
            "kick" => self.ss_members_start_kick(vec![user], cx),
            _ => {}
        }
    }

    pub(super) fn ss_members_start_kick(&mut self, ids: Vec<i64>, cx: &mut Context<Self>) {
        let Some(state) = self.server_settings.as_ref() else {
            return;
        };
        if !self.resolved_guild_access(&state.guild_id).has(1 << 1) {
            return;
        }
        let Some(ms) = self.server_settings.as_mut().and_then(|s| s.members.as_mut()) else {
            return;
        };
        let rows = ms
            .members
            .as_ref()
            .into_iter()
            .flatten()
            .filter(|m| ids.contains(&m.user_id))
            .cloned()
            .collect::<Vec<_>>();
        if !rows.is_empty() {
            ms.kick = Some(rows);
            cx.notify();
        }
    }

    pub(crate) fn ss_members_close_dialog(&mut self, cx: &mut Context<Self>) {
        if let Some(ms) = self
            .server_settings
            .as_mut()
            .and_then(|s| s.members.as_mut())
            .filter(|m| !m.kicking)
        {
            ms.kick = None;
            ms.remove_role = None;
            cx.notify();
        }
    }

    fn ss_members_commit_kick(&mut self, cx: &mut Context<Self>) {
        let Some(state) = self.server_settings.as_ref() else {
            return;
        };
        let (guild, instance) = (state.guild_id.clone(), state.instance);
        if !self.resolved_guild_access(&guild).has(1 << 1) {
            return;
        }
        let Some(ms) = self
            .server_settings
            .as_mut()
            .and_then(|s| s.members.as_mut())
            .filter(|m| !m.kicking)
        else {
            return;
        };
        let Some(rows) = &ms.kick else { return };
        let ids = rows
            .iter()
            .filter(|m| m.is_owner != Some(true))
            .map(|m| m.user_id.to_string())
            .collect::<Vec<_>>();
        if ids.is_empty() || ids.len() > 10 {
            return;
        }
        ms.kicking = true;
        let target = guild.clone();
        self.run_in_background(
            move |api| crate::rest::guilds::bulk_kick_members(&api, &target, &ids),
            move |this, result, cx| {
                let Some(ms) = this
                    .server_settings
                    .as_mut()
                    .filter(|s| s.guild_id == guild && s.instance == instance)
                    .and_then(|s| s.members.as_mut())
                else {
                    return;
                };
                ms.kicking = false;
                match result {
                    Ok(_) => {
                        ms.kick = None;
                        ms.selected.clear();
                        this.ss_load_members_and_roles(guild, cx);
                    }
                    Err(error) => this.toast(crate::auth::ToastKind::Error, &error.message, "", cx),
                }
                cx.notify();
            },
            cx,
        );
        cx.notify();
    }

    pub(crate) fn ss_members_dialog(&mut self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let ms = self.server_settings.as_ref()?.members.as_ref()?;
        let rows = ms.kick.clone()?;
        let busy = ms.kicking;
        let single = rows.len() == 1;
        let kickable = rows.iter().filter(|m| m.is_owner != Some(true)).count();
        let has_owner = rows.iter().any(|m| m.is_owner == Some(true));
        let tr = crate::i18n::tr;
        let mut body = div().flex().flex_col().gap(px(12.0));
        for row in rows {
            body = body.child(
                div()
                    .p(px(12.0))
                    .rounded(px(8.0))
                    .bg(Theme::surface_overlay())
                    .child(SharedString::from(row.display_name.unwrap_or(row.username)))
                    .when(row.is_owner == Some(true), |d| {
                        d.child(icon(
                            "icons/solar-crown-bold-duotone.svg",
                            20.0,
                            crate::theme::tw::yellow_400(),
                        ))
                    }),
            );
        }
        body = body.child(
            div()
                .text_size(px(13.0))
                .text_color(Theme::danger())
                .child(tr("moderation.kickWarning")),
        );
        if has_owner {
            body = body.child(tr("moderation.ownerCannotBeKickedDesc"));
        }
        if kickable > 10 {
            body = body.child(tr("moderation.tooManySelectedDesc"));
        }
        let close = cx.entity();
        Some(
            ConfirmDialog::new(
                "ss-members-kick",
                tr(if single {
                    "moderation.singleKickTitle"
                } else {
                    "moderation.bulkKickTitle"
                }),
            )
            .description(tr(if single {
                "moderation.singleKickDesc"
            } else {
                "moderation.bulkKickDesc"
            }))
            .body(body)
            .danger()
            .icon("icons/solar-user-minus-bold-duotone.svg")
            .confirm_label(if single {
                tr("moderation.kickMemberBtn").to_owned()
            } else {
                crate::i18n::format("moderation.kickCount", &[("count", &kickable.to_string())])
            })
            .confirm_disabled(kickable == 0 || kickable > 10)
            .loading(busy)
            .cancel_disabled(busy)
            .on_dismiss(move |_, cx| close.update(cx, |this, cx| this.ss_members_close_dialog(cx)))
            .on_cancel(cx.listener(|this, _, _, cx| this.ss_members_close_dialog(cx)))
            .on_confirm(cx.listener(|this, _, _, cx| this.ss_members_commit_kick(cx)))
            .into_any_element(),
        )
    }

}
