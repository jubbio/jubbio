//! Manual URLs share the accounts list, while OAuth still owns its own actions.
use super::*;

#[derive(gpui::IntoElement)]
struct SiteInput {
    field: Entity<TextInput>,
    icon: AnyElement,
}

impl gpui::RenderOnce for SiteInput {
    fn render(self, window: &mut gpui::Window, cx: &mut gpui::App) -> impl IntoElement {
        let focus = self.field.clone();
        jubbio_ui::Input::new("sharing-url")
            .height(40.)
            .focused(self.field.read(cx).is_focused(window))
            .on_press(move |_, window, cx| focus.read(cx).focus(window))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .min_w_0()
                    .child(div().flex_none().size(px(18.)).child(self.icon))
                    .child(div().flex_1().min_w_0().child(self.field)),
            )
            .into_div()
            .debug_selector(|| "sharing-url".into())
    }
}

impl Form {
    pub(super) fn link_payload(&self, remove: bool, cx: &Context<HomeView>) -> Option<Value> {
        // Saving a URL never publishes a separate activity draft.
        let mut prefs = self.original.clone();
        if remove {
            let index = self.editing.filter(|&i| self.confirm_remove && i < prefs.links.len())?;
            prefs.links.remove(index);
        } else {
            let mut link = ProfileLink::from_input(self.url.read(cx).text(), self.link_visible)?;
            if let Some(index) = self.editing {
                let old = prefs.links.get_mut(index)?;
                if usable_link(&old.provider, &old.url)?.as_str() == link.url {
                    link.url = old.url.clone();
                    link.provider = old.provider.clone();
                }
                if old == &link {
                    return None;
                }
                *old = link;
            } else {
                prefs.links.push(link);
            }
        }
        prefs.request()
    }
}

impl HomeView {
    pub(super) fn manage_site(&mut self, request: u64, index: Option<usize>, cx: &mut Context<Self>) {
        if !self.sharing_response_visible(request) {
            return;
        }
        let Some(form) = self.settings.as_mut().and_then(|s| s.sharing.form.as_mut()) else {
            return;
        };
        form.editing = index.filter(|&i| i < form.original.links.len() && form.editing != Some(i));
        let site = form.editing.and_then(|i| form.original.links.get(i));
        form.confirm_remove = false;
        form.link_visible = site.is_some_and(|l| l.visible);
        let text = site.map_or("", |l| l.url.as_str());
        form.url.update(cx, |input, cx| input.set_text(text, cx));
        cx.notify();
    }

