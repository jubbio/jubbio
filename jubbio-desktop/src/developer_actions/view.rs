use super::*;
use crate::guild_admin_tools::{column, field, note, row};

fn section(key: &'static str) -> gpui::Div {
    let glyph = match key {
        "appTeam.members" => Some("icons/solar-users-group-rounded-bold-duotone.svg"),
        "appTeam.verify" => Some("icons/solar-verified-check-bold.svg"),
        "appTeam.transfer" | "appTeam.incoming" => Some("icons/solar-lock-keyhole-bold-duotone.svg"),
        "botInstall.settings" => Some("icons/solar-settings-bold-duotone.svg"),
        _ => None,
    };
    column()
        .min_w_0()
        .p(px(16.))
        .rounded(px(12.))
        .border_1()
        .border_color(Theme::border_default())
        .child(
            row()
                .text_size(px(14.))
                .font(crate::theme::inter(gpui::FontWeight::SEMIBOLD))
                .text_color(Theme::text_primary())
                .when_some(glyph, |line, path| {
                    line.child(crate::ui::icon(path, 16., Theme::text_tertiary()))
                })
                .child(tr(key)),
        )
}
fn button(id: impl Into<SharedString>, label: impl Into<SharedString>, active: bool) -> gpui::Stateful<gpui::Div> {
    let id: SharedString = id.into();
    div()
        .id(id.clone())
        .debug_selector(move || id.to_string())
        .px(px(10.))
        .py(px(7.))
        .rounded(px(8.))
        .text_size(px(13.))
        .line_height(px(18.))
        .bg(if active {
            Theme::accent_primary()
        } else {
            Theme::surface_overlay()
        })
        .text_color(if active {
            Theme::text_on_accent()
        } else {
            Theme::text_primary()
        })
        .child(label.into())
}
fn url(id: impl Into<SharedString>, label: &'static str, destination: &'static str) -> AnyElement {
    button(id, tr(label), false)
        .cursor_pointer()
        .hover(|s| s.opacity(0.82))
        .on_click(move |_, _, cx| cx.open_url(destination))
        .into_any_element()
}
fn rights_text(bits: Rights) -> String {
    RIGHTS
        .into_iter()
        .zip(bits)
        .filter_map(|(k, enabled)| enabled.then(|| tr(k)))
        .collect::<Vec<_>>()
        .join(" · ")
}
fn offer_info(offer: &Offer) -> gpui::Div {
    let date = crate::dates::date_time(&offer.expires.with_timezone(&Local), crate::dates::DateStyle::Medium);
    note(format!(
        "@{} · {} · {}",
        offer.name,
        offer.other,
        translate("appTeam.expires", &[("date", &date)])
    ))
}

impl HomeView {
    pub(crate) fn developer_apps_button(&self, cx: &mut Context<Self>) -> AnyElement {
        button("dev-index", tr("developer.apps.title"), false)
            .when(self.developer_scope().is_some(), |b| {
                b.cursor_pointer()
                    .hover(|s| s.bg(Theme::surface_raised()))
                    .on_click(cx.listener(|this, _, _, cx| this.developer_click(None, Click::Index(1), cx)))
            })
            .when(!self.tools_online(), |b| b.opacity(0.5))
            .into_any_element()
    }

