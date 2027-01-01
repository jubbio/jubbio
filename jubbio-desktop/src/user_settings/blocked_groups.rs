//! The current account's group re-entry exclusions. Removing one only allows future invites.
use super::{search_key, t, unblock_button, HomeView, GROUP_ICON};
use crate::i18n::tr;
use crate::{
    auth::ToastKind,
    home::Fetch,
    navigation::next_request_epoch,
    rest::dm::{self, BlockedGroup},
    theme::{inter, Theme},
    ui::{icon, ConfirmDialog},
};
use gpui::{div, prelude::*, px, AnyElement, Context, FontWeight};

pub(super) struct BlockedGroups {
    request: u64,
    list: Fetch<Vec<BlockedGroup>>,
    pub(super) confirming: Option<String>,
    removing: bool,
}

fn display_name(group: &BlockedGroup) -> String {
    match group.name.as_deref().map(str::trim) {
        Some(name) if !name.is_empty() => name.to_owned(),
        _ => {
            let id = &group.channel_id;
            let suffix = id.get(id.len().saturating_sub(6)..).unwrap_or(id);
            crate::i18n::format("privacy.blockedGroups.groupFallback", &[("id", suffix)])
        }
    }
}

impl BlockedGroups {
    fn group(&self, id: &str) -> Option<&BlockedGroup> {
        let Fetch::Ready(rows) = &self.list else { return None };
        rows.iter().find(|group| group.channel_id == id)
    }
}

impl HomeView {
    fn blocked_groups_mut(&mut self) -> Option<&mut BlockedGroups> {
        self.blocked_ui_mut()?.groups.as_mut()
    }

    pub(super) fn load_blocked_groups(&mut self, cx: &mut Context<Self>) {
        let Some(ui) = self.blocked_ui_mut().filter(|ui| ui.show_groups) else {
            return;
        };
        if ui.groups.as_ref().is_some_and(|g| !matches!(g.list, Fetch::Failed(_))) {
            return;
        }
        let request = next_request_epoch();
        ui.groups = Some(BlockedGroups {
            request,
            list: Fetch::Loading,
            confirming: None,
            removing: false,
        });
        cx.notify();
        self.run_in_background(
            |api| dm::get_blocked_groups(&api),
            move |this, result, cx| {
                let Some(groups) = this.blocked_groups_mut().filter(|g| g.request == request) else {
                    return;
                };
                groups.list = match result {
                    Ok(rows) => Fetch::Ready(rows),
                    Err(_) => Fetch::Failed(tr("privacy.blockedGroups.loadError").to_owned()),
                };
                cx.notify();
            },
            cx,
        );
    }

    fn ask_unblock_group(&mut self, request: u64, id: &str, cx: &mut Context<Self>) {
        let Some(groups) = self
            .blocked_ui_mut()
            .filter(|ui| ui.show_groups)
            .and_then(|ui| ui.groups.as_mut())
        else {
            return;
        };
        if groups.request == request && groups.confirming.is_none() && groups.group(id).is_some() {
            groups.confirming = Some(id.to_owned());
            cx.notify();
        }
    }

    pub(super) fn dismiss_blocked_group(&mut self, cx: &mut Context<Self>) -> bool {
        let Some(groups) = self.blocked_groups_mut().filter(|g| g.confirming.is_some()) else {
            return false;
        };
        if !groups.removing {
            groups.confirming = None;
            cx.notify();
        }
        true
    }

    fn unblock_group(&mut self, request: u64, id: &str, cx: &mut Context<Self>) {
        let Some(groups) = self.blocked_groups_mut() else {
            return;
        };
        if groups.request != request || groups.confirming.as_deref() != Some(id) || groups.removing {
            return;
        }
        let Some(group) = groups.group(id) else { return };
        let name = display_name(group);
        let channel = group.channel_id.clone();
        groups.removing = true;
        cx.notify();
        self.run_in_background(
            move |api| dm::unblock_group(&api, &channel),
            move |this, result, cx| {
                let Some(groups) = this.blocked_groups_mut().filter(|g| g.request == request && g.removing) else {
                    return;
                };
                groups.removing = false;
                if result.is_ok() {
                    let Some(id) = groups.confirming.take() else { return };
                    if let Fetch::Ready(rows) = &mut groups.list {
                        rows.retain(|group| group.channel_id != id);
                    }
                    let message = crate::i18n::format("privacy.blockedGroups.success", &[("name", &name)]);
                    this.toast(ToastKind::Success, &message, "", cx);
                } else {
                    this.toast(ToastKind::Error, tr("privacy.blockedGroups.unblockError"), "", cx);
                }
                cx.notify();
            },
            cx,
        );
    }

    pub(in crate::user_settings) fn blocked_group_dialog(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let scope = self.blocked_scope()?;
        let ui = &self.settings.as_ref()?.blocked_ui;
        if !ui.show_groups || ui.scope != Some(scope) {
            return None;
        }
        let groups = ui.groups.as_ref()?;
        let id = groups.confirming.as_ref()?.clone();
        let name = display_name(groups.group(&id)?);
        let request = groups.request;
        let view = cx.entity();
        Some(
            ConfirmDialog::new("blocked-group-confirm", tr("privacy.blockedGroups.confirmTitle"))
                .icon(GROUP_ICON)
                .description(crate::i18n::format(
                    "privacy.blockedGroups.confirmDescription",
                    &[("name", &name)],
                ))
                .subject(name)
                .confirm_label(tr("privacy.blockedGroups.unblock"))
                .loading(groups.removing)
                .cancel_disabled(groups.removing)
                .disabled_reason(tr("common.loading"))
                .on_dismiss(move |_, cx| {
                    view.update(cx, |view, cx| {
                        view.dismiss_blocked_group(cx);
                    });
                })
                .on_cancel(cx.listener(|view, _, _, cx| {
                    view.dismiss_blocked_group(cx);
                }))
                .on_confirm(cx.listener(move |view, _, _, cx| view.unblock_group(request, &id, cx)))
                .into_any_element(),
        )
    }

