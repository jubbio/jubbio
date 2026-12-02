//! Shared role/member access dialog, used by channel and category settings.
use super::*;

impl HomeView {
    fn permission_picker_row(
        &mut self,
        scope: Scope,
        role: bool,
        item: &PickerItem,
        assigning: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let id = item.id.clone();
        let disabled = assigning || item.disabled;
        let guild = match scope {
            Scope::Channel => self.channel_settings.as_ref().map(|s| s.guild_id.clone()),
            Scope::Category => self.category_settings.as_ref().map(|s| s.guild_id.clone()),
        };
        let mut avatar = div()
            .size(px(32.0))
            .flex_none()
            .rounded_full()
            .overflow_hidden()
            .flex()
            .items_center()
            .justify_center()
            .bg(Theme::surface_inset());
        if role {
            let color = guild
                .as_ref()
                .and_then(|g| self.stores.guild_roles.get(g))
                .and_then(|r| r.get(&id))
                .and_then(|v| v.get("color"))
                .and_then(crate::wire::uint)
                .unwrap_or(0x94a3b8);
            avatar = avatar.bg(gpui::rgb(if color == 0 { 0x94a3b8 } else { color as u32 }));
        } else {
            let url = self
                .stores
                .users
                .get(&id)
                .and_then(|u| u.get("avatar_url"))
                .and_then(|u| u.as_str())
                .map(str::to_owned);
            if let Some(image) = url.as_deref().and_then(|url| self.images.get(url, 32, cx)) {
                avatar = avatar.child(
                    gpui::img(image)
                        .size_full()
                        .rounded_full()
                        .object_fit(gpui::ObjectFit::Cover),
                );
            } else {
                avatar = avatar.child(text(
                    &item
                        .name
                        .chars()
                        .next()
                        .map(|c| c.to_uppercase().to_string())
                        .unwrap_or_default(),
                    14.0,
                    Theme::text_secondary(),
                ));
            }
        }
        div()
            .h(px(64.0))
            .pb(px(6.0))
            .child(
                div()
                    .id(gpui::ElementId::Name(format!("permission-pick-{role}-{id}").into()))
                    .h_full()
                    .w_full()
                    .px(px(12.0))
                    .rounded(px(12.0))
                    .border_1()
                    .border_color(if item.selected {
                        alpha(Theme::accent_primary(), 0.4)
                    } else {
                        Theme::border_subtle()
                    })
                    .bg(if item.selected {
                        Theme::accent_subtle()
                    } else {
                        alpha(Theme::surface_inset(), 0.4)
                    })
                    .when(disabled, |d| d.opacity(0.5))
                    .when(!disabled, |d| {
                        d.cursor_pointer().hover(|s| s.bg(Theme::interactive_hover()))
                    })
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if disabled {
                            return;
                        }
                        if let Some(form) = scope.form_mut(this) {
                            let items = if role {
                                &mut form.picker_roles
                            } else {
                                &mut form.picker_members
                            };
                            if let Some(row) = items.as_mut().and_then(|items| items.iter_mut().find(|r| r.id == id)) {
                                row.selected = !row.selected;
                            }
                        }
                        cx.notify();
                    }))
                    .flex()
                    .items_center()
                    .gap(px(8.0))
                    .child(avatar)
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .child(text(&item.name, 14.0, Theme::text_secondary())),
                    )
                    .child(
                        div()
                            .size(px(16.0))
                            .rounded(px(4.0))
                            .border_2()
                            .border_color(if item.selected {
                                tw::blue_500()
                            } else {
                                Theme::border_default()
                            })
                            .when(item.selected, |d| {
                                d.bg(tw::blue_500())
                                    .child(icon("icons/lucide-check.svg", 12.0, tw::white()))
                            }),
                    ),
            )
            .into_any_element()
    }

    pub(super) fn permission_prepare_search(&mut self, scope: Scope, cx: &mut Context<Self>) {
        let role = cx.new(|cx| {
            TextInput::new(tr("serverSettings.giveAccess.searchRolesPlaceholder"), false, cx).with_text_size(14.0)
        });
        let member = cx.new(|cx| {
            TextInput::new(tr("serverSettings.memberSelector.searchPlaceholder"), false, cx).with_text_size(14.0)
        });
        cx.subscribe(&role, |_, _, _: &crate::input::Edited, cx| cx.notify())
            .detach();
        cx.subscribe(&member, move |this, _, _: &crate::input::Edited, cx| {
            if let Some(form) = scope.form_mut(this) {
                form.search_request = form.search_request.wrapping_add(1);
                form.search_results = None;
                form.members_loading = false;
            }
            cx.notify();
        })
        .detach();
        cx.subscribe(&member, move |this, _, _: &crate::input::Submit, cx| {
            this.permission_search_members(scope, false, cx)
        })
        .detach();
        if let Some(form) = scope.form_mut(self) {
            form.role_search = Some(role);
            form.member_search = Some(member);
        }
    }

    pub(crate) fn permission_picker(&mut self, scope: Scope, cx: &mut Context<Self>) -> Option<AnyElement> {
        use crate::ui::dialog::{dialog_description, dialog_footer, dialog_header, dialog_title, Dialog};
        let form = scope.form(self)?;
        if !form.picker_open {
            return None;
        }
        let (roles, members, role_search, member_search, scroll, assigning) = (
            form.picker_roles.clone(),
            form.picker_members.clone(),
            form.role_search.clone(),
            form.member_search.clone(),
            form.picker_scroll.clone(),
            form.assigning,
        );
        let selected_roles = roles
            .as_deref()
            .unwrap_or_default()
            .iter()
            .filter(|r| r.selected)
            .count();
        let selected_members = members
            .as_deref()
            .unwrap_or_default()
            .iter()
            .filter(|r| r.selected)
            .count();
        let total = selected_roles + selected_members;
        let (members_loading, _members_cursor, search_results) = (
            form.members_loading,
            form.members_cursor.clone(),
            form.search_results.clone(),
        );
        let mut body = div().w_full().min_h_0().flex().flex_col().gap(px(16.0));
        if total > 0 {
            body = body.child(
                div()
                    .p(px(12.0))
                    .rounded(px(12.0))
                    .border_1()
                    .border_color(Theme::border_subtle())
                    .bg(alpha(Theme::surface_inset(), 0.4))
                    .child(text(
                        &tr("serverSettings.giveAccess.selectedItems"),
                        14.0,
                        Theme::text_secondary(),
                    ))
                    .child(
                        div().mt(px(12.0)).flex().flex_wrap().gap(px(8.0)).children(
                            roles
                                .as_deref()
                                .unwrap_or_default()
                                .iter()
                                .chain(members.as_deref().unwrap_or_default())
                                .filter(|r| r.selected)
                                .map(|item| {
                                    div()
                                        .px(px(10.0))
                                        .py(px(8.0))
                                        .rounded(px(8.0))
                                        .border_1()
                                        .border_color(alpha(tw::blue_500(), 0.3))
                                        .bg(alpha(tw::blue_500(), 0.1))
                                        .child(text(&item.name, 12.0, Theme::text_secondary()))
                                }),
                        ),
                    ),
            );
        }
        let mut columns = div()
            .w_full()
            .min_w_0()
            .flex()
            .gap(px(24.0))
            .when(self.viewport_w < 768.0, |d| d.flex_col());
        for (is_role, items, search) in [(true, roles, role_search), (false, members, member_search)] {
            let query = search
                .as_ref()
                .map(|i| i.read(cx).text().trim().to_lowercase())
                .unwrap_or_default();
            let mut column = div().flex_1().min_w_0().flex().flex_col().gap(px(12.0)).child(
                div()
                    .p(px(10.0))
                    .rounded(px(12.0))
                    .bg(alpha(Theme::surface_inset(), 0.4))
                    .border_1()
                    .border_color(Theme::border_subtle())
                    .child(text(
                        &tr(if is_role {
                            "serverSettings.giveAccess.rolesSection"
                        } else {
                            "serverSettings.memberSelector.members"
                        }),
                        12.0,
                        Theme::text_secondary(),
                    )),
            );
            if let Some(search) = search {
                column = column.child(
                    crate::ui::Field::new(
                        if is_role {
                            "permission-role-search"
                        } else {
                            "permission-member-search"
                        },
                        &search,
                    )
                    .box_height(36.0)
                    .icon("icons/solar-magnifer-bold-duotone.svg"),
                );
            }
            if !is_role && query.encode_utf16().count() >= 3 {
                column = column.child(
                    Button::new("permission-member-search-submit", "Enter ↵")
                        .variant(ButtonVariant::Outline)
                        .disabled(members_loading || assigning)
                        .on_click(cx.listener(move |this, _, _, cx| this.permission_search_members(scope, false, cx))),
                );
            } else if !is_role && !query.is_empty() {
                column = column.child(text(
                    tr("serverSettings.memberSelector.minChars"),
                    12.0,
                    Theme::text_muted(),
                ));
            }
            if let Some(items) = items {
                let items: Vec<_> = items
                    .into_iter()
                    .filter(|item| {
                        if !is_role {
                            search_results
                                .as_ref()
                                .map(|ids| ids.contains(&item.id))
                                .unwrap_or(true)
                        } else {
                            query.is_empty() || item.name.to_lowercase().contains(&query)
                        }
                    })
                    .collect();
                if items.is_empty() {
                    column = column.child(div().py(px(48.0)).child(text(
                        tr(if is_role {
                            "serverSettings.giveAccess.noRoles"
                        } else {
                            "serverSettings.memberSelector.noMembers"
                        }),
                        12.0,
                        Theme::text_muted(),
                    )));
                } else {
                    let count = items.len();
                    let handle = if is_role {
                        scope.form(self)?.role_list.clone()
                    } else {
                        scope.form(self)?.member_list.clone()
                    };
                    let wheel_handle = handle.clone();
                    column = column.child(
                        gpui::uniform_list(
                            if is_role {
                                "permissions-pick-roles"
                            } else {
                                "permissions-pick-members"
                            },
                            count,
                            cx.processor(move |this, range: std::ops::Range<usize>, _, cx| {
                                range
                                    .map(|i| this.permission_picker_row(scope, is_role, &items[i], assigning, cx))
                                    .collect::<Vec<_>>()
                            }),
                        )
                        .track_scroll(handle)
                        .w_full()
                        .h(px(320.0))
                        .on_scroll_wheel(cx.listener(move |this, _, _, cx| {
                            if !is_role
                                && -f32::from(wheel_handle.0.borrow().base_handle.offset().y) + 448.0
                                    >= count as f32 * 64.0
                            {
                                this.permission_search_members(scope, true, cx);
                            }
                        })),
                    );
                }
            } else {
                column = column.child(permission_skeleton());
            }
            if !is_role && members_loading {
                column = column.child(text(
                    tr("serverSettings.memberSelector.loadingMore"),
                    12.0,
                    Theme::text_muted(),
                ));
            }
            columns = columns.child(column);
        }
        body = body.child(columns);
        let view = cx.entity().downgrade();
        let cancel = cx.entity().downgrade();
        Some(
            Dialog::new("permission-give-access")
                .max_width(896.0)
                .on_dismiss(move |_, cx| {
                    let _ = view.update(cx, |this, cx| {
                        if let Some(form) = scope.form_mut(this) {
                            if !form.assigning {
                                form.picker_open = false;
                            }
                        }
                        cx.notify();
                    });
                })
                .child(
                    dialog_header()
                        .p(px(16.0))
                        .border_b_1()
                        .border_color(Theme::border_subtle())
                        .child(dialog_title(tr("serverSettings.giveAccess.title"), 18.0))
                        .child(dialog_description(tr("serverSettings.giveAccess.description"), 14.0)),
                )
                .child(
                    div()
                        .id("permission-picker-body")
                        .w_full()
                        .max_h(px((self.viewport_h * 0.65).max(180.0)))
                        .overflow_y_scroll()
                        .track_scroll(&scroll)
                        .p(px(16.0))
                        .child(body),
                )
                .child(
                    dialog_footer()
                        .flex()
                        .items_center()
                        .justify_between()
                        .gap(px(12.0))
                        .child(text(
                            &if total == 0 {
                                tr("serverSettings.giveAccess.selectPrompt").to_owned()
                            } else {
                                crate::i18n::format(
                                    "serverSettings.giveAccess.selectedSummary",
                                    &[
                                        ("roles", &selected_roles.to_string()),
                                        ("members", &selected_members.to_string()),
                                    ],
                                )
                            },
                            12.0,
                            Theme::text_secondary(),
                        ))
                        .child(
                            div()
                                .flex()
                                .gap(px(12.0))
                                .child(
                                    Button::new("permission-picker-cancel", tr("serverSettings.giveAccess.cancelBtn"))
                                        .variant(ButtonVariant::Outline)
                                        .disabled(assigning)
                                        .on_click(move |_, _, cx| {
                                            let _ = cancel.update(cx, |this, cx| {
                                                if let Some(form) = scope.form_mut(this) {
                                                    form.picker_open = false;
                                                }
                                                cx.notify();
                                            });
                                        }),
                                )
                                .child(
                                    Button::new(
                                        "permission-picker-assign",
                                        if assigning {
                                            tr("serverSettings.giveAccess.granting").to_owned()
                                        } else {
                                            crate::i18n::format(
                                                "serverSettings.giveAccess.grantAccess",
                                                &[("count", &total.to_string())],
                                            )
                                        },
                                    )
                                    .disabled(total == 0 || assigning)
                                    .on_click(cx.listener(
                                        move |this, _, _, cx| match scope {
                                            Scope::Channel => this.cs_assign(cx),
                                            Scope::Category => this.cats_assign(cx),
                                        },
                                    )),
                                ),
                        ),
                )
                .into_any_element(),
        )
    }
}
