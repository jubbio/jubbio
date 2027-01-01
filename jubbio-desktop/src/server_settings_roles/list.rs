//! The role list as `RoleList.tsx` / `RoleListItem.tsx` draw it: the header with the search, reorder and new-role
//! buttons, the reorder banner, the separator, the search badge and the iOS-style list of rows (colour circle,
//! name, badges, copy-id / delete buttons). Reorder mode drags rows like the web.
use super::*;
use crate::ui::{Button, ButtonSize, ButtonVariant, GifHover, Input, SimpleTooltip};

/// The row being dragged in reorder mode (its index in the working list).
pub(crate) struct RoleDrag {
    pub index: usize,
    pub name: String,
}

/// What follows the pointer while a row is dragged.
struct RoleDragLabel(String);

impl gpui::Render for RoleDragLabel {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
            .px(px(12.0))
            .py(px(8.0))
            .rounded(px(8.0))
            .shadow_md()
            .border_1()
            .border_color(Theme::border_default())
            .bg(Theme::surface_overlay())
            .text_size(px(14.0))
            .text_color(Theme::text_primary())
            .child(SharedString::from(self.0.clone()))
    }
}

/// The slate colour of a role without one.
fn dot_color(role: &Role) -> Rgba {
    if role.color == 0 {
        tw::slate_400()
    } else {
        rgb_u32(role.color_hex())
    }
}

fn role_preview_ready(id: &str, deleting: bool) -> bool {
    !deleting && id.bytes().all(|b| b.is_ascii_digit()) && id.parse::<i64>().is_ok_and(|n| n > 0)
}

#[cfg(test)]
#[test]
fn role_preview_requires_a_stable_server_identifier() {
    assert!(role_preview_ready("32949293", false));
    assert!(!role_preview_ready("32949293", true));
    for id in ["", "0", "+1", "-2", "qa-role", "900/12", "18446744073709551616"] {
        assert!(!role_preview_ready(id, false));
    }
}

impl HomeView {
    fn ss_role_section_title(&self, count: usize) -> AnyElement {
        let tr = crate::i18n::tr;
        div()
            .min_w_0()
            .child(
                crate::ui::SectionHeader::new(tr("roles.serverRoles"))
                    .icon("icons/solar-shield-bold-duotone.svg")
                    .chip(count.to_string())
                    .description(tr("roles.serverRolesDescription")),
            )
            .into_any_element()
    }

    /// `Button variant="outline" h-8 px-3 text-xs` of the toolbar.
    fn ss_role_toolbar_button(
        id: &'static str,
        label: &str,
        icon_path: &'static str,
        disabled: bool,
    ) -> gpui::Stateful<gpui::Div> {
        Button::new(id, label.to_owned())
            .variant(ButtonVariant::Outline)
            .size(ButtonSize::Sm)
            .icon(icon_path)
            .disabled(disabled)
            .into_div()
            .text_size(px(12.0))
            .bg(alpha(Theme::surface_raised(), 0.4))
    }