    pub(crate) fn developer_console(&mut self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let scope = self.developer_scope();
        if let Some(state) = self.settings.as_mut() {
            if state
                .developer_actions
                .as_ref()
                .is_some_and(|console| Some(console.scope) != scope)
            {
                state.developer_actions = None;
            }
        }
        let ui = self.settings.as_ref()?.developer_actions.as_ref()?;
        let mut panel = section("developer.portalTitle").child(
            row()
                .child(url("developer-portal", "developer.portalTitle", PORTAL))
                .child(url("developer-channel-docs", "developer.documentation", CHANNEL_GUIDE)),
        );
        let mut bar = row();
        if ui.editor.is_some() && ui.confirm.is_none() && !ui.busy {
            let page = ui.index.as_ref().map_or(1, |i| i.page);
            bar = bar.child(ui.control("dev-back", tr("common.back"), Click::Index(page), true, false, cx));
        }
        bar = bar.child(ui.control("dev-close", tr("common.close"), Click::Close, true, false, cx));
        panel = panel.child(bar);
        panel = if ui.busy {
            panel.child(note(tr("appTeam.loading")))
        } else if ui.error {
            panel
                .child(note(tr("appTeam.failed")).text_color(Theme::status_warning()))
                .child(row().child(ui.control("dev-retry", tr("appTeam.retry"), Click::Index(1), true, false, cx)))
        } else if let Some(pending) = &ui.confirm {
            panel.child(ui.confirmation(pending, cx))
        } else {
            if ui.saved {
                panel = panel.child(note(tr("appTeam.saved")).text_color(Theme::status_success()));
            }
            if ui.write_failed {
                panel = panel.child(note(tr("appTeam.failed")).text_color(Theme::danger()));
            }
            if ui.transfer_changed {
                panel = panel.child(
                    note(tr("appTeam.failed"))
                        .text_color(Theme::status_warning())
                        .debug_selector(|| "dev-transfer-changed".into()),
                );
            }
            if let Some(editor) = &ui.editor {
                panel.child(ui.team(editor, cx))
            } else if let Some(index) = &ui.index {
                panel.child(ui.list(index, cx))
            } else {
                panel
            }
        };
        Some(panel.into_any_element())
    }
}

