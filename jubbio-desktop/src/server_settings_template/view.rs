//! TemplateSettings.tsx render: share card, form, delete row, info box.
use super::*;
use crate::theme::tw;
use crate::ui::icon;
use gpui::FontWeight;

fn separator() -> gpui::Div {
    div().w_full().h(px(1.0)).bg(alpha(Theme::surface_overlay(), 0.7))
}

fn label(key: &'static str, required: bool) -> gpui::Div {
    div()
        .mb(px(6.0))
        .flex()
        .gap(px(4.0))
        .text_size(px(12.0))
        .font(crate::theme::inter(FontWeight::MEDIUM))
        .text_color(Theme::text_muted())
        .child(crate::i18n::tr(key))
        .when(required, |d| d.child(div().text_color(tw::red_400()).child("*")))
}

/// `getRelativeTime`: today / yesterday / n days ago.
fn relative_time(value: &str) -> String {
    let tr = crate::i18n::tr;
    let Some(date) = chrono::DateTime::parse_from_rfc3339(value).ok() else { return String::new() };
    let days = (chrono::Utc::now() - date.with_timezone(&chrono::Utc)).num_days();
    match days {
        0 => tr("template.settings.today").to_owned(),
        1 => tr("template.settings.yesterday").to_owned(),
        n => crate::i18n::format("template.settings.daysAgo", &[("count", &n.to_string())]),
    }
}

fn stat(path: &'static str, text: String) -> gpui::Div {
    div()
        .flex()
        .items_center()
        .gap(px(6.0))
        .child(icon(path, 14.0, alpha(tw::emerald_400(), 0.7)))
        .child(SharedString::from(text))
}