    pub(super) fn blocked_groups_content(
        &mut self,
        query: &str,
        cx: &mut Context<Self>,
    ) -> (Option<usize>, AnyElement) {
        let Some(groups) = self.settings.as_ref().and_then(|s| s.blocked_ui.groups.as_ref()) else {
            return (None, div().into_any_element());
        };
        let request = groups.request;
        let note = || {
            div()
                .flex()
                .items_center()
                .justify_center()
                .gap(px(10.))
                .px(px(16.))
                .py(px(28.))
                .text_size(px(14.))
                .text_color(Theme::text_tertiary())
        };
        let rows = match &groups.list {
            Fetch::Loading => {
                return (
                    None,
                    note()
                        .debug_selector(|| "blocked-groups-loading".to_owned())
                        .child(crate::ui::spinner(
                            "blocked-groups-progress",
                            16.,
                            Theme::accent_primary(),
                        ))
                        .child(t("common.loading"))
                        .into_any_element(),
                )
            }
            Fetch::Failed(error) => {
                return (
                    None,
                    note()
                        .child(div().min_w_0().child(error.clone()))
                        .child(div().debug_selector(|| "blocked-groups-retry".to_owned()).child(
                            crate::ui::Btn::new("blocked-groups-retry", t("common.retry")).on_click(cx.listener(
                                move |view, _, _, cx| {
                                    if view.blocked_groups_mut().is_some_and(|g| g.request == request) {
                                        view.load_blocked_groups(cx);
                                    }
                                },
                            )),
                        ))
                        .into_any_element(),
                )
            }
            Fetch::Ready(rows) if rows.is_empty() => {
                return (
                    None,
                    note()
                        .debug_selector(|| "blocked-groups-empty".to_owned())
                        .child(icon(GROUP_ICON, 22., Theme::text_muted()))
                        .child(t("privacy.blockedGroups.empty"))
                        .into_any_element(),
                )
            }
            Fetch::Ready(rows) => rows,
        };
        let needle = search_key(query);
        let mut list = div();
        let mut count = 0;
        for group in rows {
            let name = display_name(group);
            if !needle.is_empty() && !search_key(&name).contains(&needle) {
                continue;
            }
            let id = group.channel_id.clone();
            let image = group
                .icon
                .as_deref()
                .map(str::trim)
                .filter(|url| !url.is_empty())
                .and_then(|url| self.images.get(url, 44, cx));
            let avatar = div()
                .size(px(44.))
                .flex_none()
                .rounded_full()
                .overflow_hidden()
                .flex()
                .items_center()
                .justify_center()
                .bg(Theme::surface_inset())
                .child(match image {
                    Some(image) => gpui::img(image)
                        .size_full()
                        .object_fit(gpui::ObjectFit::Cover)
                        .into_any_element(),
                    None => icon(GROUP_ICON, 20., Theme::text_tertiary()).into_any_element(),
                });
            list = list.child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(12.))
                    .px(px(16.))
                    .py(px(14.))
                    .when(count > 0, |row| row.border_t_1().border_color(Theme::border_default()))
                    .child(avatar)
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .text_size(px(15.))
                            .font(inter(FontWeight::SEMIBOLD))
                            .text_color(Theme::text_secondary())
                            .child(name),
                    )
                    .child(
                        unblock_button(
                            format!("blocked-group-unblock-{id}"),
                            t("privacy.blockedGroups.unblock"),
                            false,
                        )
                        .on_click(cx.listener(move |view, _, _, cx| view.ask_unblock_group(request, &id, cx))),
                    ),
            );
            count += 1;
        }
        let body = if count == 0 {
            self.blocked_no_results(true, query, cx)
        } else {
            list.into_any_element()
        };
        (Some(count), body)
    }
}

#[cfg(test)]
mod blocked_group_tests {
    use super::*;

    #[test]
    fn blocked_contacts_and_groups_share_search_and_names_do_not_leak_the_full_id() {
        let mut group = BlockedGroup {
            channel_id: "1234567890".into(),
            name: Some("  İpek Çalışma  ".into()),
            icon: None,
        };
        assert_eq!(display_name(&group), "İpek Çalışma");
        assert_eq!(search_key(&display_name(&group)), search_key(" ipek calısma "));
        group.name = Some("    ".into());
        let fallback = display_name(&group);
        assert!(fallback.contains("567890"));
        assert!(!fallback.contains("1234567890"));
    }
}

#[cfg(debug_assertions)]
impl BlockedGroups {
    pub(super) fn offline_example() -> Self {
        let rows = [
            "Gece ekibi",
            "Çizim atölyesi ve arkadaşlarla haftalık değerlendirme",
            "",
            "Oyun gecesi",
        ]
        .into_iter()
        .enumerate()
        .map(|(i, name)| BlockedGroup {
            channel_id: (987654320 + i).to_string(),
            name: (!name.is_empty()).then(|| name.into()),
            icon: None,
        })
        .collect();
        Self {
            request: next_request_epoch(),
            list: Fetch::Ready(rows),
            confirming: None,
            removing: false,
        }
    }
}
