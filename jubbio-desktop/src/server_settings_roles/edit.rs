//! The role edit form as `RoleEditForm.tsx` draws it: the header with the back button, the three tabs and, under
//! them, `RoleGeneralSettings` (name, colour, setting rows, danger zone), `RolePermissionsSettings` (administrator
//! card, search, granted summary, category pills and the permission groups) and `RoleMembersManagement` (the
//! members of the role, the member assigner, the bulk remove dialog).
use super::*;
use crate::rest::guilds::GuildMemberListItem;
use crate::ui::{Button, ButtonSize, ButtonVariant, Checkbox, ConfirmDialog, Dialog, Input, SimpleTooltip, Switch};
use std::collections::HashSet;

/// `CATEGORY_KEYS` of the web: the permission groups in the order the pills and the sections use.
fn category_description(key: &str) -> Option<&'static str> {
    Some(match key {
        "important" => "roles.categoryImportant",
        "members" => "roles.categoryMembers",
        "messages" => "roles.categoryMessages",
        "threads" => "roles.categoryThreads",
        "voice" => "roles.categoryVoice",
        "video" => "roles.categoryVideo",
        "channels" => "roles.categoryChannels",
        "events" => "roles.categoryEvents",
        "groups" => "roles.categoryGroups",
        _ => return None,
    })
}

/// The inline member assigner (`InlineMemberAssigner`): where it opened, its search box and results.
pub struct MemberAssigner {
    pub at: gpui::Point<gpui::Pixels>,
    pub search: Entity<TextInput>,
    pub results: Vec<GuildMemberListItem>,
    pub loading: bool,
    pub assigning: Option<i64>,
    pub request: u64,
}

/// `RemoveMembersFromRoleModal`: the members ticked for removal and its filter.
pub struct BulkRemove {
    pub selected: HashSet<i64>,
    pub query: Entity<TextInput>,
}

/// `PRESET_COLORS` of the web.
const NAME_MAX: usize = ROLE_NAME_MAX;
const PAGE_SIZE: i64 = 50;

fn text_input(placeholder: &str, cx: &mut Context<HomeView>) -> Entity<TextInput> {
    let input = cx.new(|cx| TextInput::new(placeholder.to_owned(), false, cx).with_placeholder_alpha(1.0));
    cx.subscribe(&input, |_, _, _: &Edited, cx| cx.notify()).detach();
    input
}

impl HomeView {
    /// The inputs and handles of a new form that are not part of the role itself.
    pub(super) fn ss_role_form_extras(&self, cx: &mut Context<Self>) -> (Entity<TextInput>, gpui::ScrollHandle) {
        (text_input(crate::i18n::tr("roles.searchPermission"), cx), gpui::ScrollHandle::new())
    }

    pub(super) fn ss_role_form_mut(&mut self) -> Option<&mut RoleForm> {
        self.server_settings.as_mut().and_then(|s| s.roles.as_mut()).and_then(|r| r.form.as_mut())
    }

    pub(super) fn ss_role_form_view(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let rs = self.server_settings.as_ref().and_then(|s| s.roles.as_ref()).expect("roles");
        let form = rs.form.as_ref().expect("form");
        let editing = form.editing_id.is_some();
        let tab = form.tab;
        let position_zero = form.orig.as_ref().is_some_and(|o| o.is_all());
        let name = form.orig.as_ref().map(|o| o.name.clone()).unwrap_or_default();
        let tr = crate::i18n::tr;
        let title = if editing {
            crate::i18n::format("roles.editRole", &[("name", &name)])
        } else {
            tr("roles.createNewRole").to_owned()
        };
        let description = tr(if editing { "roles.editRoleDescription" } else { "roles.createRoleDescription" });

        let body = match tab {
            "permissions" => self.ss_role_permissions(window, cx),
            "members" if !position_zero => self.ss_role_members(cx),
            _ => self.ss_role_general(window, cx),
        };

        // `border-b`, tabs `px-4 py-2.5 text-sm font-medium rounded-t-lg`
        let mut tabs = vec![("general", tr("roles.generalFull")), ("permissions", tr("roles.permissions"))];
        if !position_zero {
            tabs.push(("members", tr("roles.membersFull")));
        }
        let mut tab_bar = div().flex().gap(px(4.0)).border_b_1().border_color(Theme::border_default());
        for (id, label) in tabs {
            let active = tab == id;
            tab_bar = tab_bar.child(
                div()
                    .id(SharedString::from(format!("ss-role-tab-{id}")))
                    .px(px(16.0))
                    .py(px(10.0))
                    .rounded_t(px(8.0))
                    .cursor_pointer()
                    .text_size(px(14.0))
                    .line_height(px(20.0))
                    .font(crate::theme::inter(FontWeight::MEDIUM))
                    .whitespace_nowrap()
                    .when(active, |tab| {
                        tab.bg(alpha(Theme::surface_overlay(), 0.7))
                            .border_b_2()
                            .border_color(Theme::accent_primary())
                            .text_color(Theme::text_secondary())
                    })
                    .when(!active, |tab| {
                        tab.text_color(Theme::text_tertiary())
                            .hover(|s| s.bg(alpha(Theme::surface_overlay(), 0.3)).text_color(Theme::text_secondary()))
                    })
                    .on_click(cx.listener(move |this, _, _, cx| {
                        let mut load = None;
                        if let Some(f) = this.ss_role_form_mut() {
                            f.tab = id;
                            if id == "members" && f.members.is_none() {
                                load = f.editing_id.clone();
                            }
                        }
                        if let Some(role) = load {
                            this.ss_role_load_members(role, cx);
                        }
                        cx.notify();
                    }))
                    .child(SharedString::from(label.to_owned())),
            );
        }

        div()
            .w_full()
            .flex()
            .flex_col()
            .gap(px(24.0))
            .child(
                div()
                    .pt(px(8.0))
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap(px(12.0))
                    .child(
                        div()
                            .min_w_0()
                            .child(
                                div()
                                    .truncate()
                                    .text_size(px(18.0))
                                    .line_height(px(28.0))
                                    .font(crate::theme::inter(FontWeight::SEMIBOLD))
                                    .text_color(Theme::text_secondary())
                                    .child(SharedString::from(title)),
                            )
                            .child(
                                div()
                                    .mt(px(4.0))
                                    .text_size(px(14.0))
                                    .line_height(px(20.0))
                                    .text_color(Theme::text_tertiary())
                                    .child(description),
                            ),
                    )
                    .child(
                        Button::frame("ss-role-back")
                            .h(px(36.0))
                            .px(px(16.0))
                            .gap(px(6.0))
                            .flex_none()
                            .rounded(px(8.0))
                            .border_1()
                            .border_color(Theme::border_default())
                            .bg(alpha(Theme::surface_raised(), 0.4))
                            .text_size(px(14.0))
                            .line_height(px(20.0))
                            .font(crate::theme::inter(FontWeight::MEDIUM))
                            .text_color(Theme::text_secondary())
                            .cursor_pointer()
                            .hover(|s| s.bg(alpha(Theme::surface_overlay(), 0.6)))
                            .on_click(cx.listener(|this, _, _, cx| this.ss_role_close_form(cx)))
                            .child(icon("icons/lucide-arrow-left.svg", 14.0, Theme::text_secondary()))
                            .child(tr("roles.goBackFull")),
                    ),
            )
            .child(tab_bar)
            .child(body)
            .into_any_element()
    }

    // ---- RoleGeneralSettings ---------------------------------------------------------------------------------

    /// A card: the `bg-surface-inset/30` strip with the title and description over the body.
    fn ss_role_card(&self, title: &str, desc: &str, body: AnyElement, gradient: Option<Rgba>) -> AnyElement {
        let mut card = div().w_full().rounded(px(12.0)).border_1().border_color(Theme::border_default()).overflow_hidden();
        card = match gradient {
            // `linear-gradient(to left, <colour>20, transparent 40%)`
            Some(color) => card.bg(gpui::linear_gradient(
                270.0,
                gpui::linear_color_stop(alpha(color, 0.125), 0.0),
                gpui::linear_color_stop(alpha(color, 0.0), 0.4),
            )),
            None => card.bg(alpha(Theme::surface_overlay(), 0.4)),
        };
        card.child(
            div()
                .px(px(16.0))
                .py(px(12.0))
                .bg(alpha(Theme::surface_inset(), 0.3))
                .border_b_1()
                .border_color(alpha(Theme::border_default(), 0.5))
                .child(
                    div()
                        .text_size(px(16.0))
                        .line_height(px(24.0))
                        .font(crate::theme::inter(FontWeight::SEMIBOLD))
                        .text_color(Theme::text_primary())
                        .child(SharedString::from(title.to_owned())),
                )
                .child(
                    div()
                        .mt(px(2.0))
                        .text_size(px(12.0))
                        .line_height(px(16.0))
                        .text_color(Theme::text_muted())
                        .child(SharedString::from(desc.to_owned())),
                ),
        )
        .child(body)
        .into_any_element()
    }