impl HomeView {
    /// Shows the check mark on the copy button for two seconds.
    fn ss_template_copied(&mut self, which: &'static str, cx: &mut Context<Self>) {
        let Some(ts) = self.server_settings.as_mut().and_then(|s| s.template.as_mut()) else { return };
        ts.copied = Some(which);
        cx.notify();
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(std::time::Duration::from_secs(2)).await;
            let _ = this.update(cx, |this, cx| {
                if let Some(ts) = this.server_settings.as_mut().and_then(|s| s.template.as_mut()).filter(|t| t.copied == Some(which)) {
                    ts.copied = None;
                    cx.notify();
                }
            });
        })
        .detach();
    }

    pub(crate) fn ss_template(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        self.ss_template_ensure_loaded(cx);
        let ts = self.server_settings.as_ref().unwrap().template.as_ref().unwrap();
        let tr = crate::i18n::tr;
        let page = div().w_full().flex().flex_col().gap(px(32.0));
        if !ts.loaded {
            return page
                .child(
                    div()
                        .py(px(64.0))
                        .flex()
                        .justify_center()
                        .child(crate::ui::spinner("ss-template-loading", 32.0, Theme::accent_primary())),
                )
                .into_any_element();
        }
        if let Some(error) = &ts.error {
            return page
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .items_start()
                        .gap(px(12.0))
                        .text_color(Theme::danger())
                        .child(error.clone())
                        .child(
                            Button::new("ss-template-retry", tr("common.retry"))
                                .variant(ButtonVariant::Outline)
                                .on_click(cx.listener(|this, _, _, cx| this.ss_template_load(cx))),
                        ),
                )
                .into_any_element();
        }
        let has_template = ts.template.is_some();
        let busy = ts.busy;
        let mut page = page;
        if let Some(template) = &ts.template {
            let code_link = template.code.clone();
            let code_copy = template.code.clone();
            let copied = ts.copied;
            let copy_button = |id: &'static str, key: &'static str, accent: bool, done: bool| {
                let base = Button::frame(id)
                    .h(px(32.0))
                    .px(px(12.0))
                    .rounded(px(10.0))
                    .flex()
                    .items_center()
                    .gap(px(6.0))
                    .text_size(px(12.0))
                    .font(crate::theme::inter(FontWeight::MEDIUM))
                    .child(icon(
                        if done { "icons/lucide-check.svg" } else { "icons/solar-copy-bold-duotone.svg" },
                        14.0,
                        if done { tw::green_400() } else if accent { tw::emerald_400() } else { Theme::text_secondary() },
                    ))
                    .child(if done { crate::i18n::tr("common.copied") } else { tr(key) });
                if accent {
                    base.bg(alpha(tw::emerald_500(), 0.1))
                        .text_color(tw::emerald_400())
                        .hover(|s| s.bg(alpha(tw::emerald_500(), 0.2)))
                } else {
                    base.bg(alpha(Theme::surface_inset(), 0.5))
                        .text_color(Theme::text_secondary())
                        .hover(|s| s.bg(Theme::interactive_muted()))
                }
            };
            let sync = {
                let base = Button::frame("ss-template-sync")
                    .h(px(32.0))
                    .px(px(12.0))
                    .rounded(px(10.0))
                    .flex()
                    .items_center()
                    .gap(px(6.0))
                    .text_size(px(12.0))
                    .font(crate::theme::inter(FontWeight::MEDIUM))
                    .bg(alpha(Theme::surface_inset(), 0.5))
                    .text_color(Theme::text_secondary())
                    .child(if busy {
                        crate::ui::spinner("ss-template-sync-sp", 14.0, Theme::text_secondary()).into_any_element()
                    } else {
                        icon("icons/lucide-refresh-cw.svg", 14.0, Theme::text_secondary()).into_any_element()
                    })
                    .child(tr("template.settings.syncButton"));
                if busy {
                    base.opacity(0.5).into_any_element()
                } else {
                    base.hover(|s| s.bg(Theme::interactive_muted()))
                        .on_click(cx.listener(|this, _, _, cx| this.ss_template_commit(true, cx)))
                        .into_any_element()
                }
            };
            let mut stats = div()
                .pt(px(4.0))
                .flex()
                .flex_wrap()
                .items_center()
                .gap(px(12.0))
                .text_size(px(12.0))
                .text_color(Theme::text_tertiary())
                .child(stat(
                    "icons/solar-users-group-rounded-bold-duotone.svg",
                    format!(
                        "{}{}",
                        crate::i18n::format("template.settings.usedCount", &[("count", &template.usage_count.to_string())]),
                        if template.max_uses > 0 { format!(" / {}", template.max_uses) } else { String::new() }
                    ),
                ));
            if let Some(expiry) = template.expires_at.as_deref() {
                use chrono::Datelike as _;
                let shown = chrono::DateTime::parse_from_rfc3339(expiry)
                    .ok()
                    .map(|d| d.with_timezone(&chrono::Local))
                    .map(|d| {
                        let day = crate::dates::Ymd { y: d.year(), m: d.month(), d: d.day() };
                        crate::dates::label(day, crate::dates::DateStyle::Short)
                    })
                    .unwrap_or_else(|| expiry.split('T').next().unwrap_or(expiry).to_owned());
                stats = stats.child(stat(
                    "icons/solar-clock-circle-bold-duotone.svg",
                    crate::i18n::format("template.settings.expiresAt", &[("date", &shown)]),
                ));
            }
            stats = stats.child(stat(
                "icons/lucide-refresh-cw.svg",
                crate::i18n::format("template.settings.lastSynced", &[("time", &relative_time(&template.updated_at))]),
            ));
            let mut card = div()
                .p(px(16.0))
                .rounded(px(14.0))
                .bg(alpha(tw::emerald_500(), 0.05))
                .border_1()
                .border_color(alpha(tw::emerald_500(), 0.15))
                .flex()
                .flex_col()
                .gap(px(12.0))
                .child(
                    div()
                        .h(px(36.0))
                        .px(px(12.0))
                        .flex()
                        .items_center()
                        .gap(px(8.0))
                        .rounded(px(10.0))
                        .bg(alpha(Theme::surface_inset(), 0.5))
                        .border_1()
                        .border_color(Theme::border_subtle())
                        .child(icon("icons/solar-link-bold-duotone.svg", 14.0, tw::emerald_400()))
                        .child(
                            div()
                                .flex_1()
                                .truncate()
                                .text_size(px(12.0))
                                .text_color(Theme::text_secondary())
                                .child(SharedString::from(format!("jubbio.com/template/{}", template.code))),
                        ),
                )
                .child(
                    div()
                        .flex()
                        .flex_wrap()
                        .gap(px(8.0))
                        .child(copy_button("ss-template-copy-link", "template.settings.copyLink", true, copied == Some("link")).on_click(
                            cx.listener(move |this, _, _, cx| {
                                cx.write_to_clipboard(gpui::ClipboardItem::new_string(format!(
                                    "https://jubbio.com/template/{code_link}"
                                )));
                                this.toast(crate::auth::ToastKind::Success, crate::i18n::tr("template.settings.linkCopied"), "", cx);
                                this.ss_template_copied("link", cx);
                            }),
                        ))
                        .child(copy_button("ss-template-copy-code", "template.settings.copyCode", false, copied == Some("code")).on_click(
                            cx.listener(move |this, _, _, cx| {
                                cx.write_to_clipboard(gpui::ClipboardItem::new_string(code_copy.clone()));
                                this.toast(crate::auth::ToastKind::Success, crate::i18n::tr("template.settings.codeCopied"), "", cx);
                                this.ss_template_copied("code", cx);
                            }),
                        ))
                        .child(sync),
                )
                .child(stats);
            if !template.is_synced {
                card = card.child(
                    div()
                        .px(px(12.0))
                        .py(px(8.0))
                        .flex()
                        .items_center()
                        .gap(px(8.0))
                        .rounded(px(10.0))
                        .bg(alpha(tw::amber_500(), 0.1))
                        .border_1()
                        .border_color(alpha(tw::amber_500(), 0.2))
                        .child(icon("icons/solar-danger-triangle-bold-duotone.svg", 14.0, tw::amber_400()))
                        .child(
                            div()
                                .text_size(px(12.0))
                                .text_color(tw::amber_300())
                                .child(tr("template.settings.staleWarning")),
                        ),
                );
            }
            page = page.child(card).child(separator());
        }

        // form
        let heading: AnyElement = if has_template {
            div()
                .mb(px(16.0))
                .child(
                    crate::ui::SectionHeader::new(tr("template.settings.editTitle"))
                        .icon("icons/solar-layers-bold-duotone.svg")
                        .element(),
                )
                .into_any_element()
        } else {
            div()
                .mb(px(16.0))
                .text_size(px(14.0))
                .line_height(px(22.0))
                .text_color(Theme::text_muted())
                .child(tr("template.settings.subtitle"))
                .into_any_element()
        };
        let calendar_button = {
            let base = div()
                .id("ss-template-expiry")
                .h(px(40.0))
                .px(px(12.0))
                .flex()
                .items_center()
                .gap(px(8.0))
                .rounded(px(14.0))
                .bg(alpha(Theme::surface_overlay(), 0.4))
                .border_1()
                .border_color(Theme::border_default())
                .text_size(px(14.0))
                .text_color(if ts.expiry.is_some() { Theme::text_primary() } else { Theme::text_muted() })
                .child(icon("icons/lucide-calendar.svg", 16.0, Theme::text_tertiary()))
                .child(div().flex_1().child(SharedString::from(
                    ts.expiry.map(|d| d.format("%Y-%m-%d").to_string()).unwrap_or_else(|| "yyyy-mm-dd".to_owned()),
                )))
                .when(ts.expiry.is_some(), |d| {
                    d.child(
                        div()
                            .id("ss-template-expiry-clear")
                            .cursor_pointer()
                            .child(icon("icons/lucide-x.svg", 14.0, Theme::text_tertiary()))
                            .on_click(cx.listener(|this, _, _, cx| {
                                cx.stop_propagation();
                                if let Some(ts) = this.server_settings.as_mut().and_then(|s| s.template.as_mut()) {
                                    ts.expiry = None;
                                    cx.notify();
                                }
                            })),
                    )
                });
            if busy {
                base.opacity(0.5).cursor_not_allowed().into_any_element()
            } else {
                base.cursor_pointer()
                    .on_click(cx.listener(|this, event: &gpui::ClickEvent, _, cx| {
                        if let Some(ts) = this.server_settings.as_mut().and_then(|s| s.template.as_mut()) {
                            let date = ts.expiry.unwrap_or_else(|| chrono::Local::now().date_naive());
                            ts.calendar = Some((NaiveDate::from_ymd_opt(date.year(), date.month(), 1).unwrap(), event.position()));
                            cx.notify();
                        }
                    }))
                    .into_any_element()
            }
        };
        let form = div()
            .flex()
            .flex_col()
            .gap(px(16.0))
            .child(
                div()
                    .child(label("template.settings.nameLabel", !has_template))
                    .child(Field::new("ss-template-name", &ts.name).box_height(40.0)),
            )
            .child(
                div()
                    .child(label("template.settings.descriptionLabel", false))
                    .child(Field::new("ss-template-description", &ts.description).box_height(40.0)),
            )
            .child(
                div()
                    .grid()
                    .grid_cols(2)
                    .gap(px(12.0))
                    .child(
                        div()
                            .min_w_0()
                            .child(label("template.settings.maxUsesLabel", false))
                            .child(Field::new("ss-template-max-uses", &ts.max_uses).box_height(40.0))
                            .child(
                                div()
                                    .mt(px(4.0))
                                    .text_size(px(10.0))
                                    .text_color(Theme::text_muted())
                                    .child(tr("template.settings.maxUsesHint")),
                            ),
                    )
                    .child(
                        div()
                            .min_w_0()
                            .child(label("template.settings.expiresAtLabel", false))
                            .child(calendar_button),
                    ),
            );
        page = page.child(div().child(heading).child(form));

        if has_template {
            page = page.child(separator()).child(
                div()
                    .child(
                        div().mb(px(12.0)).flex().items_center().gap(px(8.0)).child(
                            icon("icons/solar-trash-bin-trash-bold-duotone.svg", 16.0, alpha(tw::red_400(), 0.7)),
                        ).child(
                            div()
                                .text_size(px(16.0))
                                .line_height(px(22.0))
                                .font(crate::theme::inter(FontWeight::SEMIBOLD))
                                .text_color(alpha(tw::red_400(), 0.9))
                                .child(tr("template.settings.deleteButton")),
                        ),
                    )
                    .child(
                        Button::frame("ss-template-delete")
                            .w_full()
                            .px(px(16.0))
                            .py(px(12.0))
                            .rounded(px(14.0))
                            .bg(alpha(tw::red_500(), 0.05))
                            .border_1()
                            .border_color(alpha(tw::red_500(), 0.15))
                            .hover(|s| s.bg(alpha(tw::red_500(), 0.1)).border_color(alpha(tw::red_500(), 0.25)))
                            .flex()
                            .items_center()
                            .gap(px(12.0))
                            .child(
                                div()
                                    .size(px(32.0))
                                    .flex_none()
                                    .rounded(px(10.0))
                                    .bg(alpha(tw::red_500(), 0.1))
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .child(icon("icons/solar-trash-bin-trash-bold-duotone.svg", 16.0, tw::red_400())),
                            )
                            .child(
                                div()
                                    .min_w_0()
                                    .child(
                                        div()
                                            .text_size(px(14.0))
                                            .font(crate::theme::inter(FontWeight::MEDIUM))
                                            .text_color(tw::red_400())
                                            .child(tr("template.settings.deleteConfirmTitle")),
                                    )
                                    .child(
                                        div()
                                            .text_size(px(12.0))
                                            .text_color(Theme::text_muted())
                                            .child(tr("template.settings.deleteConfirmDesc")),
                                    ),
                            )
                            .on_click(cx.listener(|this, _, _, cx| {
                                if let Some(ts) = this.server_settings.as_mut().and_then(|s| s.template.as_mut()) {
                                    ts.confirm_delete = true;
                                    cx.notify();
                                }
                            })),
                    ),
            );
        } else {
            page = page.child(separator()).child(
                div()
                    .flex()
                    .gap(px(12.0))
                    .p(px(16.0))
                    .rounded(px(14.0))
                    .bg(alpha(tw::emerald_500(), 0.05))
                    .border_1()
                    .border_color(alpha(tw::emerald_500(), 0.15))
                    .child(
                        div()
                            .mt(px(2.0))
                            .size(px(32.0))
                            .flex_none()
                            .rounded(px(10.0))
                            .bg(alpha(tw::emerald_400(), 0.1))
                            .flex()
                            .items_center()
                            .justify_center()
                            .child(icon("icons/solar-info-circle-bold-duotone.svg", 16.0, tw::emerald_400())),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .text_size(px(12.0))
                            .line_height(px(20.0))
                            .text_color(Theme::text_secondary())
                            .child(tr("template.settings.infoText")),
                    ),
            );
        }
        page.children(self.ss_template_calendar(cx)).into_any_element()
    }
}