impl Console {
    fn control(
        &self,
        id: impl Into<SharedString>,
        label: impl Into<SharedString>,
        click: Click,
        enabled: bool,
        active: bool,
        cx: &mut Context<HomeView>,
    ) -> AnyElement {
        let source = (self.scope, self.request);
        button(id, label, active)
            .when(matches!(&click, Click::Right(_) | Click::Target(_)), |b| {
                let ink = if active {
                    Theme::text_on_accent()
                } else {
                    Theme::text_primary()
                };
                b.flex().items_center().gap(px(6.)).child(crate::ui::icon(
                    crate::ui::action_icons::choice(active),
                    15.,
                    ink,
                ))
            })
            .when(enabled, |b| {
                b.cursor_pointer()
                    .hover(|s| s.opacity(0.82))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        cx.stop_propagation();
                        this.developer_click(Some(source), click.clone(), cx);
                    }))
            })
            .when(!enabled, |b| b.opacity(0.5))
            .into_any_element()
    }
    fn preview(
        &self,
        id: impl Into<SharedString>,
        label: &'static str,
        change: Change,
        cx: &mut Context<HomeView>,
    ) -> AnyElement {
        let enabled = self.valid(&change);
        self.control(id, tr(label), Click::Preview(change), enabled, false, cx)
    }

    fn list(&self, index: &Index, cx: &mut Context<HomeView>) -> AnyElement {
        let mut body = column();
        if !index.incoming.is_empty() {
            let mut inbox = section("appTeam.incoming");
            for row_data in &index.incoming {
                let id = row_data.app;
                let offer = &row_data.offer;
                let change = |accept| Change::Reply {
                    app: id,
                    key: offer.key.clone(),
                    accept,
                };
                inbox = inbox.child(
                    column()
                        .gap(px(5.))
                        .child(format!("{} · {}", row_data.title, id))
                        .child(offer_info(offer))
                        .child(
                            row()
                                .child(self.preview(format!("offer-review-{id}"), "appTeam.accept", change(true), cx))
                                .child(self.preview(
                                    format!("offer-decline-{id}"),
                                    "appTeam.decline",
                                    change(false),
                                    cx,
                                )),
                        ),
                );
            }
            body = body.child(inbox);
        }
        let mut apps = section("developer.apps.title");
        if index.apps.is_empty() {
            apps = apps.child(note(tr("developer.apps.noApps")));
        }
        for app in &index.apps {
            let id = app.id;
            let mut item = row().child(
                column()
                    .flex_1()
                    .min_w_0()
                    .gap(px(3.))
                    .child(format!("{} · {id}", app.name))
                    .child(note(tr(if app.owner { "appTeam.owner" } else { "appTeam.member" }))),
            );
            if app.owner {
                item = item.child(self.control(
                    format!("dev-team-{id}"),
                    tr("appTeam.title"),
                    Click::Open(id),
                    true,
                    false,
                    cx,
                ));
            } else {
                item = item.child(
                    button(format!("dev-member-portal-{id}"), tr("developer.portalTitle"), false)
                        .cursor_pointer()
                        .hover(|s| s.opacity(0.82))
                        .on_click(move |_, _, cx| cx.open_url(&format!("{PORTAL}/{id}"))),
                );
            }
            apps = apps.child(item);
        }
        let mut links = row();
        if index.page > 1 {
            links = links.child(self.control(
                "dev-prev",
                tr("appTeam.prev"),
                Click::Index(index.page - 1),
                true,
                false,
                cx,
            ));
        }
        if index.next {
            links = links.child(self.control(
                "dev-next",
                tr("appTeam.next"),
                Click::Index(index.page + 1),
                true,
                false,
                cx,
            ));
        }
        body.child(apps.child(links)).into_any_element()
    }

    fn team(&self, e: &Editor, cx: &mut Context<HomeView>) -> AnyElement {
        let team = &e.team;
        let Some(app) = self.index.as_ref().and_then(|i| i.owner(team.app)) else {
            return note(tr("appTeam.failed")).into_any_element();
        };
        let mut body = column()
            .child(div().truncate().child(format!("{} · {}", app.name, app.id)))
            .child(note(tr("appTeam.subtitle")));
        let mut members = section("appTeam.members").child(note(tr("appTeam.ownerHint")));
        if team.editable {
            let mut flags = row().items_start();
            let hints = ["appTeam.settingsHint", "appTeam.commandsHint", "appTeam.publishingHint"];
            for (i, key) in RIGHTS.into_iter().enumerate() {
                let selected = e.rights[i];
                let text = tr(key);
                flags = flags.child(
                    column()
                        .flex_1()
                        .min_w(px(128.))
                        .gap(px(5.))
                        .child(self.control(format!("dev-right-{i}"), text, Click::Right(i), true, selected, cx))
                        .child(note(tr(hints[i])).text_size(px(12.)).text_color(Theme::text_tertiary())),
                );
            }
            let member = e.member.read(cx).text().trim();
            let has_id = !member.is_empty();
            let id = user(member).unwrap_or_default();
            let change = Change::Rights(id, e.rights);
            let enabled = e.rights != NONE && self.valid(&change);
            members = members
                .child(note(tr("appTeam.userId")))
                .child(field(&e.member).debug_selector(|| "dev-member-id".into()))
                .when(has_id && id == 0, |panel| {
                    panel.child(note(tr("appTeam.invalidId")).text_color(Theme::danger()))
                })
                .child(flags)
                .child(
                    row()
                        .justify_end()
                        .when(has_id || e.rights != NONE, |actions| {
                            actions.child(self.control(
                                "dev-reset-member",
                                tr("common.cancel"),
                                Click::ResetMember,
                                true,
                                false,
                                cx,
                            ))
                        })
                        .child(self.control(
                            "dev-grant",
                            tr("appTeam.grant"),
                            Click::Preview(change),
                            enabled,
                            true,
                            cx,
                        )),
                );
        }
        for member in &team.members {
            let id = member.id;
            let mut actions = row();
            if team.editable {
                actions = actions.child(self.control(
                    format!("dev-edit-{id}"),
                    tr("appTeam.edit"),
                    Click::Edit(id),
                    true,
                    false,
                    cx,
                ));
            }
            actions = actions.child(self.preview(
                format!("dev-remove-{id}"),
                "appTeam.remove",
                Change::Rights(id, NONE),
                cx,
            ));
            members = members.child(
                row()
                    .child(
                        div()
                            .flex_none()
                            .size(px(36.))
                            .rounded_full()
                            .bg(Theme::surface_overlay())
                            .flex()
                            .items_center()
                            .justify_center()
                            .child(member.name.chars().next().unwrap_or('?').to_uppercase().to_string()),
                    )
                    .child(
                        column()
                            .flex_1()
                            .min_w(px(120.))
                            .gap(px(4.))
                            .child(div().truncate().child(format!("@{} · {id}", member.name)))
                            .child(note(rights_text(member.rights))),
                    )
                    .child(actions),
            );
        }
        body = body.child(members);
        if team.can_verify {
            body = body.child(self.verification(e, cx));
        }
        if team.targets_path().is_some() {
            body = body.child(self.install_targets(e, cx));
        }
        if team.editable || team.outgoing.is_some() {
            let mut transfer = section("appTeam.transfer").child(
                note(tr("appTeam.warn"))
                    .p(px(12.))
                    .rounded(px(10.))
                    .bg(crate::theme::alpha(Theme::status_warning(), 0.08)),
            );
            if let Some(offer) = &team.outgoing {
                let recipient = offer.other;
                transfer = transfer
                    .child(offer_info(offer).debug_selector(move || format!("dev-outgoing-{recipient}")))
                    .child(row().child(self.preview(
                        "dev-withdraw",
                        "appTeam.cancel",
                        Change::Cancel(offer.key.clone()),
                        cx,
                    )));
            } else {
                let recipient = e.recipient.read(cx).text().trim();
                let id = user(recipient).unwrap_or_default();
                transfer = transfer
                    .child(note(tr("appTeam.recipient")))
                    .child(field(&e.recipient).debug_selector(|| "dev-recipient".into()))
                    .when(!recipient.is_empty() && id == 0, |panel| {
                        panel.child(note(tr("appTeam.invalidId")).text_color(Theme::danger()))
                    })
                    .child(row().child(self.preview("dev-offer", "appTeam.offer", Change::Offer(id), cx)));
            }
            body = body.child(transfer);
        }
        body.into_any_element()
    }

    fn verification(&self, e: &Editor, cx: &mut Context<HomeView>) -> AnyElement {
        let mut panel = section("appTeam.verify").child(note(tr("appTeam.meaning")));
        if let Some(status) = e.team.verification {
            let color = match status {
                Verification::Pending => Theme::status_warning(),
                Verification::Verified => Theme::status_success(),
                Verification::Rejected => Theme::danger(),
            };
            panel = panel.child(
                row()
                    .child(
                        note(tr(status.label()))
                            .debug_selector(|| "dev-verification-status".into())
                            .text_color(color)
                            .bg(crate::theme::alpha(color, 0.1))
                            .rounded_full()
                            .px(px(10.))
                            .py(px(4.)),
                    )
                    .when_some(e.team.reason.clone(), |line, reason| line.child(note(reason))),
            );
        }
        panel = panel.child(
            note(tr("appTeam.conditions"))
                .text_size(px(12.))
                .text_color(Theme::text_tertiary()),
        );
        if e.team.accepts_brief() {
            let brief = e.brief.read(cx).text().trim().to_owned();
            let change = Change::Verify(brief.clone());
            panel = panel
                .child(note(tr("appTeam.brief")))
                .child(field(&e.brief).debug_selector(|| "dev-verification-brief".into()))
                .child(
                    row()
                        .justify_between()
                        .child(note(format!("{} / {BRIEF_MAX}", brief.chars().count())))
                        .child(self.control(
                            "dev-verification-submit",
                            tr("appTeam.submit"),
                            Click::Preview(change.clone()),
                            self.valid(&change),
                            true,
                            cx,
                        )),
                );
        }
        panel.into_any_element()
    }

    fn install_targets(&self, e: &Editor, cx: &mut Context<HomeView>) -> AnyElement {
        let mut panel = section("botInstall.settings");
        let Some(settings) = e.targets.as_ref() else {
            return panel
                .when(e.targets_failed, |p| {
                    p.child(note(tr("botInstall.failed")).text_color(Theme::danger()))
                })
                .child(row().child(self.control(
                    "dev-targets-load",
                    tr(if e.targets_failed {
                        "common.retry"
                    } else {
                        "connections.manage"
                    }),
                    Click::LoadTargets,
                    true,
                    false,
                    cx,
                )))
                .into_any_element();
        };
        let hints = ["botInstall.guildHint", "botInstall.groupHint", "botInstall.privateHint"];
        for (index, active) in settings.draft.flags().into_iter().enumerate() {
            panel = panel.child(
                row()
                    .child(self.control(
                        format!("dev-target-{index}"),
                        tr(DESTINATIONS[index]),
                        Click::Target(index),
                        true,
                        active,
                        cx,
                    ))
                    .child(note(tr(hints[index])).flex_1().min_w(px(140.)).text_size(px(12.))),
            );
        }
        let change = Change::Targets(settings.draft);
        panel
            .child(row().justify_end().child(self.control(
                "dev-targets-save",
                tr("common.save"),
                Click::Preview(change.clone()),
                self.valid(&change),
                true,
                cx,
            )))
            .into_any_element()
    }

    fn confirmation(&self, change: &Change, cx: &mut Context<HomeView>) -> AnyElement {
        let title = match change {
            Change::Verify(_) | Change::Targets(_) => return div().into_any_element(),
            Change::Rights(_, r) => {
                if *r == NONE {
                    "appTeam.remove"
                } else {
                    "appTeam.grant"
                }
            }
            Change::Reply { accept, .. } => {
                if *accept {
                    "appTeam.confirm"
                } else {
                    "appTeam.decline"
                }
            }
            Change::Cancel(_) => "appTeam.cancel",
            Change::Offer(_) => "appTeam.offer",
        };
        let mut prompt = section(title).debug_selector(|| "dev-confirmation".into());
        if let Some(app) = self
            .editor
            .as_ref()
            .and_then(|e| self.index.as_ref()?.owner(e.team.app))
        {
            prompt = prompt.child(format!("{} · {}", app.name, app.id));
        }
        let mut ready = self.valid(change);
        match change {
            Change::Verify(_) | Change::Targets(_) => {}
            Change::Rights(id, rights) => {
                let handle = self
                    .editor
                    .as_ref()
                    .and_then(|e| e.team.member(*id))
                    .map(|m| format!("@{} · ", m.name))
                    .unwrap_or_default();
                prompt = prompt.child(note(format!("{handle}{id}")));
                if *rights != NONE {
                    prompt = prompt.child(note(rights_text(*rights)));
                }
                prompt = prompt.child(note(tr("appTeam.limits")));
            }
            Change::Offer(id) => {
                prompt = prompt.child(note(tr("appTeam.warn")));
                if let Some(p) = &self.challenge {
                    prompt = prompt
                        .child(note(tr("appTeam.password")))
                        .child(field(&p.password).debug_selector(|| "dev-transfer-password".into()));
                    if p.factor != Factor::Off {
                        prompt = prompt
                            .child(note(tr("appTeam.otp")))
                            .child(field(&p.code).debug_selector(|| "dev-transfer-code".into()));
                    }
                    if p.factor == Factor::Email {
                        prompt = prompt.child(row().child(self.control(
                            "dev-email",
                            tr(if p.sent { "appTeam.resend" } else { "appTeam.sendCode" }),
                            Click::Email,
                            true,
                            false,
                            cx,
                        )));
                    }
                    let expected = Some((self.scope, self.request));
                    let recipient = *id;
                    let checked = p.consent;
                    prompt = prompt.child(
                        div()
                            .debug_selector(|| "dev-transfer-consent".into())
                            .w_full()
                            .min_w_0()
                            .flex()
                            .items_start()
                            .gap(px(10.))
                            .text_size(px(13.))
                            .line_height(px(19.))
                            .text_color(Theme::text_primary())
                            .child(
                                jubbio_ui::Checkbox::new("dev-transfer-check", checked).on_change(cx.listener(
                                    move |this, granted: &bool, _, cx| {
                                        this.developer_click(expected, Click::Consent(recipient, *granted), cx);
                                    },
                                )),
                            )
                            .child(
                                div()
                                    .id("dev-transfer-label")
                                    .debug_selector(|| "dev-transfer-label".into())
                                    .flex_1()
                                    .min_w_0()
                                    .cursor_pointer()
                                    .child(translate("appTeam.sure", &[("id", &id.to_string())]))
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        this.developer_click(expected, Click::Consent(recipient, !checked), cx);
                                    })),
                            ),
                    );
                    ready &= p.consent && p.proof(cx).ready();
                } else {
                    ready = false;
                }
            }
            Change::Reply { app, key, .. } => {
                if let Some(item) = self
                    .index
                    .as_ref()
                    .and_then(|i| i.incoming.iter().find(|r| r.app == *app && r.offer.key == *key))
                {
                    prompt = prompt
                        .child(format!("{} · {}", item.title, item.app))
                        .child(offer_info(&item.offer))
                        .child(note(tr("appTeam.warn")));
                }
            }
            Change::Cancel(_) => {
                if let Some(offer) = self.editor.as_ref().and_then(|e| e.team.outgoing.as_ref()) {
                    prompt = prompt.child(offer_info(offer));
                }
            }
        }
        prompt
            .child(
                row()
                    .child(self.control(
                        "dev-confirm",
                        tr("common.confirm"),
                        Click::Confirm(change.clone()),
                        ready,
                        true,
                        cx,
                    ))
                    .child(self.control("dev-cancel", tr("common.cancel"), Click::Cancel, true, false, cx)),
            )
            .into_any_element()
    }
}