    fn site_editor(&self, f: &Form, request: u64, icon: AnyElement, cx: &mut Context<Self>) -> AnyElement {
        let editing = f.editing.is_some();
        if !editing && f.original.links.len() >= MAX_LINKS {
            return note(tr("profileShare.linkLimit")).p(px(16.0)).into_any_element();
        }
        let text = f.url.read(cx).text().trim();
        let parsed = ProfileLink::from_input(text, f.link_visible);
        let enabled = f.link_payload(false, cx).is_some();
        let original = f.editing.and_then(|i| f.original.links.get(i));
        let different = original.is_none_or(|l| l.url != text || l.visible != f.link_visible);
        let label = if editing { "common.save" } else { "profileShare.add" };
        let mut editor = div()
            .w_full()
            .min_w_0()
            .px(px(16.0))
            .py(px(12.0))
            .when(editing, |d| d.bg(crate::theme::alpha(Theme::surface_inset(), 0.25)))
            .flex()
            .flex_col()
            .gap(px(12.0))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.0))
                    .child(div().min_w_0().flex_1().child(SiteInput {
                        field: f.url.clone(),
                        icon,
                    }))
                    .child(
                        control(
                            if editing { "sharing-edit" } else { "sharing-add" },
                            tr(label),
                            enabled,
                            enabled,
                        )
                        .h(px(40.))
                        .flex()
                        .items_center()
                        .justify_center()
                        .when(enabled, |btn| {
                            btn.on_click(cx.listener(move |this, _, _, cx| {
                                if this.sharing_response_visible(request) {
                                    this.profile_share_request(Request::Link(false), cx)
                                }
                            }))
                        }),
                    ),
            );
        if different && !text.is_empty() && !enabled {
            editor = editor.child(
                note(tr(if parsed.is_none() {
                    "profileShare.invalidLink"
                } else {
                    "profileShare.duplicate"
                }))
                .text_color(Theme::status_warning()),
            );
        }
        if editing || parsed.is_some() {
            editor = editor.child(self.link_switch(f.link_visible, cx));
        }
        if editing {
            let confirm = f.confirm_remove;
            editor = editor.child(
                div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .justify_end()
                    .gap(px(8.0))
                    .child(
                        control("sharing-cancel", tr("common.cancel"), false, true)
                            .on_click(cx.listener(move |this, _, _, cx| this.manage_site(request, None, cx))),
                    )
                    .child(
                        control(
                            if confirm {
                                "sharing-confirm-remove"
                            } else {
                                "sharing-remove"
                            },
                            tr(if confirm {
                                "common.confirm"
                            } else {
                                "profileShare.remove"
                            }),
                            false,
                            true,
                        )
                        .text_color(Theme::text_danger())
                        .on_click(cx.listener(move |this, _, _, cx| {
                            if !this.sharing_response_visible(request) {
                                return;
                            }
                            if confirm {
                                this.profile_share_request(Request::Link(true), cx)
                            } else {
                                this.edit_sharing(|form| form.confirm_remove = true, cx)
                            }
                        })),
                    ),
            );
        }
        editor.into_any_element()
    }

    pub(crate) fn profile_link_rows(&mut self, cx: &mut Context<Self>) -> (Vec<AnyElement>, Option<AnyElement>) {
        let mut rows = Vec::new();
        let Some(request) = self
            .settings
            .as_ref()
            .map(|s| &s.sharing)
            .filter(|ui| !ui.failure && ui.form.is_some() && ui.scope.is_some() && ui.scope == self.sharing_scope())
            .map(|ui| ui.request)
        else {
            return (rows, None);
        };
        let Some(f) = self.settings.as_mut().and_then(|s| s.sharing.form.as_mut()) else {
            return (rows, None);
        };
        let now = Instant::now();
        if f.preview.change(site_host(f.url.read(cx).text()), now) {
            // Recheck the current form on wake. A stale edit never requests its old host.
            cx.spawn(async move |this, cx| {
                cx.background_executor().timer(SitePreview::DELAY).await;
                let _ = this.update(cx, |this, cx| {
                    if this.sharing_response_visible(request) {
                        cx.notify();
                    }
                });
            })
            .detach();
        }
        let icon = crate::profile_suggestions::sites::profile_site_icon(
            &mut self.images,
            "sharing-preview-icon".into(),
            f.preview.ready(now).unwrap_or_default(),
            Theme::text_tertiary(),
            cx,
        );
        let Some(f) = self.settings.as_ref().and_then(|s| s.sharing.form.as_ref()) else {
            return (rows, None);
        };
        let mut editor = Some(self.site_editor(f, request, icon, cx));
        for (i, link) in f.original.links.iter().enumerate() {
            let Some(url) = usable_link(&link.provider, &link.url) else {
                continue;
            };
            let host = url.domain().unwrap_or_default();
            let host = host.strip_prefix("www.").unwrap_or(host);
            let badge = crate::profile_suggestions::sites::profile_site_icon(
                &mut self.images,
                format!("sharing-icon-{i}"),
                host,
                Theme::text_tertiary(),
                cx,
            );
            let visible = if link.visible {
                crate::ui::action_icons::PREVIEW
            } else {
                crate::ui::action_icons::HIDDEN
            };
            let selected = f.editing == Some(i);
            let row = div()
                .w_full()
                .min_w_0()
                .flex()
                .items_center()
                .px(px(16.0))
                .py(px(12.0))
                .gap(px(12.0))
                .child(
                    div()
                        .size(px(36.0))
                        .flex_none()
                        .flex()
                        .items_center()
                        .justify_center()
                        .rounded_full()
                        .bg(Theme::surface_inset())
                        .child(badge),
                )
                .child(
                    div()
                        .min_w_0()
                        .flex_1()
                        .child(
                            div()
                                .flex()
                                .min_w_0()
                                .items_center()
                                .gap(px(6.0))
                                .child(
                                    note(host.to_owned())
                                        .truncate()
                                        .text_size(px(14.0))
                                        .text_color(Theme::text_primary()),
                                )
                                .child(crate::ui::icon(visible, 14.0, Theme::text_tertiary()).flex_none()),
                        )
                        .child(
                            note(link.url.clone())
                                .truncate()
                                .text_size(px(11.0))
                                .text_color(Theme::text_tertiary()),
                        ),
                )
                .child(
                    control(format!("sharing-manage-{i}"), tr("connections.manage"), false, true)
                        .when(selected, |btn| {
                            btn.text_color(Theme::accent_primary())
                                .bg(crate::theme::alpha(Theme::accent_primary(), 0.13))
                        })
                        .on_click(cx.listener(move |this, _, _, cx| this.manage_site(request, Some(i), cx))),
                );
            rows.push(
                div()
                    .w_full()
                    .child(row)
                    .when(selected, |d| d.children(editor.take()))
                    .into_any_element(),
            );
        }
        let add = editor.unwrap_or_else(|| {
            div()
                .p(px(14.0))
                .flex()
                .child(
                    control("sharing-new", tr("dashboard.links.new"), false, true)
                        .on_click(cx.listener(move |this, _, _, cx| this.manage_site(request, None, cx))),
                )
                .into_any_element()
        });
        (rows, Some(add))
    }
}