    pub(super) fn ss_role_list_view(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let tr = crate::i18n::tr;
        let Some(state) = self.server_settings.as_ref() else { return div().into_any_element() };
        let scroll = state.content_scroll.clone();
        let rs = state.roles.as_ref().expect("roles");
        if let Some(error) = &rs.error {
            return div()
                .flex()
                .flex_col()
                .gap(px(12.0))
                .child(SharedString::from(error.clone()))
                .child(Button::new("ss-roles-retry", tr("common.retry")).on_click(cx.listener(|this, _, _, cx| {
                    if let Some(guild) = this.server_settings.as_ref().map(|s| s.guild_id.clone()) {
                        this.ss_load_roles(guild, cx);
                    }
                })))
                .into_any_element();
        }
        let reordering = rs.reordering.clone();
        let reorder_saving = rs.reorder_saving;
        let search = rs.search.clone();
        let search_open = rs.search_open;
        let loading = rs.roles.is_none();
        let roles = rs.roles.clone().unwrap_or_default();
        let total = roles.len();
        let originals: Vec<String> = roles.iter().map(|r| r.id.clone()).collect();
        let is_reordering = reordering.is_some();
        let base = reordering.unwrap_or(roles);
        let query = search.read(cx).text().trim().to_lowercase();
        let shown: Vec<(usize, Role)> = base
            .iter()
            .cloned()
            .enumerate()
            .filter(|(_, r)| query.is_empty() || r.name.to_lowercase().contains(&query))
            .collect();
        let copied = rs.copied.clone();

        // ---- header ----
        let toggle = if search_open {
            let focus = search.clone();
            div()
                .flex()
                .items_center()
                .gap(px(6.0))
                .child(
                    div().w(px(192.0)).child(
                        Input::new("ss-roles-search")
                            .height(32.0)
                            .icon("icons/solar-magnifer-bold-duotone.svg")
                            .on_press(move |_, window, cx| focus.read(cx).focus(window))
                            .child(div().flex_1().min_w_0().child(search.clone())),
                    ),
                )
                .child(
                    Button::frame("ss-roles-search-close")
                        .size(px(32.0))
                        .flex_none()
                        .rounded(px(8.0))
                        .cursor_pointer()
                        .hover(|s| s.bg(alpha(Theme::surface_overlay(), 0.5)))
                        .child(icon("icons/lucide-x.svg", 14.0, Theme::text_tertiary()))
                        .on_click(cx.listener(|this, _, _, cx| this.ss_role_close_search(cx))),
                )
                .into_any_element()
        } else {
            Button::frame("ss-roles-search-open")
                .size(px(32.0))
                .flex_none()
                .rounded(px(8.0))
                .when(is_reordering, |b| b.opacity(0.5))
                .when(!is_reordering, |b| {
                    b.cursor_pointer().hover(|s| s.bg(alpha(Theme::surface_overlay(), 0.5)))
                })
                .child(icon("icons/solar-magnifer-bold-duotone.svg", 14.0, Theme::text_tertiary()))
                .on_click(cx.listener(|this, _, window, cx| {
                    if this.server_settings.as_ref().and_then(|s| s.roles.as_ref()).is_some_and(|r| r.reordering.is_some()) {
                        return;
                    }
                    if let Some(rs) = this.server_settings.as_mut().and_then(|s| s.roles.as_mut()) {
                        rs.search_open = true;
                        rs.search.read(cx).focus(window);
                    }
                    cx.notify();
                }))
                .into_any_element()
        };
        let reorder_controls = if is_reordering {
            div()
                .flex()
                .items_center()
                .gap(px(8.0))
                .child(
                    Self::ss_role_toolbar_button(
                        "ss-role-reorder-cancel",
                        tr("roles.cancel"),
                        "icons/solar-restart-bold-duotone.svg",
                        false,
                    )
                    .on_click(cx.listener(|this, _, _, cx| this.ss_role_reorder_cancel(cx))),
                )
                .child(
                    crate::guild_admin_tools::guild_action(
                        "ss-role-reorder-save",
                        if reorder_saving { tr("roles.saving") } else { tr("roles.save") },
                        "icons/solar-diskette-bold-duotone.svg",
                        false,
                        reorder_saving,
                        |this, _, _, cx| this.ss_role_reorder_save(cx),
                        cx,
                    ).min_h(px(32.)).text_size(px(12.)).line_height(px(16.)),
                )
                .into_any_element()
        } else {
            Self::ss_role_toolbar_button(
                "ss-role-reorder",
                tr("roles.reorder"),
                "icons/solar-hamburger-menu-bold-duotone.svg",
                loading || total <= 1,
            )
            .on_click(cx.listener(|this, _, _, cx| this.ss_role_reorder_start(cx)))
            .into_any_element()
        };
        let create = crate::guild_admin_tools::guild_action(
            "ss-role-create",
            if loading { tr("roles.loading") } else { tr("roles.newRoleButton") },
            "icons/lucide-plus.svg",
            false,
            loading || is_reordering,
            |this, _, _, cx| this.ss_role_open_create(cx),
            cx,
        ).min_h(px(32.)).text_size(px(12.)).line_height(px(16.));
        let header = div()
            .flex()
            .flex_wrap()
            .gap(px(12.))
            .items_center()
            .justify_between()
            .child(self.ss_role_section_title(total))
            .child(div().flex().flex_wrap().min_w_0().items_center().gap(px(8.0)).child(toggle).child(reorder_controls).child(create));

        // ---- reorder banner ----
        let banner = is_reordering.then(|| {
            div()
                .rounded(px(12.0))
                .border_1()
                .border_color(alpha(Theme::accent_primary(), 0.3))
                .bg(Theme::accent_subtle())
                .p(px(10.0))
                .flex()
                .items_center()
                .gap(px(12.0))
                .child(icon("icons/solar-hamburger-menu-bold-duotone.svg", 20.0, Theme::accent_primary_text()))
                .child(
                    div()
                        .flex_1()
                        .child(
                            div()
                                .mb(px(4.0))
                                .text_size(px(14.0))
                                .line_height(px(20.0))
                                .font(crate::theme::inter(FontWeight::MEDIUM))
                                .text_color(Theme::accent_primary_text())
                                .child(tr("roles.reorderModeActive")),
                        )
                        .child(
                            div()
                                .text_size(px(12.0))
                                .line_height(px(16.0))
                                .text_color(alpha(Theme::accent_primary_text(), 0.8))
                                .child(tr("roles.reorderModeActiveDescription")),
                        ),
                )
        });

        // ---- search feedback ----
        let badge = (!query.is_empty()).then(|| {
            div()
                .flex()
                .items_center()
                .gap(px(8.0))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(6.0))
                        .px(px(12.0))
                        .py(px(4.0))
                        .rounded_full()
                        .border_1()
                        .border_color(Theme::border_default())
                        .bg(alpha(Theme::surface_overlay(), 0.6))
                        .text_size(px(12.0))
                        .line_height(px(16.0))
                        .text_color(Theme::text_secondary())
                        .child(icon("icons/solar-magnifer-bold-duotone.svg", 12.0, Theme::text_tertiary()))
                        .child(
                            div()
                                .font(crate::theme::inter(FontWeight::MEDIUM))
                                .child(SharedString::from(shown.len().to_string())),
                        )
                        .child(tr("roles.rolesFound")),
                )
                .child(
                    Button::frame("ss-roles-show-all")
                        .px(px(10.0))
                        .py(px(4.0))
                        .rounded(px(6.0))
                        .text_size(px(12.0))
                        .line_height(px(16.0))
                        .text_color(Theme::text_tertiary())
                        .cursor_pointer()
                        .hover(|s| s.bg(alpha(Theme::surface_overlay(), 0.6)).text_color(Theme::text_secondary()))
                        .child(tr("roles.showAll"))
                        .on_click(cx.listener(|this, _, _, cx| this.ss_role_close_search(cx))),
                )
        });

        // ---- the list ----
        let frame = || {
            div()
                .w_full()
                .rounded(px(12.0))
                .border_1()
                .border_color(Theme::border_default())
                .bg(alpha(Theme::surface_raised(), 0.5))
                .overflow_hidden()
                .flex()
                .flex_col()
        };
        let list = if loading {
            let mut skeleton = frame();
            for index in 0..3 {
                skeleton = skeleton.child(
                    div()
                        .px(px(16.0))
                        .py(px(12.0))
                        .flex()
                        .items_center()
                        .gap(px(12.0))
                        .when(index < 2, |row| row.border_b_1().border_color(Theme::border_default()))
                        .child(div().size(px(32.0)).rounded_full().bg(Theme::surface_inset()))
                        .child(
                            div()
                                .flex_1()
                                .flex()
                                .flex_col()
                                .gap(px(6.0))
                                .child(div().h(px(16.0)).w(px(96.0)).rounded(px(4.0)).bg(Theme::surface_inset()))
                                .child(div().h(px(12.0)).w(px(64.0)).rounded(px(4.0)).bg(Theme::surface_inset())),
                        )
                        .child(div().size(px(32.0)).rounded(px(8.0)).bg(Theme::surface_inset())),
                );
            }
            skeleton.into_any_element()
        } else if is_reordering {
            let mut column = frame();
            let last_id = shown.last().map(|(_, r)| r.id.clone());
            for (index, role) in &shown {
                let last = last_id.as_deref() == Some(role.id.as_str());
                column = column.child(self.ss_role_row(*index, role, last, true, &originals, copied.as_deref(), cx));
            }
            column.into_any_element()
        } else {
            let last_id = shown.last().map(|(_, r)| r.id.clone());
            let copied_for = copied.clone();
            let originals_for = originals.clone();
            let rows = crate::scroll_cull::cull::rows(
                window,
                cx,
                self,
                &scroll,
                "ss-roles-row",
                &shown,
                |(_, role)| role.id.clone(),
                None,
                move |this, (index, role), cx| {
                    let last = last_id.as_deref() == Some(role.id.as_str());
                    this.ss_role_row(*index, role, last, false, &originals_for, copied_for.as_deref(), cx)
                },
            );
            frame().children(rows).into_any_element()
        };

        div()
            .w_full()
            .flex()
            .flex_col()
            .gap(px(16.0))
            .child(header)
            .children(banner)
            .child(crate::server_settings::separator())
            .children(badge)
            .child(list)
            .into_any_element()
    }

    /// `RoleListItem`.
    #[allow(clippy::too_many_arguments)]
    fn ss_role_row(
        &mut self,
        index: usize,
        role: &Role,
        last: bool,
        reordering: bool,
        originals: &[String],
        copied: Option<&str>,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let tr = crate::i18n::tr;
        let is_all = role.is_all() || role.position == 0;
        let admin = role.permissions & perms::ADMINISTRATOR != 0;
        let secondary = self.admin_secondary_color(&role.id);
        let deleting = self.server_settings.as_ref().and_then(|s| s.roles.as_ref())
            .is_some_and(|r| r.deleting.as_ref() == Some(&role.id));
        // React: `sm` follows the window, `@2xl` the row itself (1px card border and 16px padding on each side).
        let wide = self.viewport_w >= 640.;
        let compact = !wide;
        let duplicate_label = self.ss_content_width() - 34. >= 672.;
        let preview_enabled = role_preview_ready(&role.id, deleting);
        let role_for_edit = role.clone();
        let hover_key = format!("ss-role-{}", role.id);
        let role_icon = role.icon.as_ref().filter(|_| !is_all).map(|icon| self.role_icon_image(icon, 16.0, &hover_key, cx));
        let role_id = role.id.clone();
        let original = originals.iter().position(|id| *id == role.id);
        let changed = reordering && original.is_some_and(|old| old != index);

        let badges = (!reordering && !compact).then(|| {
            let mut row = div().mt(px(4.0)).flex().items_center().gap(px(6.0));
            let tag = |text: &str, color: Rgba| {
                div()
                    .text_size(px(10.0))
                    .line_height(px(15.0))
                    .text_color(color)
                    .child(SharedString::from(text.to_owned()))
            };
            if role.hoist {
                row = row.child(tag(tr("roles.visible"), tw::emerald_400()));
            }
            if role.mentionable {
                row = row.child(tag(tr("roles.taggable"), tw::blue_400()));
            }
            if role.is_default {
                row = row.child(tag(tr("roles.default"), tw::violet_400()));
            }
            if !is_all {
                row = row.child(tag(
                    &crate::i18n::format("roles.position", &[("pos", &role.position.to_string())]),
                    Theme::text_muted(),
                ));
            }
            row
        });
        let order_note = (reordering && !is_all).then(|| {
            div()
                .mt(px(2.0))
                .flex()
                .text_size(px(10.0))
                .line_height(px(15.0))
                .child(
                    div()
                        .text_color(if changed { Theme::accent_primary_text() } else { Theme::text_muted() })
                        .child(SharedString::from(format!("#{index}"))),
                )
                .when(changed, |note| {
                    note.child(
                        div()
                            .text_color(Theme::text_muted())
                            .child(SharedString::from(format!(" ← #{}", original.unwrap_or(0)))),
                    )
                })
        });

        let actions = (!reordering).then(|| {
            let is_copied = copied == Some(role.id.as_str());
            let copy_id = role.id.clone();
            let mut group = div().flex().items_center().gap(px(if compact { 3. } else { 6. })).flex_none();
            let copy = Button::frame(SharedString::from(format!("ss-role-copy-{}", role.id)))
                    .debug_selector(|| format!("ss-role-copy-{}", role.id))
                    .size(px(32.0))
                    .rounded(px(8.0))
                    .bg(alpha(Theme::surface_inset(), 0.3))
                    .cursor_pointer()
                    .hover(|s| s.bg(alpha(Theme::surface_inset(), 0.5)))
                    .simple_tooltip(SharedString::from(format!("ss-role-copy-tip-{}", role.id)), tr("roles.copyId"))
                    .child(if is_copied {
                        icon(crate::ui::action_icons::CHECK, 16.0, tw::emerald_400()).into_any_element()
                    } else {
                        icon(crate::ui::action_icons::COPY, 16.0, Theme::text_tertiary()).into_any_element()
                    })
                    .on_click(cx.listener(move |this, _, _, cx| {
                        cx.stop_propagation();
                        this.ss_role_copy_id(copy_id.clone(), cx);
                    }));
            let preview_id = role.id.clone();
            let preview_name = role.name.clone();
            group = group.child(
                Button::frame(SharedString::from(format!("ss-role-view-{}", role.id)))
                    .debug_selector(|| format!("ss-role-view-{}", role.id))
                    .h(px(32.0)).px(px(8.)).gap(px(6.)).rounded(px(8.0))
                    .bg(alpha(Theme::surface_inset(), 0.3)).text_size(px(12.)).text_color(Theme::text_secondary())
                    .when(preview_enabled, |b| b.cursor_pointer().hover(|s| s.bg(Theme::interactive_hover()).text_color(Theme::accent_primary_text())))
                    .when(!preview_enabled, |b| b.opacity(0.5))
                    .simple_tooltip(SharedString::from(format!("ss-role-view-tip-{}", role.id)), tr("roleView.action"))
                    .child(icon(crate::ui::action_icons::PREVIEW, 16.0, Theme::text_secondary()))
                    .when(wide, |d| d.child(tr("roleView.action")))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        cx.stop_propagation();
                        if preview_enabled { this.preview_guild_role(preview_id.clone(), preview_name.clone(), cx); }
                    })),
            );
            if !is_all {
                let duplicate_id = role.id.clone();
                group = group.child(
                    Button::frame(SharedString::from(format!("ss-role-duplicate-{}", role.id)))
                        .debug_selector(|| format!("ss-role-duplicate-{}", role.id))
                        .h(px(32.0)).px(px(8.)).gap(px(6.)).rounded(px(8.0))
                        .bg(alpha(Theme::surface_inset(), 0.3)).text_size(px(12.)).text_color(Theme::text_secondary())
                        .when(!deleting, |b| b.cursor_pointer().hover(|s| s.bg(Theme::interactive_hover()).text_color(Theme::accent_primary_text())))
                        .when(deleting, |b| b.opacity(0.5))
                        .simple_tooltip(SharedString::from(format!("ss-role-duplicate-tip-{}", role.id)), tr("guildTools.duplicate"))
                        .child(icon("icons/solar-layers-bold-duotone.svg", 16.0, Theme::text_secondary()))
                        .when(duplicate_label, |d| d.child(tr("guildTools.duplicate")))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            cx.stop_propagation();
                            this.duplicate_role_draft(&duplicate_id, cx);
                        })),
                );
            }
            group = group.child(copy);
            if !is_all {
                group = group.child(
                    Button::frame(SharedString::from(format!("ss-role-del-{}", role.id)))
                        .size(px(32.0))
                        .rounded(px(8.0))
                        .bg(alpha(tw::red_500(), 0.1))
                        .cursor_pointer()
                        .hover(|s| s.bg(alpha(tw::red_500(), 0.2)))
                        .child(icon("icons/solar-trash-bin-trash-bold-duotone.svg", 16.0, tw::red_400()))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            cx.stop_propagation();
                            if let Some(rs) = this.server_settings.as_mut().and_then(|s| s.roles.as_mut()) {
                                rs.confirm_delete = Some(role_id.clone());
                            }
                            cx.notify();
                        })),
                );
            }
            group.when(!compact, |d| d.child(icon("icons/lucide-arrow-right.svg", 16.0, Theme::text_muted())))
        });

        let mut row = div()
            .id(SharedString::from(hover_key.clone()))
            .debug_selector(|| hover_key.clone())
            .gif_hover(hover_key)
            .w_full().min_w_0()
            .flex()
            .items_center()
            .gap(px(if compact { 6. } else { 12. }))
            .px(px(if compact { 8. } else { 16. }))
            .py(px(12.0))
            .when(!last, |row| row.border_b_1().border_color(Theme::border_default()));
        if reordering {
            if is_all {
                row = row.opacity(0.5);
            } else {
                let drag = RoleDrag { index, name: role.name.clone() };
                row = row
                    .cursor_grab()
                    .hover(|s| s.bg(alpha(Theme::surface_overlay(), 0.5)))
                    .on_drag(drag, |drag, _, _, cx| cx.new(|_| RoleDragLabel(drag.name.clone())))
                    .drag_over::<RoleDrag>(|style, _, _, _| style.bg(alpha(Theme::accent_subtle(), 0.5)))
                    .on_drop(cx.listener(move |this, drag: &RoleDrag, _, cx| this.ss_role_reorder_drop(drag.index, index, cx)));
            }
        } else {
            row = row
                .cursor_pointer()
                .hover(|s| s.bg(alpha(Theme::surface_overlay(), 0.5)))
                .on_click(cx.listener(move |this, _, _, cx| this.ss_role_open_edit(role_for_edit.clone(), cx)));
        }
        row.when(reordering && !is_all, |row| {
            row.child(
                div()
                    .flex_none()
                    .ml(px(-4.0))
                    .child(icon("icons/solar-hamburger-menu-bold-duotone.svg", 16.0, Theme::text_tertiary())),
            )
        })
        .child(
            div()
                .size(px(32.0))
                .flex_none()
                .rounded_full()
                .border_2()
                .border_color(Theme::border_subtle())
                .bg(dot_color(role))
                .when_some(secondary, |d, end| d.bg(super::settings::gradient(role.color_hex(), end)))
                .shadow_lg(),
        )
        .child(
            div()
                .flex_1()
                .min_w_0()
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(8.0))
                        .child(
                            div().min_w_0()
                                .truncate()
                                .text_size(px(14.0))
                                .line_height(px(20.0))
                                .font(crate::theme::inter(FontWeight::MEDIUM))
                                .text_color(Theme::text_secondary())
                                .child(self.admin_role_name(&role.id, &role.name, role.color_hex())),
                        )
                        .children(role_icon)
                        .when(admin, |line| {
                            line.child(
                                div()
                                    .flex_none()
                                    .flex()
                                    .items_center()
                                    .gap(px(2.0))
                                    .px(px(6.0))
                                    .rounded_full()
                                    .border_1()
                                    .border_color(alpha(tw::yellow_500(), 0.4))
                                    .bg(alpha(tw::yellow_500(), 0.1))
                                    .text_size(px(10.0))
                                    .line_height(px(16.0))
                                    .font(crate::theme::inter(FontWeight::MEDIUM))
                                    .text_color(tw::yellow_400())
                                    .child(icon("icons/solar-crown-bold-duotone.svg", 10.0, tw::yellow_400()))
                                    .when(!compact, |b| b.child("Admin")),
                            )
                        }),
                )
                .children(badges)
                .children(order_note),
        )
        .children(actions)
        .when(reordering && !is_all, |row| {
            row.child(
                div()
                    .flex_none()
                    .child(icon("icons/solar-hamburger-menu-bold-duotone.svg", 16.0, Theme::text_muted())),
            )
        })
        .into_any_element()
    }

    pub(super) fn ss_role_close_search(&mut self, cx: &mut Context<Self>) {
        if let Some(rs) = self.server_settings.as_mut().and_then(|s| s.roles.as_mut()) {
            rs.search_open = false;
            rs.search.update(cx, |input, cx| input.set_text("", cx));
        }
        cx.notify();
    }

    /// Copies the role id and shows the check for a moment (`handleCopyId`).
    fn ss_role_copy_id(&mut self, id: String, cx: &mut Context<Self>) {
        if id.trim().is_empty() {
            self.toast(crate::auth::ToastKind::Error, crate::i18n::tr("server.copyFailed"), "", cx);
            return;
        }
        cx.write_to_clipboard(gpui::ClipboardItem::new_string(id.clone()));
        let copied = cx.read_from_clipboard().and_then(|entry| entry.text()).as_deref() == Some(id.as_str());
        let request = crate::navigation::next_request_epoch();
        if let Some(rs) = self.server_settings.as_mut().and_then(|s| s.roles.as_mut()) {
            rs.copy_request = request;
            rs.copied = copied.then_some(id.clone());
        }
        if !copied {
            self.toast(crate::auth::ToastKind::Error, crate::i18n::tr("server.copyFailed"), "", cx);
            cx.notify();
            return;
        }
        self.toast(crate::auth::ToastKind::Success, crate::i18n::tr("roles.idCopied"), "", cx);
        cx.notify();
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(std::time::Duration::from_millis(1500)).await;
            let _ = this.update(cx, |this, cx| {
                if let Some(rs) = this.server_settings.as_mut().and_then(|s| s.roles.as_mut()) {
                    if rs.copy_request == request && rs.copied.as_deref() == Some(id.as_str()) {
                        rs.copied = None;
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// Dropping a row on another moves it there; the `@all` role neither moves nor is displaced.
    pub(super) fn ss_role_reorder_drop(&mut self, from: usize, to: usize, cx: &mut Context<Self>) {
        let Some(working) = self
            .server_settings
            .as_mut()
            .and_then(|s| s.roles.as_mut())
            .and_then(|rs| rs.reordering.as_mut())
        else {
            return;
        };
        if from == 0 || to == 0 || from == to || from >= working.len() || to >= working.len() {
            return;
        }
        let role = working.remove(from);
        working.insert(to, role);
        cx.notify();
    }
}