    /// `RoleSettingItem`: a clickable row with a gradient from the right while on, and the switch.
    #[allow(clippy::too_many_arguments)]
    fn ss_role_setting_item(
        &self,
        id: &'static str,
        title: &str,
        desc: &str,
        checked: bool,
        disabled: bool,
        reason: &str,
        accent: Rgba,
        set: fn(&mut RoleForm, bool),
        last: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let toggle = move |this: &mut HomeView, cx: &mut Context<HomeView>| {
            if disabled {
                return;
            }
            if let Some(form) = this.ss_role_form_mut() {
                set(form, !checked);
                cx.notify();
            }
        };
        let mut row = div()
            .id(SharedString::from(format!("ss-role-item-{id}")))
            .w_full()
            .flex()
            .items_center()
            .justify_between()
            .py(px(10.0))
            .px(px(16.0))
            .when(!last, |row| row.border_b_1().border_color(alpha(Theme::border_default(), 0.5)))
            .when(disabled, |row| row.opacity(0.6))
            .when(!disabled, |row| {
                row.cursor_pointer().hover(|s| s.bg(alpha(Theme::surface_overlay(), 0.5)))
            })
            .on_click(cx.listener(move |this, _, _, cx| toggle(this, cx)));
        if checked {
            // `linear-gradient(to left, <accent>25, transparent 50%)`
            row = row.bg(gpui::linear_gradient(
                270.0,
                gpui::linear_color_stop(alpha(accent, 0.145), 0.0),
                gpui::linear_color_stop(alpha(accent, 0.0), 0.5),
            ));
        }
        row.child(
            div()
                .flex_1()
                .min_w_0()
                .pr(px(12.0))
                .child(
                    div()
                        .text_size(px(14.0))
                        .line_height(px(17.5))
                        .font(crate::theme::inter(FontWeight::MEDIUM))
                        .text_color(Theme::text_secondary())
                        .child(SharedString::from(title.to_owned())),
                )
                .child(
                    div()
                        .mt(px(2.0))
                        .text_size(px(12.0))
                        .line_height(px(16.5))
                        .text_color(Theme::text_muted())
                        .child(SharedString::from(desc.to_owned())),
                )
                .when(disabled && !reason.is_empty(), |text| {
                    text.child(
                        div()
                            .mt(px(2.0))
                            .italic()
                            .text_size(px(12.0))
                            .line_height(px(16.0))
                            .text_color(Theme::text_muted())
                            .child(SharedString::from(reason.to_owned())),
                    )
                }),
        )
        .child(
            Switch::new(SharedString::from(format!("ss-role-sw-{id}")), checked)
                .disabled(disabled)
                .on_toggle(cx.listener(move |this, _, _, cx| {
                    cx.stop_propagation();
                    toggle(this, cx);
                })),
        )
        .into_any_element()
    }

