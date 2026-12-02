use super::*;
use crate::theme::tw;
use gpui::FontWeight;

impl HomeView {
    pub(crate) fn ss_invites_dialog(&mut self, cx: &mut Context<Self>) -> Option<AnyElement> {
        if self.server_settings.as_ref()?.invites.as_ref()?.share.is_some() {
            return self.ss_invite_share_dialog(cx);
        }
        let i = self.server_settings.as_ref()?.invites.as_ref()?;
        let tr = crate::i18n::tr;
        let close = cx.entity();
        if i.confirm_delete.is_some() {
            return Some(
                ConfirmDialog::new("ss-invite-delete-confirm", tr("serverSettings.invites.deleteTitle"))
                    .icon("icons/solar-trash-bin-trash-bold-duotone.svg")
                    .description(tr("serverSettings.invites.deleteDesc"))
                    .danger()
                    .loading(i.busy)
                    .cancel_disabled(i.busy)
                    .confirm_label(tr("serverSettings.invites.deleteConfirm"))
                    .cancel_label(tr("serverSettings.invites.deleteCancel"))
                    .on_dismiss(move |_, cx| {
                        close.update(cx, |this, cx| {
                            this.ss_invites_close_overlay(cx);
                        })
                    })
                    .on_cancel(cx.listener(|this, _, _, cx| {
                        this.ss_invites_close_overlay(cx);
                    }))
                    .on_confirm(cx.listener(|this, _, _, cx| this.ss_invite_delete(cx)))
                    .into_any_element(),
            );
        }
        let invite = i.edit.as_ref()?;
        let mut select = Select::new("ss-invite-expiry", Some(SharedString::from(i.expiry.clone()))).full_width();
        for (value, key) in [
            ("keep", "editExpiryKeep"),
            ("remove", "editExpiryRemove"),
            ("1", "editExpiry1h"),
            ("6", "editExpiry6h"),
            ("12", "editExpiry12h"),
            ("24", "editExpiry1d"),
            ("168", "editExpiry7d"),
            ("720", "editExpiry30d"),
        ] {
            select = select.option(
                value,
                crate::i18n::lookup(&format!("serverSettings.invites.{key}")).unwrap_or_default().to_owned(),
            );
        }
        let view = cx.entity();
        let select = select.on_change(move |value, _, cx| {
            view.update(cx, |this, cx| {
                if let Some(i) = this.server_settings.as_mut().and_then(|s| s.invites.as_mut()).filter(|i| !i.busy) {
                    i.expiry = value.to_string();
                    cx.notify();
                }
            })
        });
        let label = |text: &'static str| {
            div()
                .mb(px(6.0))
                .text_size(px(14.0))
                .font(crate::theme::inter(FontWeight::MEDIUM))
                .text_color(Theme::text_secondary())
                .child(tr(text))
        };
        let hint = |text: String| div().mt(px(4.0)).text_size(px(12.0)).text_color(Theme::text_muted()).child(SharedString::from(text));
        let mut body = div()
            .px(px(16.0))
            .py(px(16.0))
            .flex()
            .flex_col()
            .gap(px(16.0))
            .child(
                div()
                    .child(label("serverSettings.invites.editMaxUses"))
                    .child(Field::new("ss-invite-edit-max", &i.edit_max).box_height(40.0))
                    .child(hint(crate::i18n::format(
                        "serverSettings.invites.editMaxUsesHint",
                        &[("used", &uses(invite).to_string())],
                    ))),
            );
        let mut expiry = div().child(label("serverSettings.invites.editExpiry")).child(select);
        if let Some(date) = invite.expires_at.as_deref() {
            use chrono::Datelike as _;
            let shown = chrono::DateTime::parse_from_rfc3339(date)
                .ok()
                .map(|d| d.with_timezone(&chrono::Local))
                .map(|d| {
                    let day = crate::dates::Ymd { y: d.year(), m: d.month(), d: d.day() };
                    format!("{} {}", crate::dates::label(day, crate::dates::DateStyle::Medium), d.format("%H:%M"))
                })
                .unwrap_or_else(|| date.to_owned());
            expiry = expiry.child(hint(crate::i18n::format("serverSettings.invites.editExpiryCurrently", &[("date", &shown)])));
        }
        body = body.child(expiry);
        let max = i.edit_max.read(cx).text().trim();
        let min = uses(invite);
        let valid = max.is_empty() || max.parse::<i64>().is_ok_and(|n| n >= min.min(0).max(0));
        let busy = i.busy;
        let footer_button = |id: &'static str, label: SharedString, primary: bool, disabled: bool| {
            let base = div()
                .id(id)
                .h(px(40.0))
                .px(px(16.0))
                .flex()
                .items_center()
                .justify_center()
                .gap(px(6.0))
                .rounded(px(14.0))
                .text_size(px(14.0))
                .child(label);
            let base = if primary {
                base.bg(if disabled { Theme::surface_inset() } else { Theme::accent_primary() })
                    .text_color(if disabled { Theme::text_tertiary() } else { Theme::on_accent_button() })
                    .font(crate::theme::inter(FontWeight::SEMIBOLD))
            } else {
                base.bg(alpha(Theme::surface_inset(), 0.4))
                    .border_1()
                    .border_color(Theme::border_subtle())
                    .text_color(Theme::text_secondary())
                    .font(crate::theme::inter(FontWeight::MEDIUM))
                    .hover(|s| s.bg(Theme::interactive_muted()))
            };
            if disabled { base.cursor_not_allowed() } else { base.cursor_pointer() }
        };
        let _ = tw::black();
        Some(
            Dialog::new("ss-invite-editor")
                .max_width(448.0)
                .on_dismiss(move |_, cx| {
                    close.update(cx, |this, cx| {
                        this.ss_invites_close_overlay(cx);
                    })
                })
                .child(
                    div()
                        .px(px(16.0))
                        .py(px(16.0))
                        .border_b_1()
                        .border_color(Theme::border_subtle())
                        .child(
                            div()
                                .text_size(px(18.0))
                                .font(crate::theme::inter(FontWeight::SEMIBOLD))
                                .text_color(Theme::text_primary())
                                .child(tr("serverSettings.invites.editTitle")),
                        )
                        .child(
                            div().mt(px(4.0)).text_size(px(14.0)).text_color(Theme::text_tertiary()).child(SharedString::from(
                                crate::i18n::format("serverSettings.invites.editDesc", &[("code", &invite.code)]),
                            )),
                        ),
                )
                .child(body)
                .child(
                    div()
                        .px(px(16.0))
                        .py(px(12.0))
                        .border_t_1()
                        .border_color(Theme::border_subtle())
                        .flex()
                        .items_center()
                        .justify_end()
                        .gap(px(12.0))
                        .child(
                            footer_button("ss-invite-editor-cancel", tr("serverSettings.invites.deleteCancel").into(), false, false)
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.ss_invites_close_overlay(cx);
                                })),
                        )
                        .child(
                            footer_button(
                                "ss-invite-editor-save",
                                tr(if busy { "serverSettings.invites.editSaving" } else { "serverSettings.invites.editSave" }).into(),
                                true,
                                busy || !valid,
                            )
                            .on_click(cx.listener(|this, _, _, cx| this.ss_invite_commit(cx))),
                        ),
                )
                .into_any_element(),
        )
    }
}