    fn ss_role_general(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let tr = crate::i18n::tr;
        let rs = self.server_settings.as_ref().and_then(|s| s.roles.as_ref()).expect("roles");
        let form = rs.form.as_ref().expect("form");
        let is_all = form.orig.as_ref().is_some_and(|o| o.is_all());
        let color = form.color;
        let name_input = form.name.clone();
        let name_len = name_input.read(cx).text().chars().count();
        let (hoist, mentionable, is_default, is_primary) = (form.hoist, form.mentionable, form.is_default, form.is_primary);
        let editing_role = form.orig.clone().filter(|_| form.editing_id.is_some());
        let editing_id = form.editing_id.clone();
        let picker = form.color_picker.as_ref().map(|(at, input)| (*at, input.clone()));
        let picker_hue = form.color_hue;
        let picker_color = form.color;
        let deleting = form.deleting;

        // the name: `flex items-center gap-1 bg-surface-overlay/40 border rounded-md px-2.5` with the emoji button
        let focused = name_input.read(cx).is_focused(window);
        let focus = name_input.clone();
        let emoji_target = name_input.clone();
        let name_box = div()
            .id("ss-role-name-box")
            .relative()
            .flex()
            .items_center()
            .gap(px(4.0))
            .px(px(10.0))
            .h(px(36.0))
            .rounded(px(8.0))
            .border_1()
            .border_color(if focused { alpha(tw::blue_400(), 0.7) } else { Theme::border_default() })
            .bg(alpha(Theme::surface_overlay(), 0.4))
            .when(is_all, |b| b.opacity(0.5))
            .when(!is_all, |b| {
                b.cursor_text()
                    .hover(|s| s.bg(alpha(Theme::surface_inset(), 0.6)))
                    .on_mouse_down(gpui::MouseButton::Left, move |_, window, cx| focus.read(cx).focus(window))
            })
            .when(focused, |b| {
                b.child(
                    div()
                        .absolute()
                        .top(px(-3.0))
                        .left(px(-3.0))
                        .right(px(-3.0))
                        .bottom(px(-3.0))
                        .rounded(px(10.0))
                        .border_2()
                        .border_color(alpha(tw::blue_500(), 0.2)),
                )
            })
            .child(div().flex_1().min_w_0().child(name_input.clone()))
            .child(
                div()
                    .id("ss-role-name-emoji")
                    .relative()
                    .p(px(4.0))
                    .rounded(px(4.0))
                    .when(is_all, |b| b.opacity(0.5))
                    .when(!is_all, |b| {
                        b.cursor_pointer()
                            .hover(|s| s.bg(alpha(Theme::surface_inset(), 0.5)))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                if let Some(anchor) = crate::ui::anchor::bounds("ss-role-name-emoji") {
                                    this.open_field_emoji_picker(emoji_target.clone(), anchor, cx);
                                }
                            }))
                    })
                    .child(crate::ui::anchor::probe("ss-role-name-emoji"))
                    .child(icon("icons/solar-emoji-funny-circle-bold.svg", 20.0, Theme::text_tertiary())),
            );
        let counter = div()
            .mt(px(8.0))
            .flex()
            .items_center()
            .justify_between()
            .child(crate::server_settings::counter(name_len, NAME_MAX))
            .when(is_all, |row| {
                row.child(
                    div()
                        .text_size(px(12.0))
                        .line_height(px(16.0))
                        .text_color(Theme::text_muted())
                        .child(tr("roles.allRoleNameInfo")),
                )
            });
        let icon_section = (!is_all).then(|| self.ss_role_icon_section(cx));
        let name_card = self.ss_role_card(
            tr("roles.roleName"),
            tr("roles.roleNameDescription"),
            div().child(div().p(px(16.0)).child(name_box).child(counter)).children(icon_section).into_any_element(),
            None,
        );

        // the colour: the preview square (opens the picker), its hex and the presets
        let tint = rgb_u32(color);
        let swatch = div()
            .id("ss-role-color-preview")
            .group("ss-role-color-preview")
            .child(crate::ui::anchor::surface_probe("ss-role-color-preview-box"))
            .relative()
            .size(px(64.0))
            .rounded(px(12.0))
            .border_2()
            .border_color(alpha(tw::white(), 0.2))
            .bg(tint)
            .overflow_hidden()
            .shadow(vec![gpui::BoxShadow {
                color: alpha(tint, 0.25).into(),
                offset: gpui::point(px(0.0), px(4.0)),
                blur_radius: px(20.0),
                spread_radius: px(0.0),
            }])
            .when(is_all, |s| s.opacity(0.5))
            .when(!is_all, |s| {
                s.cursor_pointer().on_click(cx.listener(|this, event: &gpui::ClickEvent, window, cx| {
                    let hex = this.ss_role_form_mut().map(|f| f.color).unwrap_or(0x5865F2);
                    let input = text_input("#rrggbb", cx);
                    input.update(cx, |input, cx| input.set_text(&format!("#{hex:06X}"), cx));
                    cx.subscribe(&input, |this, input, _: &Edited, cx| {
                        let text = input.read(cx).text().trim().trim_start_matches('#').to_owned();
                        if text.len() == 6 {
                            if let (Ok(value), Some(form)) = (u32::from_str_radix(&text, 16), this.ss_role_form_mut()) {
                                if form.color != value {
                                    let (h, s, _) = crate::ui::rgb_to_hsv(((value >> 16 & 255) as f32 / 255.0, (value >> 8 & 255) as f32 / 255.0, (value & 255) as f32 / 255.0));
                                    // a grey keeps the hue the picker already has
                                    if s > 0.0 { form.color_hue = h; }
                                    form.color = value;
                                }
                            }
                        }
                        cx.notify();
                    })
                    .detach();
                    input.read(cx).focus(window);
                    if let Some(form) = this.ss_role_form_mut() {
                        let (h, s, _) = crate::ui::rgb_to_hsv(((hex >> 16 & 255) as f32 / 255.0, (hex >> 8 & 255) as f32 / 255.0, (hex & 255) as f32 / 255.0));
                        if s > 0.0 { form.color_hue = h; }
                        form.color_picker = Some((event.position(), input));
                    }
                    cx.notify();
                }))
            })
            .when(!is_all, |s| {
                s.child(
                    div()
                        .absolute()
                        .inset_0()
                        .flex()
                        .items_center()
                        .justify_center()
                        .bg(alpha(tw::black(), 0.2))
                        .opacity(0.0)
                        .group_hover("ss-role-color-preview", |style| style.opacity(1.0))
                        .child(icon("icons/solar-pallete-2-bold-duotone.svg", 24.0, tw::white())),
                )
            });
        let mut presets = div().mt(px(16.0)).flex().flex_wrap().justify_center().gap(px(6.0));
        for &preset in PRESET_COLORS {
            let selected = preset == color;
            presets = presets.child(
                div()
                    .id(SharedString::from(format!("ss-role-col-{preset:06x}")))
                    .size(px(28.0))
                    .rounded(px(8.0))
                    .bg(rgb_u32(preset))
                    .cursor_pointer()
                    .when(selected, |d| d.border_2().border_color(alpha(tw::white(), 0.4)))
                    .when(!selected, |d| d.hover(|s| s.border_1().border_color(alpha(tw::white(), 0.2))))
                    .simple_tooltip(SharedString::from(format!("ss-role-col-tip-{preset:06x}")), format!("#{preset:06X}"))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if let Some(form) = this.ss_role_form_mut() {
                            form.color = preset;
                            cx.notify();
                        }
                    })),
            );
        }
        let color_body = div()
            .p(px(16.0))
            .flex()
            .flex_col()
            .child(
                div()
                    .flex()
                    .flex_col()
                    .items_center()
                    .gap(px(12.0))
                    .child(swatch)
                    .child(
                        div()
                            .text_size(px(12.0))
                            .line_height(px(16.0))
                            .font_family("Consolas")
                            .text_color(Theme::text_muted())
                            .child(SharedString::from(format!("#{color:06X}"))),
                    ),
            )
            .when(is_all, |body| {
                body.child(
                    div()
                        .mt(px(12.0))
                        .text_center()
                        .text_size(px(12.0))
                        .line_height(px(16.0))
                        .text_color(Theme::text_muted())
                        .child(tr("roles.allRoleColorInfo")),
                )
            })
            .when(!is_all, |body| body.child(presets))
            .into_any_element();
        let color_card = self.ss_role_card(tr("roles.roleColor"), tr("roles.roleColorDescription"), color_body, Some(tint));

        // the setting rows
        let rows = div()
            .flex()
            .flex_col()
            .child(self.ss_role_setting_item(
                "hoist",
                tr("roles.hoistTitle"),
                tr("roles.hoistDescription"),
                hoist,
                is_all,
                tr("roles.allRoleHoistDisabled"),
                tw::emerald_500(),
                |f, v| f.hoist = v,
                false,
                cx,
            ))
            .child(self.ss_role_setting_item(
                "mentionable",
                tr("roles.mentionableTitle"),
                tr("roles.mentionableDescription"),
                mentionable,
                false,
                "",
                tw::blue_500(),
                |f, v| f.mentionable = v,
                false,
                cx,
            ))
            .child(self.ss_role_setting_item(
                "is_default",
                tr("roles.isDefaultTitle"),
                tr("roles.isDefaultDescription"),
                is_default,
                is_all,
                tr("roles.allRoleDefaultDisabled"),
                tw::violet_500(),
                |f, v| f.is_default = v,
                false,
                cx,
            ))
            .child(self.ss_role_setting_item(
                "is_primary",
                tr("roles.isPrimaryTitle"),
                tr("roles.isPrimaryDescription"),
                is_primary,
                is_all,
                tr("roles.allRolePrimaryDisabled"),
                tw::orange_500(),
                |f, v| f.is_primary = v,
                true,
                cx,
            ))
            .into_any_element();
        let settings_card = self.ss_role_card(tr("roles.roleSettingsLabel"), tr("roles.roleSettingsDescription"), rows, None);

        let danger = (editing_role.is_some_and(|role| !role.is_all()))
            .then(|| editing_id.clone())
            .flatten()
            .map(|role_id| {
                div()
                    .mt(px(24.0))
                    .pt(px(24.0))
                    .border_t_1()
                    .border_color(Theme::border_default())
                    .child(
                        div()
                            .mb(px(12.0))
                            .child(
                                div()
                                    .text_size(px(16.0))
                                    .line_height(px(22.0))
                                    .font(crate::theme::inter(FontWeight::SEMIBOLD))
                                    .text_color(tw::red_400())
                                    .child(tr("roles.dangerZone")),
                            )
                            .child(
                                div()
                                    .mt(px(2.0))
                                    .text_size(px(14.0))
                                    .line_height(px(19.25))
                                    .text_color(Theme::text_muted())
                                    .child(tr("roles.dangerZoneDescription")),
                            ),
                    )
                    .child(
                        Button::frame("ss-role-delete")
                            .h(px(36.0))
                            .px(px(16.0))
                            .gap(px(10.0))
                            .rounded(px(8.0))
                            .border_1()
                            .border_color(alpha(tw::red_500(), 0.2))
                            .bg(alpha(tw::red_500(), 0.1))
                            .text_size(px(14.0))
                            .line_height(px(20.0))
                            .font(crate::theme::inter(FontWeight::MEDIUM))
                            .text_color(tw::red_400())
                            .when(deleting, |b| b.opacity(0.6))
                            .when(!deleting, |b| {
                                b.cursor_pointer().hover(|s| s.bg(alpha(tw::red_500(), 0.15)).border_color(alpha(tw::red_500(), 0.3)))
                            })
                            .on_click(cx.listener(move |this, _, _, cx| {
                                if let Some(rs) = this.server_settings.as_mut().and_then(|s| s.roles.as_mut()) {
                                    rs.confirm_delete = Some(role_id.clone());
                                }
                                cx.notify();
                            }))
                            .child(icon("icons/solar-trash-bin-trash-bold-duotone.svg", 16.0, tw::red_400()))
                            .child(tr("roles.deleteRole")),
                    )
            });

        let picker_layer = picker.map(|(at, input)| {
            let close = cx.entity();
            let change = cx.entity().downgrade();
            let position = crate::ui::anchor::bounds("ss-role-color-preview-box")
                .map(|b| gpui::point(b.left(), b.bottom() + px(6.0)))
                .unwrap_or_else(|| gpui::point(at.x - px(24.0), at.y + px(16.0)));
            let hsv = {
                let (_, s, v) = crate::ui::rgb_to_hsv(((picker_color >> 16 & 255) as f32 / 255.0, (picker_color >> 8 & 255) as f32 / 255.0, (picker_color & 255) as f32 / 255.0));
                (picker_hue, s, v)
            };
            let previous = rgb_u32(picker_color);
            crate::ui::popover(position)
                .width(px(272.0))
                .on_dismiss(move |_, cx| {
                    close.update(cx, |this, cx| {
                        if let Some(form) = this.ss_role_form_mut() {
                            form.color_picker = None;
                        }
                        cx.notify();
                    })
                })
                .child(
                    div()
                        .p(px(12.0))
                        .flex()
                        .flex_col()
                        .gap(px(10.0))
                        .child(
                            div()
                                .text_size(px(12.0))
                                .line_height(px(16.0))
                                .text_color(Theme::text_muted())
                                .child(tr("roles.pickColor")),
                        )
                        .child(
                            crate::ui::ColorPicker::new("ss-role-color", hsv)
                                .previous(previous)
                                .width(248.0)
                                .hex(Input::new("ss-role-color-hex").height(36.0).child(input.clone()))
                                .on_change(move |(h, s, v), _, cx| {
                                    let (r, g, b) = crate::ui::hsv_to_rgb(h, s, v);
                                    let value = ((r * 255.0).round() as u32) << 16 | ((g * 255.0).round() as u32) << 8 | (b * 255.0).round() as u32;
                                    let text = format!("#{value:06X}");
                                    let input = input.clone();
                                    let _ = change.update(cx, |this, cx| {
                                        if let Some(form) = this.ss_role_form_mut() {
                                            form.color_hue = h;
                                            form.color = value;
                                        }
                                        input.update(cx, |input, cx| input.set_text(&text, cx));
                                        cx.notify();
                                    });
                                }),
                        ),
                )
                .into_any_element()
        });

        div()
            .w_full()
            .flex()
            .flex_col()
            .gap(px(24.0))
            .child(name_card)
            .child(color_card)
            .child(settings_card)
            .children(danger)
            .children(picker_layer)
            .into_any_element()
    }

    // ---- RolePermissionsSettings -----------------------------------------------------------------------------

    /// One permission row (`PermissionItem`): label, description and the switch; the whole row toggles.
    fn ss_perm_item(&self, p: &perms::Perm, checked: bool, disabled: bool, last: bool, cx: &mut Context<Self>) -> AnyElement {
        let bit = p.bit;
        let toggle = move |this: &mut HomeView, cx: &mut Context<HomeView>| {
            if !disabled {
                this.ss_role_set_permission(bit, !checked, cx);
            }
        };
        let desc = {
            let text = perms::desc(p);
            if text.is_empty() { crate::i18n::tr("roles.permissionDescriptionFallback").to_owned() } else { text }
        };
        div()
            .id(SharedString::from(format!("ss-perm-row-{}", p.key)))
            .w_full()
            .flex()
            .items_center()
            .justify_between()
            .py(px(10.0))
            .px(px(16.0))
            .when(!last, |row| row.border_b_1().border_color(alpha(Theme::border_default(), 0.5)))
            .when(disabled, |row| row.opacity(0.5))
            .when(!disabled, |row| row.cursor_pointer().hover(|s| s.bg(alpha(Theme::surface_overlay(), 0.5))))
            .on_click(cx.listener(move |this, _, _, cx| toggle(this, cx)))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .pr(px(12.0))
                    .child(
                        div()
                            .text_size(px(14.0))
                            .line_height(px(17.5))
                            .font(crate::theme::inter(FontWeight::MEDIUM))
                            .text_color(if disabled { Theme::text_muted() } else { Theme::text_secondary() })
                            .child(SharedString::from(perms::label(p))),
                    )
                    .child(
                        div()
                            .mt(px(2.0))
                            .text_size(px(12.0))
                            .line_height(px(16.5))
                            .text_color(Theme::text_muted())
                            .child(SharedString::from(desc)),
                    ),
            )
            .child(
                Switch::new(SharedString::from(format!("ss-perm-{}", p.key)), checked)
                    .disabled(disabled)
                    .on_toggle(cx.listener(move |this, _, _, cx| {
                        cx.stop_propagation();
                        toggle(this, cx);
                    })),
            )
            .into_any_element()
    }

    fn ss_perm_matches(p: &perms::Perm, query: &str) -> bool {
        query.is_empty()
            || perms::label(p).to_lowercase().contains(query)
            || perms::desc(p).to_lowercase().contains(query)
            || p.key.to_lowercase().contains(query)
    }

    fn ss_role_permissions(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let tr = crate::i18n::tr;
        let rs = self.server_settings.as_ref().and_then(|s| s.roles.as_ref()).expect("roles");
        let form = rs.form.as_ref().expect("form");
        let mask = form.permissions;
        let is_admin = mask & perms::ADMINISTRATOR != 0;
        let search_input = form.perm_search.clone();
        let scroll = form.perm_scroll.clone();
        let query_raw = search_input.read(cx).text().trim().to_owned();
        let query = query_raw.to_lowercase();
        let searching = !query.is_empty();
        let admin = perms::find("ADMINISTRATOR").expect("ADMINISTRATOR");

        // administrator card
        let admin_card = div()
            .p(px(16.0))
            .rounded(px(12.0))
            .border_1()
            .border_color(if is_admin { alpha(tw::amber_500(), 0.3) } else { Theme::border_default() })
            .bg(if is_admin { alpha(tw::amber_500(), 0.1) } else { alpha(Theme::surface_raised(), 0.3) })
            .child(
                div()
                    .mb(px(12.0))
                    .flex()
                    .items_center()
                    .gap(px(8.0))
                    .child(icon(
                        "icons/solar-shield-warning-bold-duotone.svg",
                        20.0,
                        if is_admin { tw::amber_400() } else { Theme::text_tertiary() },
                    ))
                    .child(
                        div()
                            .text_size(px(14.0))
                            .line_height(px(20.0))
                            .font(crate::theme::inter(FontWeight::SEMIBOLD))
                            .text_color(if is_admin { tw::amber_400() } else { Theme::text_secondary() })
                            .child(tr("roles.adminPermission")),
                    ),
            )
            .child(self.ss_perm_item(admin, is_admin, false, true, cx))
            .when(is_admin, |card| {
                card.child(
                    div()
                        .mt(px(12.0))
                        .flex()
                        .items_center()
                        .gap(px(6.0))
                        .text_size(px(12.0))
                        .line_height(px(16.0))
                        .text_color(alpha(tw::amber_400(), 0.8))
                        .child(icon("icons/solar-shield-check-bold-duotone.svg", 14.0, alpha(tw::amber_400(), 0.8)))
                        .child(tr("roles.adminPermissionNote")),
                )
            });

        // search
        let focus = search_input.clone();
        let search = Input::new("ss-perm-search")
            .icon("icons/solar-magnifer-bold-duotone.svg")
            .focused(search_input.read(cx).is_focused(window))
            .on_press(move |_, window, cx| focus.read(cx).focus(window))
            .child(search_input.clone());

        // granted summary
        let granted: Vec<&'static perms::Perm> = if is_admin {
            vec![admin]
        } else {
            perms::CATEGORIES.iter().flat_map(|group| group.perms).filter_map(|key| perms::find(key)).filter(|p| mask & p.bit != 0).collect()
        };
        let granted_box = (!granted.is_empty() && !searching).then(|| {
            let mut badges = div().flex().flex_wrap().gap(px(8.0));
            for p in &granted {
                let bit = p.bit;
                badges = badges.child(
                    Button::frame(SharedString::from(format!("ss-perm-badge-{}", p.key)))
                        .px(px(10.0))
                        .py(px(6.0))
                        .gap(px(6.0))
                        .rounded(px(6.0))
                        .border_1()
                        .border_color(alpha(tw::emerald_500(), if Theme::is_dark() { 0.3 } else { 0.25 }))
                        .bg(alpha(tw::emerald_500(), if Theme::is_dark() { 0.15 } else { 0.1 }))
                        .text_size(px(12.0))
                        .line_height(px(16.0))
                        .font(crate::theme::inter(FontWeight::MEDIUM))
                        .text_color(if Theme::is_dark() { tw::emerald_300() } else { tw::emerald_700() })
                        .cursor_pointer()
                        .hover(|s| s.bg(alpha(tw::emerald_500(), 0.25)).border_color(alpha(tw::emerald_500(), 0.5)))
                        .on_click(cx.listener(move |this, _, _, cx| this.ss_role_set_permission(bit, false, cx)))
                        .child(SharedString::from(perms::label(p)))
                        .child(
                            icon("icons/lucide-x.svg", 14.0, alpha(if Theme::is_dark() { tw::emerald_400() } else { tw::emerald_600() }, 0.6)),
                        ),
                );
            }
            div()
                .p(px(16.0))
                .rounded(px(12.0))
                .border_1()
                .border_color(alpha(tw::emerald_500(), 0.2))
                .bg(alpha(tw::emerald_500(), 0.05))
                .child(
                    div()
                        .mb(px(12.0))
                        .flex()
                        .items_center()
                        .gap(px(8.0))
                        .child(icon(
                            "icons/solar-shield-check-bold-duotone.svg",
                            20.0,
                            if Theme::is_dark() { tw::emerald_400() } else { tw::emerald_600() },
                        ))
                        .child(
                            div()
                                .text_size(px(14.0))
                                .line_height(px(20.0))
                                .font(crate::theme::inter(FontWeight::SEMIBOLD))
                                .text_color(if Theme::is_dark() { tw::emerald_400() } else { tw::emerald_700() })
                                .child(SharedString::from(crate::i18n::format(
                                    "roles.grantedPermissions",
                                    &[("count", &granted.len().to_string())],
                                ))),
                        ),
                )
                .child(badges)
        });

        // the categories with their (filtered) permissions
        let filtered: Vec<(&'static perms::Category, Vec<&'static perms::Perm>)> = perms::CATEGORIES
            .iter()
            .map(|cat| {
                (
                    cat,
                    cat.perms
                        .iter()
                        .filter_map(|key| perms::find(key))
                        .filter(|p| Self::ss_perm_matches(p, &query))
                        .collect(),
                )
            })
            .collect();
        let no_results = searching && filtered.iter().all(|(_, list)| list.is_empty());

        // which pill is lit: the last section whose top passed 60px under the list's top
        let top = f32::from(scroll.bounds().origin.y);
        let mut active = perms::CATEGORIES[0].key;
        for (cat, _) in &filtered {
            if let Some(bounds) = crate::ui::anchor::bounds(&format!("role-perm-{}", cat.key)) {
                if f32::from(bounds.origin.y) - top <= 60.0 {
                    active = cat.key;
                }
            }
        }
        let mut pills = div().py(px(8.0)).flex().flex_wrap().gap(px(6.0));
        for (cat, list) in &filtered {
            if searching && list.is_empty() {
                continue;
            }
            let lit = active == cat.key;
            let key = cat.key;
            let scroll_for = scroll.clone();
            pills = pills.child(
                Button::frame(SharedString::from(format!("ss-perm-pill-{key}")))
                    .px(px(12.0))
                    .py(px(6.0))
                    .rounded(px(6.0))
                    .text_size(px(12.0))
                    .line_height(px(16.0))
                    .font(crate::theme::inter(FontWeight::MEDIUM))
                    .cursor_pointer()
                    .when(lit, |p| p.bg(Theme::accent_primary()).text_color(Theme::on_accent_button()))
                    .when(!lit, |p| {
                        p.bg(alpha(Theme::surface_overlay(), 0.5))
                            .text_color(Theme::text_tertiary())
                            .hover(|s| s.bg(alpha(Theme::surface_overlay(), 0.7)).text_color(Theme::text_secondary()))
                    })
                    .on_click(cx.listener(move |_, _, _, cx| {
                        if let Some(bounds) = crate::ui::anchor::bounds(&format!("role-perm-{key}")) {
                            let delta = f32::from(bounds.origin.y) - f32::from(scroll_for.bounds().origin.y) - 8.0;
                            let offset = (-f32::from(scroll_for.offset().y) + delta).max(0.0);
                            scroll_for.set_offset(gpui::point(px(0.0), px(-offset)));
                        }
                        cx.notify();
                    }))
                    .child(SharedString::from(tr_label(cat)))
                    .when(searching, |p| {
                        p.child(div().ml(px(4.0)).opacity(0.7).child(SharedString::from(format!("({})", list.len()))))
                    }),
            );
        }

        let mut sections = div().flex().flex_col().gap(px(24.0));
        for (cat, list) in &filtered {
            if list.is_empty() {
                continue;
            }
            sections = sections.child(self.ss_perm_section(cat, list, mask, is_admin, cx));
        }
        if no_results {
            sections = sections.child(
                div()
                    .py(px(32.0))
                    .flex()
                    .flex_col()
                    .items_center()
                    .child(
                        div()
                            .mb(px(8.0))
                            .text_size(px(14.0))
                            .line_height(px(20.0))
                            .text_color(Theme::text_tertiary())
                            .child(SharedString::from(crate::i18n::format("roles.noSearchResults", &[("query", &query_raw)]))),
                    )
                    .child(
                        div()
                            .text_size(px(12.0))
                            .line_height(px(16.0))
                            .text_color(Theme::text_muted())
                            .child(tr("roles.tryDifferentKeywords")),
                    ),
            );
        }

        div()
            .w_full()
            .flex()
            .flex_col()
            .gap(px(16.0))
            .child(admin_card)
            .child(search)
            .children(granted_box)
            .child(pills)
            .child(
                div()
                    .id("ss-perms-scroll")
                    .max_h(px(500.0))
                    .overflow_y_scroll()
                    .track_scroll(&scroll)
                    .pr(px(4.0))
                    .child(sections),
            )
            .into_any_element()
    }

    /// `CategorySection`: title, description, the grant / remove all buttons and the rows.
    fn ss_perm_section(
        &self,
        cat: &'static perms::Category,
        list: &[&'static perms::Perm],
        mask: u64,
        is_admin: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let tr = crate::i18n::tr;
        let non_admin: Vec<&&perms::Perm> = list.iter().filter(|p| p.key != "ADMINISTRATOR").collect();
        let bits: Vec<u64> = non_admin.iter().map(|p| p.bit).collect();
        let all_checked = !bits.is_empty() && bits.iter().all(|b| mask & b != 0);
        let some_checked = bits.iter().any(|b| mask & b != 0);
        let description = match category_description(cat.key) {
            Some(key) => tr(key).to_owned(),
            None => crate::i18n::format("roles.nPermissions", &[("count", &list.len().to_string())]),
        };
        let bulk = |id: &'static str, label: &str, grant: bool, danger: bool, bits: Vec<u64>, cx: &mut Context<Self>| {
            Button::frame(SharedString::from(format!("{id}-{}", cat.key)))
                .px(px(8.0))
                .py(px(4.0))
                .rounded(px(6.0))
                .text_size(px(11.0))
                .line_height(px(16.5))
                .cursor_pointer()
                .when(danger, |b| {
                    b.text_color(alpha(tw::red_400(), 0.8))
                        .hover(|s| s.bg(alpha(tw::red_500(), 0.1)).text_color(tw::red_400()))
                })
                .when(!danger, |b| {
                    b.text_color(Theme::text_tertiary())
                        .hover(|s| s.bg(alpha(Theme::surface_overlay(), 0.6)).text_color(Theme::text_secondary()))
                })
                .on_click(cx.listener(move |this, _, _, cx| {
                    // only the permissions that change
                    let changing: Vec<u64> = bits.iter().copied().filter(|b| (mask & b != 0) != grant).collect();
                    if !changing.is_empty() {
                        this.ss_role_batch_permission(&changing, grant, cx);
                    }
                }))
                .child(SharedString::from(label.to_owned()))
        };
        let actions = (!is_admin && non_admin.len() > 1).then(|| {
            let mut row = div().flex().items_center().gap(px(4.0)).flex_none();
            if all_checked {
                row = row.child(bulk("ss-perm-none", tr("roles.removeAll"), false, true, bits.clone(), cx));
            } else {
                row = row.child(bulk("ss-perm-all", tr("roles.grantAll"), true, false, bits.clone(), cx));
                if some_checked {
                    row = row.child(bulk("ss-perm-none", tr("roles.removeAll"), false, true, bits.clone(), cx));
                }
            }
            row
        });
        let mut rows = div().flex().flex_col();
        for (index, p) in list.iter().enumerate() {
            rows = rows.child(self.ss_perm_item(
                p,
                mask & p.bit != 0,
                is_admin && p.key != "ADMINISTRATOR",
                index + 1 == list.len(),
                cx,
            ));
        }
        div()
            .relative()
            .w_full()
            .rounded(px(12.0))
            .border_1()
            .border_color(Theme::border_default())
            .bg(alpha(Theme::surface_overlay(), 0.4))
            .overflow_hidden()
            .child(crate::ui::anchor::surface_probe(format!("role-perm-{}", cat.key)))
            .child(
                div()
                    .px(px(16.0))
                    .py(px(12.0))
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap(px(8.0))
                    .bg(alpha(Theme::surface_inset(), 0.3))
                    .border_b_1()
                    .border_color(alpha(Theme::border_default(), 0.5))
                    .child(
                        div()
                            .child(
                                div()
                                    .text_size(px(16.0))
                                    .line_height(px(24.0))
                                    .font(crate::theme::inter(FontWeight::SEMIBOLD))
                                    .text_color(Theme::text_primary())
                                    .child(SharedString::from(tr_label(cat))),
                            )
                            .child(
                                div()
                                    .mt(px(2.0))
                                    .text_size(px(12.0))
                                    .line_height(px(16.0))
                                    .text_color(Theme::text_muted())
                                    .child(SharedString::from(description)),
                            ),
                    )
                    .children(actions),
            )
            .child(rows)
            .into_any_element()
    }

    // ---- RoleMembersManagement -------------------------------------------------------------------------------

    pub(super) fn ss_role_load_members(&mut self, role_id: String, cx: &mut Context<Self>) {
        let Some(state) = self.server_settings.as_ref() else { return };
        let (guild, instance) = (state.guild_id.clone(), state.instance);
        let Some(form) = self
            .ss_role_form_mut()
            .filter(|f| f.editing_id.as_ref() == Some(&role_id))
        else {
            return;
        };
        let token = form.name.entity_id();
        form.members = None;
        let (target, include) = (guild.clone(), role_id.clone());
        // React: `getGuildMembers(serverId, { include: role.id, force: true, flat: true })`
        self.run_in_background(
            move |api| {
                let opts = crate::rest::guilds::GetGuildMembersOpts {
                    include: Some(include),
                    force: Some(true),
                    flat: Some(true),
                    ..Default::default()
                };
                crate::rest::guilds::get_guild_members(&api, &target, Some(&opts))
            },
            move |this, result, cx| {
                let Some(form) = this
                    .server_settings
                    .as_mut()
                    .filter(|s| s.guild_id == guild && s.instance == instance)
                    .and_then(|s| s.roles.as_mut())
                    .and_then(|r| r.form.as_mut())
                    .filter(|f| f.editing_id.as_ref() == Some(&role_id) && f.name.entity_id() == token)
                else {
                    return;
                };
                form.members_page = 1;
                let mut members = result.map(|page| page.members.unwrap_or_default()).unwrap_or_default();
                members.retain(|m| !this.stores.profiles.deleted_bots.contains(&m.user_id));
                form.members = Some(members);
                cx.notify();
            },
            cx,
        );
        cx.notify();
    }

    fn ss_role_member_row(&mut self, m: &GuildMemberListItem, removing: bool, cx: &mut Context<Self>) -> AnyElement {
        let tr = crate::i18n::tr;
        let name = m
            .display_name
            .clone()
            .filter(|n| !n.is_empty())
            .unwrap_or_else(|| m.username.clone());
        let member = m.clone();
        let face = self.avatar(m.avatar_url.as_deref(), &name, 40.0, 14.0, cx);
        div()
            .id(SharedString::from(format!("ss-role-member-{}", m.user_id)))
            .w_full()
            .flex()
            .items_center()
            .gap(px(16.0))
            .p(px(16.0))
            .rounded(px(12.0))
            .border_1()
            .border_color(Theme::border_default())
            .bg(alpha(Theme::surface_raised(), 0.4))
            .hover(|s| s.bg(alpha(Theme::surface_raised(), 0.6)))
            .child(div().size(px(40.0)).flex_none().rounded_full().overflow_hidden().child(face))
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
                                div()
                                    .text_size(px(14.0))
                                    .line_height(px(20.0))
                                    .font(crate::theme::inter(FontWeight::MEDIUM))
                                    .text_color(Theme::text_secondary())
                                    .child(SharedString::from(name)),
                            )
                            .when(m.is_owner == Some(true), |line| {
                                line.child(
                                    div()
                                        .flex()
                                        .items_center()
                                        .gap(px(4.0))
                                        .px(px(8.0))
                                        .py(px(2.0))
                                        .rounded_full()
                                        .border_1()
                                        .border_color(alpha(tw::amber_500(), 0.3))
                                        .text_size(px(12.0))
                                        .line_height(px(16.0))
                                        .font(crate::theme::inter(FontWeight::MEDIUM))
                                        .text_color(tw::amber_400())
                                        .child(icon("icons/solar-crown-bold-duotone.svg", 12.0, tw::amber_400()))
                                        .child(tr("roles.serverOwner")),
                                )
                            }),
                    )
                    .child(
                        div()
                            .mt(px(4.0))
                            .text_size(px(12.0))
                            .line_height(px(16.0))
                            .text_color(Theme::text_tertiary())
                            .child(SharedString::from(format!("@{}", m.username))),
                    ),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.0))
                    .child(
                        div()
                            .text_size(px(12.0))
                            .line_height(px(16.0))
                            .font_family("Consolas")
                            .text_color(Theme::text_muted())
                            .child(SharedString::from(format!("#{}", m.user_id))),
                    )
                    .child(
                        Button::frame(SharedString::from(format!("ss-role-rm-{}", m.user_id)))
                            .h(px(28.0))
                            .px(px(8.0))
                            .rounded(px(6.0))
                            .when(removing, |b| b.opacity(0.6))
                            .when(!removing, |b| {
                                b.cursor_pointer().hover(|s| s.bg(alpha(tw::red_500(), 0.1)))
                            })
                            .on_click(cx.listener(move |this, _, _, cx| {
                                if let Some(form) = this.ss_role_form_mut() {
                                    form.remove_member = Some(member.clone());
                                }
                                cx.notify();
                            }))
                            .child(if removing {
                                crate::ui::spinner(SharedString::from(format!("ss-role-rm-sp-{}", m.user_id)), 12.0, tw::red_400())
                                    .into_any_element()
                            } else {
                                icon("icons/solar-trash-bin-trash-bold-duotone.svg", 12.0, tw::red_400()).into_any_element()
                            }),
                    ),
            )
            .into_any_element()
    }

    fn ss_role_members_empty(title: &str, description: &str, info: Option<(&str, &str)>) -> AnyElement {
        div()
            .py(px(48.0))
            .flex()
            .flex_col()
            .items_center()
            .child(
                div()
                    .size(px(80.0))
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded_full()
                    .bg(alpha(Theme::surface_overlay(), 0.3))
                    .child(icon("icons/solar-users-group-rounded-bold-duotone.svg", 40.0, Theme::text_muted())),
            )
            .child(
                div()
                    .mt(px(16.0))
                    .mb(px(8.0))
                    .text_size(px(18.0))
                    .line_height(px(28.0))
                    .font(crate::theme::inter(FontWeight::SEMIBOLD))
                    .text_color(Theme::text_secondary())
                    .child(SharedString::from(title.to_owned())),
            )
            .child(
                div()
                    .max_w(px(448.0))
                    .text_center()
                    .text_size(px(14.0))
                    .line_height(px(20.0))
                    .text_color(Theme::text_tertiary())
                    .child(SharedString::from(description.to_owned())),
            )
            .children(info.map(|(label, text)| {
                div()
                    .mt(px(16.0))
                    .max_w(px(384.0))
                    .p(px(12.0))
                    .rounded(px(8.0))
                    .bg(alpha(Theme::surface_overlay(), 0.3))
                    .text_size(px(12.0))
                    .line_height(px(16.0))
                    .text_color(Theme::text_muted())
                    .child(
                        div()
                            .mb(px(8.0))
                            .flex()
                            .items_center()
                            .gap(px(8.0))
                            .child(div().size(px(8.0)).rounded_full().bg(Theme::surface_inset()))
                            .child(
                                div()
                                    .font(crate::theme::inter(FontWeight::MEDIUM))
                                    .child(SharedString::from(label.to_owned())),
                            ),
                    )
                    .child(SharedString::from(text.to_owned()))
            }))
            .into_any_element()
    }

    pub(super) fn ss_role_members(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let tr = crate::i18n::tr;
        let rs = self.server_settings.as_ref().and_then(|s| s.roles.as_ref()).expect("roles");
        let form = rs.form.as_ref().expect("form");
        let role_id = form.editing_id.clone().unwrap_or_default();
        if role_id.is_empty() || form.orig.as_ref().is_some_and(|o| o.is_all()) {
            return Self::ss_role_members_empty(
                tr("roles.allRoleMembersTitle"),
                tr("roles.allRoleMembersDescription"),
                Some((tr("roles.info"), tr("roles.allRoleMembersInfo"))),
            );
        }
        let removing = form.removing;
        let page = form.members_page;
        let members = form.members.clone();
        let count = members.as_ref().map_or(0, |rows| rows.len());

        let header = div()
            .flex()
            .items_center()
            .justify_between()
            .child(
                div()
                    .child(
                        div()
                            .text_size(px(14.0))
                            .line_height(px(14.0))
                            .font(crate::theme::inter(FontWeight::MEDIUM))
                            .text_color(Theme::text_secondary())
                            .child(tr("roles.membersWithRole")),
                    )
                    .when(count > 0, |left| {
                        left.child(
                            div()
                                .mt(px(4.0))
                                .text_size(px(12.0))
                                .line_height(px(16.0))
                                .text_color(Theme::text_muted())
                                .child(SharedString::from(crate::i18n::format(
                                    "roles.memberCount",
                                    &[("count", &count.to_string())],
                                ))),
                        )
                    }),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.0))
                    .when(count > 1, |right| {
                        right.child(
                            Button::frame("ss-role-bulk-remove")
                                .h(px(32.0))
                                .px(px(12.0))
                                .gap(px(6.0))
                                .rounded(px(8.0))
                                .border_1()
                                .border_color(alpha(tw::red_500(), 0.3))
                                .text_size(px(12.0))
                                .line_height(px(16.0))
                                .font(crate::theme::inter(FontWeight::MEDIUM))
                                .text_color(tw::red_400())
                                .cursor_pointer()
                                .hover(|s| s.bg(alpha(tw::red_500(), 0.1)))
                                .on_click(cx.listener(|this, _, _, cx| {
                                    let query = text_input(crate::i18n::tr("serverSettings.members.searchPlaceholder"), cx);
                                    if let Some(form) = this.ss_role_form_mut() {
                                        form.bulk_remove = Some(BulkRemove { selected: HashSet::new(), query });
                                    }
                                    cx.notify();
                                }))
                                .child(icon("icons/solar-trash-bin-trash-bold-duotone.svg", 14.0, tw::red_400()))
                                .child(tr("roles.bulkRemove")),
                        )
                    })
                    .child(
                        Button::frame("ss-role-add-member")
                            .h(px(32.0))
                            .px(px(12.0))
                            .gap(px(6.0))
                            .rounded(px(8.0))
                            .bg(Theme::accent_primary())
                            .text_size(px(12.0))
                            .line_height(px(16.0))
                            .font(crate::theme::inter(FontWeight::MEDIUM))
                            .text_color(Theme::on_accent_button())
                            .cursor_pointer()
                            .hover(|s| s.bg(alpha(Theme::accent_primary(), 0.9)))
                            .on_click(cx.listener(|this, event: &gpui::ClickEvent, window, cx| {
                                let search = text_input(crate::i18n::tr("serverSettings.members.searchPlaceholder"), cx);
                                cx.subscribe(&search, |this, input, _: &Edited, cx| {
                                    let query = input.read(cx).text().trim().to_owned();
                                    this.ss_role_search_members(query, cx);
                                })
                                .detach();
                                search.read(cx).focus(window);
                                if let Some(form) = this.ss_role_form_mut() {
                                    form.member_assigner = Some(MemberAssigner {
                                        at: event.position(),
                                        search,
                                        results: Vec::new(),
                                        loading: false,
                                        assigning: None,
                                        request: 0,
                                    });
                                }
                                cx.notify();
                            }))
                            .child(icon("icons/lucide-plus.svg", 14.0, Theme::on_accent_button()))
                            .child(tr("roles.addMember")),
                    ),
            );

        let body = match members {
            None => div()
                .py(px(48.0))
                .flex()
                .items_center()
                .justify_center()
                .child(crate::ui::spinner("ss-role-members-load", 32.0, Theme::accent_primary()))
                .into_any_element(),
            Some(rows) if rows.is_empty() => {
                Self::ss_role_members_empty(tr("roles.noMembersTitle"), tr("roles.noMembersDescription"), None)
            }
            Some(rows) => {
                let total_pages = (rows.len() as i64 + PAGE_SIZE - 1) / PAGE_SIZE;
                let mut list = div().w_full().flex().flex_col().gap(px(12.0));
                for m in &rows {
                    list = list.child(self.ss_role_member_row(m, removing, cx));
                }
                if total_pages > 1 {
                    let pager_button = |id: &'static str, label: &str, disabled: bool, delta: i64, cx: &mut Context<Self>| {
                        Button::frame(id)
                            .h(px(32.0))
                            .px(px(12.0))
                            .rounded(px(8.0))
                            .border_1()
                            .border_color(Theme::border_default())
                            .bg(alpha(Theme::surface_raised(), 0.4))
                            .text_size(px(12.0))
                            .line_height(px(16.0))
                            .font(crate::theme::inter(FontWeight::MEDIUM))
                            .text_color(Theme::text_secondary())
                            .when(disabled, |b| b.opacity(0.6))
                            .when(!disabled, |b| {
                                b.cursor_pointer()
                                    .hover(|s| s.bg(alpha(Theme::surface_overlay(), 0.6)))
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        let role = this.ss_role_form_mut().and_then(|f| {
                                            f.members_page = (f.members_page + delta).max(1);
                                            f.editing_id.clone()
                                        });
                                        if let Some(role) = role {
                                            this.ss_role_load_members_keep_page(role, cx);
                                        }
                                    }))
                            })
                            .child(SharedString::from(label.to_owned()))
                    };
                    list = list.child(
                        div()
                            .pt(px(24.0))
                            .border_t_1()
                            .border_color(Theme::border_default())
                            .flex()
                            .items_center()
                            .justify_between()
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap(px(8.0))
                                    .text_size(px(14.0))
                                    .line_height(px(20.0))
                                    .text_color(Theme::text_tertiary())
                                    .child(icon("icons/solar-users-group-rounded-bold-duotone.svg", 16.0, Theme::text_tertiary()))
                                    .child(SharedString::from(format!("{} ", tr("roles.totalMembers"))))
                                    .child(
                                        div()
                                            .font(crate::theme::inter(FontWeight::MEDIUM))
                                            .text_color(Theme::accent_primary_text())
                                            .child(SharedString::from(rows.len().to_string())),
                                    )
                                    .child(SharedString::from(tr("roles.membersShort").to_lowercase())),
                            )
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap(px(8.0))
                                    .child(pager_button("ss-role-prev", tr("roles.previous"), page <= 1, -1, cx))
                                    .child(
                                        div()
                                            .flex()
                                            .items_center()
                                            .gap(px(4.0))
                                            .px(px(12.0))
                                            .py(px(4.0))
                                            .rounded(px(8.0))
                                            .bg(alpha(Theme::surface_overlay(), 0.5))
                                            .text_size(px(14.0))
                                            .line_height(px(20.0))
                                            .child(
                                                div()
                                                    .font(crate::theme::inter(FontWeight::MEDIUM))
                                                    .text_color(Theme::text_secondary())
                                                    .child(SharedString::from(page.to_string())),
                                            )
                                            .child(div().text_color(Theme::text_tertiary()).child("/"))
                                            .child(
                                                div()
                                                    .text_color(Theme::text_tertiary())
                                                    .child(SharedString::from(total_pages.to_string())),
                                            ),
                                    )
                                    .child(pager_button("ss-role-next", tr("roles.next"), page >= total_pages, 1, cx)),
                            ),
                    );
                }
                list.into_any_element()
            }
        };

        let assigner = self.ss_role_member_assigner(cx);
        div()
            .w_full()
            .flex()
            .flex_col()
            .gap(px(16.0))
            .child(header)
            .child(body)
            .children(assigner)
            .into_any_element()
    }

    /// React refetches the same list when the page changes; the page number is only displayed.
    fn ss_role_load_members_keep_page(&mut self, role_id: String, cx: &mut Context<Self>) {
        let page = self.ss_role_form_mut().map(|f| f.members_page).unwrap_or(1);
        self.ss_role_load_members(role_id, cx);
        // the answer resets the page to 1 in `ss_role_load_members`; the pager keeps the one asked for
        if let Some(form) = self.ss_role_form_mut() {
            form.members_page = page;
        }
    }

    /// `InlineMemberAssigner`: typing three characters searches the guild's members who do not have the role yet;
    /// a click gives the role at once.
    fn ss_role_search_members(&mut self, query: String, cx: &mut Context<Self>) {
        let Some(state) = self.server_settings.as_ref() else { return };
        let (guild, instance) = (state.guild_id.clone(), state.instance);
        let Some(form) = self.ss_role_form_mut() else { return };
        let Some(role_id) = form.editing_id.clone() else { return };
        let Some(assigner) = form.member_assigner.as_mut() else { return };
        assigner.request = crate::navigation::next_request_epoch();
        let request = assigner.request;
        if query.chars().count() < 3 {
            assigner.results.clear();
            assigner.loading = false;
            cx.notify();
            return;
        }
        assigner.loading = true;
        let (target, exclude) = (guild.clone(), role_id.clone());
        self.run_in_background(
            move |api| {
                let opts = crate::rest::guilds::SearchGuildMembersOpts { exclude: Some(exclude), ..Default::default() };
                crate::rest::guilds::search_guild_members(&api, &target, &query, Some(&opts))
            },
            move |this, result, cx| {
                let Some(assigner) = this
                    .server_settings
                    .as_mut()
                    .filter(|s| s.guild_id == guild && s.instance == instance)
                    .and_then(|s| s.roles.as_mut())
                    .and_then(|r| r.form.as_mut())
                    .and_then(|f| f.member_assigner.as_mut())
                    .filter(|a| a.request == request)
                else {
                    return;
                };
                assigner.loading = false;
                assigner.results = result.unwrap_or_default();
                cx.notify();
            },
            cx,
        );
        cx.notify();
    }

    fn ss_role_assign_member(&mut self, member: GuildMemberListItem, cx: &mut Context<Self>) {
        let Some(state) = self.server_settings.as_ref() else { return };
        let (guild, instance) = (state.guild_id.clone(), state.instance);
        let Some(form) = self.ss_role_form_mut() else { return };
        let Some(role_id) = form.editing_id.clone() else { return };
        let Some(assigner) = form.member_assigner.as_mut().filter(|a| a.assigning.is_none()) else { return };
        assigner.assigning = Some(member.user_id);
        let (target, role, user) = (guild.clone(), role_id.clone(), member.user_id);
        self.run_in_background(
            move |api| crate::rest::guilds::assign_role_to_members(&api, &target, &role, &[user]).map(|_| ()),
            move |this, result, cx| {
                let ok = result.is_ok();
                if let Err(_) = result {
                }
                let mut reload = None;
                if let Some(form) = this
                    .server_settings
                    .as_mut()
                    .filter(|s| s.guild_id == guild && s.instance == instance)
                    .and_then(|s| s.roles.as_mut())
                    .and_then(|r| r.form.as_mut())
                {
                    if let Some(assigner) = form.member_assigner.as_mut() {
                        assigner.assigning = None;
                        if ok {
                            assigner.results.retain(|m| m.user_id != user);
                        }
                    }
                    if ok {
                        reload = form.editing_id.clone();
                    }
                }
                if let Some(role) = reload {
                    this.ss_role_load_members(role, cx);
                }
                cx.notify();
            },
            cx,
        );
        cx.notify();
    }

    fn ss_role_member_assigner(&mut self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let rs = self.server_settings.as_ref().and_then(|s| s.roles.as_ref())?;
        let assigner = rs.form.as_ref()?.member_assigner.as_ref()?;
        let (at, search, assigning, loading) = (assigner.at, assigner.search.clone(), assigner.assigning, assigner.loading);
        let results = assigner.results.clone();
        let query_len = search.read(cx).text().trim().chars().count();
        let focus = search.clone();
        let header = div().p(px(8.0)).border_b_1().border_color(Theme::border_default()).child(
            div()
                .id("ss-role-assign-search")
                .h(px(32.0))
                .px(px(8.0))
                .flex()
                .items_center()
                .gap(px(8.0))
                .rounded(px(6.0))
                .border_1()
                .border_color(Theme::border_default())
                .bg(alpha(Theme::surface_inset(), 0.4))
                .cursor_text()
                .on_mouse_down(gpui::MouseButton::Left, move |_, window, cx| focus.read(cx).focus(window))
                .child(icon("icons/solar-magnifer-bold-duotone.svg", 14.0, Theme::text_muted()))
                .child(div().flex_1().min_w_0().child(search)),
        );
        let mut list = div().flex().flex_col().p(px(4.0));
        if loading && results.is_empty() {
            list = list.child(
                div().py(px(16.0)).flex().items_center().justify_center().child(crate::ui::spinner(
                    "ss-role-assign-load",
                    16.0,
                    Theme::text_muted(),
                )),
            );
        } else if results.is_empty() {
            let hint = if query_len > 0 && query_len < 3 {
                "En az 3 karakter girin"
            } else if query_len >= 3 {
                crate::i18n::tr("serverSettings.members.noSearchResult")
            } else {
                crate::i18n::tr("roles.typeToSearch")
            };
            list = list.child(
                div()
                    .px(px(12.0))
                    .py(px(12.0))
                    .italic()
                    .text_center()
                    .text_size(px(12.0))
                    .line_height(px(16.0))
                    .text_color(Theme::text_muted())
                    .child(hint),
            );
        } else {
            for m in results {
                let name = m
                    .display_name
                    .clone()
                    .filter(|n| !n.is_empty())
                    .unwrap_or_else(|| m.username.clone());
                let this_assigning = assigning == Some(m.user_id);
                let disabled = assigning.is_some() && !this_assigning;
                let face = self.avatar(m.avatar_url.as_deref(), &name, 24.0, 10.0, cx);
                let member = m.clone();
                list = list.child(
                    Button::frame(SharedString::from(format!("ss-role-assign-{}", m.user_id)))
                        .w_full()
                        .gap(px(10.0))
                        .px(px(12.0))
                        .py(px(6.0))
                        .rounded(px(6.0))
                        .when(disabled, |b| b.opacity(0.4))
                        .when(!disabled && !this_assigning, |b| {
                            b.cursor_pointer()
                                .hover(|s| s.bg(alpha(Theme::surface_inset(), 0.5)))
                                .on_click(cx.listener(move |this, _, _, cx| this.ss_role_assign_member(member.clone(), cx)))
                        })
                        .child(div().size(px(24.0)).flex_none().rounded_full().overflow_hidden().child(face))
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .child(
                                    div()
                                        .truncate()
                                        .text_size(px(12.0))
                                        .line_height(px(16.0))
                                        .font(crate::theme::inter(FontWeight::MEDIUM))
                                        .text_color(Theme::text_secondary())
                                        .child(SharedString::from(name)),
                                )
                                .child(
                                    div()
                                        .truncate()
                                        .text_size(px(10.0))
                                        .line_height(px(15.0))
                                        .text_color(Theme::text_muted())
                                        .child(SharedString::from(format!("@{}", m.username))),
                                ),
                        )
                        .child(if this_assigning {
                            crate::ui::spinner(
                                SharedString::from(format!("ss-role-assign-sp-{}", m.user_id)),
                                14.0,
                                Theme::accent_primary_text(),
                            )
                            .into_any_element()
                        } else {
                            div()
                                .size(px(16.0))
                                .flex_none()
                                .rounded(px(4.0))
                                .border_2()
                                .border_color(Theme::border_strong())
                                .into_any_element()
                        }),
                );
            }
        }
        let close = cx.entity();
        Some(
            crate::ui::popover(at)
                .width(px(256.0))
                .on_dismiss(move |_, cx| {
                    close.update(cx, |this, cx| {
                        if let Some(form) = this.ss_role_form_mut() {
                            form.member_assigner = None;
                        }
                        cx.notify();
                    })
                })
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .child(header)
                        .child(div().id("ss-role-assign-list").max_h(px(240.0)).overflow_y_scroll().child(list)),
                )
                .into_any_element(),
        )
    }

    /// Removes the given users from the open role, then reloads the members (`handleRemoveMembersFromRole`).
    fn ss_role_remove_members(&mut self, users: Vec<i64>, cx: &mut Context<Self>) {
        let Some(state) = self.server_settings.as_ref() else { return };
        let (guild, instance) = (state.guild_id.clone(), state.instance);
        if !self.resolved_guild_access(&guild).has(1 << 41) {
            return;
        }
        let Some(form) = self.ss_role_form_mut().filter(|f| !f.removing) else { return };
        let Some(role_id) = form.editing_id.clone() else { return };
        form.removing = true;
        let (target, role) = (guild.clone(), role_id.clone());
        self.run_in_background(
            move |api| crate::rest::guilds::remove_role_from_members(&api, &target, &role, &users),
            move |this, result, cx| {
                let ok = result.is_ok();
                if let Err(_) = result {
                }
                let mut reload = None;
                if let Some(form) = this
                    .server_settings
                    .as_mut()
                    .filter(|s| s.guild_id == guild && s.instance == instance)
                    .and_then(|s| s.roles.as_mut())
                    .and_then(|r| r.form.as_mut())
                {
                    form.removing = false;
                    if ok {
                        form.remove_member = None;
                        form.bulk_remove = None;
                        reload = form.editing_id.clone();
                    }
                }
                if let Some(role) = reload {
                    this.ss_role_load_members(role, cx);
                }
                cx.notify();
            },
            cx,
        );
        cx.notify();
    }

    /// The confirm dialog of one member and the bulk remove dialog.
    pub(crate) fn ss_role_members_dialog(&mut self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let tr = crate::i18n::tr;
        let rs = self.server_settings.as_ref().and_then(|s| s.roles.as_ref())?;
        let form = rs.form.as_ref()?;
        let removing = form.removing;
        if let Some(member) = form.remove_member.clone() {
            let name = member.display_name.clone().filter(|n| !n.is_empty()).unwrap_or_else(|| member.username.clone());
            let owner = member.is_owner == Some(true);
            let user = member.user_id;
            let close = cx.entity();
            let note = |text: &str| {
                div()
                    .text_size(px(12.0))
                    .line_height(px(16.0))
                    .text_color(alpha(tw::red_400(), 0.8))
                    .child(SharedString::from(format!("• {text}")))
            };
            let body = div()
                .flex()
                .flex_col()
                .child(
                    div()
                        .flex()
                        .flex_wrap()
                        .text_size(px(14.0))
                        .line_height(px(20.0))
                        .text_color(Theme::text_tertiary())
                        .child(div().text_color(tw::red_400()).font(crate::theme::inter(FontWeight::SEMIBOLD)).child(SharedString::from(name.clone())))
                        .child(SharedString::from(format!(" {}", tr("moderation.removeMemberConfirmDesc")))),
                )
                .child(
                    div()
                        .mt(px(12.0))
                        .p(px(12.0))
                        .rounded(px(8.0))
                        .border_1()
                        .border_color(alpha(tw::red_500(), 0.2))
                        .bg(alpha(tw::red_500(), 0.1))
                        .flex()
                        .flex_col()
                        .gap(px(8.0))
                        .child(
                            div()
                                .text_size(px(14.0))
                                .line_height(px(20.0))
                                .font(crate::theme::inter(FontWeight::MEDIUM))
                                .text_color(tw::red_400())
                                .child(tr("moderation.removeIrreversible")),
                        )
                        .child(
                            div()
                                .flex()
                                .flex_col()
                                .gap(px(4.0))
                                .child(note(tr("moderation.userLosesRole")))
                                .child(note(tr("moderation.serverPermissionsAffected")))
                                .child(note(tr("moderation.roomAccessChanged"))),
                        ),
                )
                .when(owner, |body| {
                    body.child(
                        div()
                            .mt(px(12.0))
                            .p(px(12.0))
                            .rounded(px(8.0))
                            .border_1()
                            .border_color(alpha(tw::amber_500(), 0.2))
                            .bg(alpha(tw::amber_500(), 0.1))
                            .child(
                                div()
                                    .mb(px(8.0))
                                    .flex()
                                    .items_center()
                                    .gap(px(8.0))
                                    .text_size(px(14.0))
                                    .line_height(px(20.0))
                                    .font(crate::theme::inter(FontWeight::MEDIUM))
                                    .text_color(tw::amber_400())
                                    .child(icon("icons/solar-crown-bold-duotone.svg", 16.0, tw::amber_400()))
                                    .child(tr("moderation.serverOwner")),
                            )
                            .child(
                                div()
                                    .text_size(px(12.0))
                                    .line_height(px(16.0))
                                    .text_color(alpha(tw::amber_400(), 0.8))
                                    .child(tr("moderation.ownerRoleRemoveNote")),
                            ),
                    )
                });
            return Some(
                ConfirmDialog::new("ss-role-member-remove", tr("moderation.removeMemberConfirmTitle"))
                    .icon("icons/solar-trash-bin-trash-bold-duotone.svg")
                    .danger()
                    .body(body)
                    .confirm_label(tr("moderation.confirmRemoveMember"))
                    .cancel_label(tr("moderation.cancelBtn"))
                    .loading(removing)
                    .on_dismiss(move |_, cx| {
                        close.update(cx, |this, cx| {
                            if let Some(form) = this.ss_role_form_mut().filter(|f| !f.removing) {
                                form.remove_member = None;
                            }
                            cx.notify();
                        })
                    })
                    .on_cancel(cx.listener(|this, _, _, cx| {
                        if let Some(form) = this.ss_role_form_mut().filter(|f| !f.removing) {
                            form.remove_member = None;
                        }
                        cx.notify();
                    }))
                    .on_confirm(cx.listener(move |this, _, _, cx| this.ss_role_remove_members(vec![user], cx)))
                    .into_any_element(),
            );
        }
        let bulk = form.bulk_remove.as_ref()?;
        let (selected, filter) = (bulk.selected.clone(), bulk.query.clone());
        let needle = filter.read(cx).text().trim().to_lowercase();
        let rows: Vec<GuildMemberListItem> = form
            .members
            .clone()
            .unwrap_or_default()
            .into_iter()
            .filter(|m| {
                needle.is_empty()
                    || m.username.to_lowercase().contains(&needle)
                    || m.display_name.as_deref().is_some_and(|n| n.to_lowercase().contains(&needle))
            })
            .collect();
        let count = selected.len();
        let mut list = div().flex().flex_col();
        for m in &rows {
            let uid = m.user_id;
            let ticked = selected.contains(&uid);
            let name = m.display_name.clone().filter(|n| !n.is_empty()).unwrap_or_else(|| m.username.clone());
            list = list.child(
                div()
                    .id(SharedString::from(format!("ss-role-bulk-{uid}")))
                    .w_full()
                    .flex()
                    .items_center()
                    .gap(px(12.0))
                    .px(px(12.0))
                    .py(px(8.0))
                    .rounded(px(8.0))
                    .cursor_pointer()
                    .hover(|s| s.bg(alpha(Theme::surface_overlay(), 0.4)))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if let Some(bulk) = this.ss_role_form_mut().and_then(|f| f.bulk_remove.as_mut()) {
                            if !bulk.selected.remove(&uid) {
                                bulk.selected.insert(uid);
                            }
                        }
                        cx.notify();
                    }))
                    .child(Checkbox::new(SharedString::from(format!("ss-role-bulk-check-{uid}")), ticked).on_change(
                        cx.listener(move |this, _, _, cx| {
                            cx.stop_propagation();
                            if let Some(bulk) = this.ss_role_form_mut().and_then(|f| f.bulk_remove.as_mut()) {
                                if !bulk.selected.remove(&uid) {
                                    bulk.selected.insert(uid);
                                }
                            }
                            cx.notify();
                        }),
                    ))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .child(
                                div()
                                    .truncate()
                                    .text_size(px(14.0))
                                    .line_height(px(20.0))
                                    .font(crate::theme::inter(FontWeight::MEDIUM))
                                    .text_color(Theme::text_secondary())
                                    .child(SharedString::from(name)),
                            )
                            .child(
                                div()
                                    .truncate()
                                    .text_size(px(12.0))
                                    .line_height(px(16.0))
                                    .text_color(Theme::text_tertiary())
                                    .child(SharedString::from(format!("@{}", m.username))),
                            ),
                    ),
            );
        }
        let close = cx.entity();
        let users: Vec<i64> = selected.iter().copied().collect();
        Some(
            Dialog::new("ss-role-bulk-remove")
                .plain()
                .max_width(672.0)
                .on_dismiss(move |_, cx| {
                    close.update(cx, |this, cx| {
                        if let Some(form) = this.ss_role_form_mut().filter(|f| !f.removing) {
                            form.bulk_remove = None;
                        }
                        cx.notify();
                    })
                })
                .child(
                    crate::ui::dialog::dialog_header()
                        .child(crate::ui::dialog::dialog_title(tr("roles.removeMembersFromRole"), 18.0))
                        .child(crate::ui::dialog::dialog_description(tr("roles.removeMembersFromRoleDescription"), 14.0)),
                )
                .child(
                    div()
                        .px(px(16.0))
                        .py(px(16.0))
                        .flex()
                        .flex_col()
                        .gap(px(16.0))
                        .child(
                            div()
                                .p(px(16.0))
                                .rounded(px(12.0))
                                .border_1()
                                .border_color(alpha(tw::red_500(), 0.2))
                                .bg(alpha(tw::red_500(), 0.1))
                                .child(
                                    div()
                                        .mb(px(8.0))
                                        .flex()
                                        .items_center()
                                        .gap(px(8.0))
                                        .text_color(tw::red_400())
                                        .font(crate::theme::inter(FontWeight::MEDIUM))
                                        .child(div().size(px(8.0)).rounded_full().bg(tw::red_400()))
                                        .child(tr("roles.warning")),
                                )
                                .child(
                                    div()
                                        .text_size(px(14.0))
                                        .line_height(px(20.0))
                                        .text_color(alpha(tw::red_400(), 0.8))
                                        .child(tr("roles.removeWarning")),
                                ),
                        )
                        .child(
                            Input::new("ss-role-bulk-search")
                                .height(40.0)
                                .icon("icons/solar-magnifer-bold-duotone.svg")
                                .child(filter),
                        )
                        .child(div().id("ss-role-bulk-list").h(px(280.0)).overflow_y_scroll().child(list)),
                )
                .child(
                    crate::ui::dialog::dialog_footer()
                        .justify_between()
                        .child(
                            div()
                                .text_size(px(14.0))
                                .line_height(px(20.0))
                                .font(crate::theme::inter(FontWeight::MEDIUM))
                                .text_color(tw::red_400())
                                .child(SharedString::from(if count > 0 {
                                    crate::i18n::format("roles.membersSelected", &[("count", &count.to_string())])
                                } else {
                                    tr("roles.selectMembersToRemove").to_owned()
                                })),
                        )
                        .child(
                            div()
                                .flex()
                                .gap(px(12.0))
                                .child(
                                    Button::new("ss-role-bulk-cancel", tr("roles.cancel"))
                                        .variant(ButtonVariant::Outline)
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            if let Some(form) = this.ss_role_form_mut().filter(|f| !f.removing) {
                                                form.bulk_remove = None;
                                            }
                                            cx.notify();
                                        })),
                                )
                                .child(
                                    Button::new(
                                        "ss-role-bulk-confirm",
                                        if removing {
                                            tr("roles.removing").to_owned()
                                        } else {
                                            crate::i18n::format("roles.removeMembers", &[("count", &count.to_string())])
                                        },
                                    )
                                    .variant(ButtonVariant::Destructive)
                                    .disabled(removing || count == 0)
                                    .on_click(cx.listener(move |this, _, _, cx| this.ss_role_remove_members(users.clone(), cx))),
                                ),
                        ),
                )
                .into_any_element(),
        )
    }
}

/// The category title from the catalog.
fn tr_label(cat: &perms::Category) -> String {
    crate::i18n::tr(cat.label_key).to_owned()
}

#[allow(dead_code)]
fn size_hint(_: ButtonSize) {}
