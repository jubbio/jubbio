//! RoleColorSettings and the owner-only rows of RolePermissionsSettings.
use super::*;
use crate::guild_admin_tools::{note, row, secondary_rgb, show_role_grants, styled_name};
use crate::i18n::tr;
use crate::ui::{action_icons, GifHover, SimpleTooltip, Switch};

const GRADIENT_ENDS: [u32; 12] = [
    0xa78bfa, 0xfe989a, 0xf88535, 0x38bdf8, 0xa855f7, 0xfbbf24,
    0xf43f5e, 0xa3e635, 0x67e8f9, 0xf472b6, 0xfd9a87, 0xcbd5e1,
];

pub(super) fn gradient(first: u32, last: u32) -> gpui::Background {
    gpui::linear_gradient(105.,
        gpui::linear_color_stop(gpui::rgb(first), 0.),
        gpui::linear_color_stop(gpui::rgb(last), 1.))
}

fn hsv(color: u32) -> (f32, f32, f32) {
    crate::ui::rgb_to_hsv((((color >> 16) & 255) as f32 / 255., ((color >> 8) & 255) as f32 / 255., (color & 255) as f32 / 255.))
}

impl RoleForm {
    pub(super) fn current_color(&self) -> u32 {
        if self.picking_secondary {
            if let Some(second) = self.options.as_ref().and_then(|d| d.value.secondary_color) { return second; }
        }
        self.color
    }

    pub(super) fn change_color(&mut self, value: u32) {
        if self.saving || self.deleting || self.orig.as_ref().is_some_and(Role::is_all) { return; }
        if self.picking_secondary {
            if let Some(second) = self.options.as_mut().and_then(|d| d.value.secondary_color.as_mut()) { *second = value; }
        } else {
            self.color = value;
        }
    }
}

impl HomeView {
    fn role_color_field(&self, color: u32, secondary: bool, disabled: bool, cx: &mut Context<Self>) -> AnyElement {
        let (id, anchor, label) = if secondary {
            ("ss-role-secondary", "ss-role-secondary-box", "guildTools.secondary")
        } else {
            ("ss-role-primary", "ss-role-color-preview-box", "roles.roleColor")
        };
        div().id(id).debug_selector(|| id.into()).relative().h(px(36.)).flex().items_center().gap(px(8.))
            .px(px(8.)).rounded(px(8.)).border_1().border_color(Theme::border_default())
            .bg(alpha(Theme::surface_inset(), 0.4))
            .child(crate::ui::anchor::surface_probe(anchor))
            .child(div().size(px(20.)).rounded(px(6.)).bg(gpui::rgb(color))
                .border_1().border_color(alpha(tw::white(), 0.15)))
            .child(note(format!("#{color:06X}")).font_family("Consolas").text_size(px(12.)))
            .child(icon(action_icons::EDIT, 14., Theme::text_tertiary()))
            .simple_tooltip(format!("{id}-tip"), tr(label))
            .when(disabled, |d| d.opacity(0.6))
            .when(!disabled, |d| d.cursor_pointer().hover(|s| s.border_color(Theme::text_tertiary()))
                .on_click(cx.listener(move |this, event: &gpui::ClickEvent, window, cx| {
                    let input = cx.new(|cx| {
                        let mut field = TextInput::new("#RRGGBB", false, cx).with_max_len(7);
                        field.set_text(&format!("#{color:06X}"), cx);
                        field
                    });
                    cx.subscribe(&input, |this, field, _: &Edited, cx| {
                        if let Some(form) = this.ss_role_form_mut().filter(|f| {
                            f.color_picker.as_ref().is_some_and(|(_, i)| i.entity_id() == field.entity_id())
                        }) {
                            if let Some(value) = secondary_rgb(field.read(cx).text()) {
                                let (h, s, _) = hsv(value);
                                if s > 0. { form.color_hue = h; }
                                form.change_color(value);
                            }
                        }
                        cx.notify();
                    }).detach();
                    input.read(cx).focus(window);
                    if let Some(form) = this.ss_role_form_mut() {
                        let (h,s,_) = hsv(color);
                        if s > 0. { form.color_hue = h; }
                        form.picking_secondary = secondary;
                        form.color_picker = Some((event.position(), input));
                    }
                    cx.notify();
                })))
            .into_any_element()
    }

    pub(super) fn role_colors(&self, form: &RoleForm, cx: &mut Context<Self>) -> AnyElement {
        let is_all = form.orig.as_ref().is_some_and(Role::is_all);
        let busy = form.deleting || form.saving;
        let show = self.role_draft_visible(form);
        let color = form.color;
        let second = form.options.as_ref().filter(|_| show).and_then(|d| d.value.secondary_color);
        let name = form.name.read(cx).text().trim().to_owned();
        let preview = if name.is_empty() { tr("roles.roleName") } else { name.as_str() };
        let title = row().justify_between().gap(px(12.)).px(px(16.)).py(px(12.))
            .bg(alpha(Theme::surface_inset(), 0.3)).border_b_1().border_color(alpha(Theme::border_default(), 0.5))
            .child(div().min_w_0()
                .child(note(tr("roles.roleColor")).text_size(px(16.)).line_height(px(24.))
                    .font(crate::theme::inter(FontWeight::SEMIBOLD)).text_color(Theme::text_primary()))
                .child(note(tr("roles.roleColorDescription")).text_size(px(12.)).text_color(Theme::text_muted())))
            .when(show, |r| r.child(row()
                .child(note(tr("guildTools.gradient")).text_size(px(14.)))
                .child(div().flex_none().debug_selector(|| "role-gradient".into())
                    .child(Switch::new("role-gradient", second.is_some()).disabled(busy)
                        .on_toggle(cx.listener(move |this, _, _, cx| {
                            cx.stop_propagation();
                            if let Some(f) = this.ss_role_form_mut().filter(|f| !f.saving && !f.deleting) {
                                f.color_picker = None;
                                if let Some(draft) = &mut f.options { draft.gradient(second.is_none()); }
                                cx.notify();
                            }
                        }))))));
        let mut fields = row().min_w_0().child(self.role_color_field(color, false, is_all || busy, cx));
        if let Some(second) = second {
            fields = fields.child(icon("icons/lucide-arrow-right.svg", 16., Theme::text_muted()))
                .child(self.role_color_field(second, true, busy, cx));
        }
        let preview = if is_all {
            note(tr("roles.allRoleColorInfo")).text_size(px(12.)).text_color(Theme::text_muted()).into_any_element()
        } else {
            div().id("ss-role-color-preview").gif_hover("ss-role-color-preview")
                .debug_selector(|| "ss-role-color-preview".into())
                .flex().items_center().gap(px(8.)).max_w(px(192.)).min_w_0().rounded_full()
                .px(px(12.)).py(px(6.)).border_1().border_color(alpha(Theme::border_default(), 0.6))
                .bg(alpha(Theme::surface_inset(), 0.4))
                .child(div().size(px(10.)).flex_none().rounded_full().bg(gpui::rgb(color))
                    .when_some(second, |d,end| d.bg(gradient(color, end))))
                .child(div().min_w_0().truncate().text_size(px(14.)).font(crate::theme::inter(FontWeight::SEMIBOLD))
                    .text_color(gpui::rgb(color)).child(styled_name(preview, color, second, "ss-role-color-preview")))
                .into_any_element()
        };
        let mut presets = row().w_full().gap(px(8.));
        for (&first, last) in PRESET_COLORS.iter().zip(GRADIENT_ENDS) {
            let selected = color == first && second.is_none_or(|value| value == last);
            let label = if second.is_some() { format!("#{first:06X} → #{last:06X}") } else { format!("#{first:06X}") };
            presets = presets.child(div().id(SharedString::from(format!("ss-role-col-{first:06x}")))
                .h(px(28.)).min_w(px(26.)).flex_1().rounded(px(6.)).bg(gpui::rgb(first))
                .flex().items_center().justify_center()
                .when(second.is_some(), |d| d.bg(gradient(first,last)))
                .when(selected, |d| d.border_2().border_color(Theme::text_secondary())
                    .child(icon(action_icons::CHECK,16.,tw::black())))
                .simple_tooltip(format!("ss-role-col-tip-{first:06x}"), label)
                .when(!busy, |d| d.cursor_pointer().hover(|s| s.border_1().border_color(Theme::text_primary()))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if let Some(form) = this.ss_role_form_mut().filter(|f| !f.saving && !f.deleting) {
                            form.color_picker = None;
                            form.color = first;
                            if let Some(end) = form.options.as_mut().and_then(|o| o.value.secondary_color.as_mut()) {
                                *end = last;
                            }
                            cx.notify();
                        }
                    }))));
        }
        div().w_full().min_w_0().rounded(px(12.)).border_1().border_color(Theme::border_default())
            .overflow_hidden().bg(alpha(Theme::surface_overlay(), 0.4))
            .child(title)
            .child(div().flex().flex_col().gap(px(14.)).p(px(16.))
                .child(row().justify_between().gap(px(12.)).child(fields).child(preview))
                .when(!is_all, |body| body.child(presets)))
            .into_any_element()
    }

    pub(super) fn role_fuel(&self, form: &RoleForm, cx: &mut Context<Self>) -> Option<AnyElement> {
        let draft = form.options.as_ref().filter(|_| self.role_draft_visible(form))?;
        let reason = Self::fuel_reason(form, draft);
        let fuel = draft.value.fuel_assignment;
        Some(self.ss_role_setting_item("fuel", tr("guildTools.fuel"),
            reason.as_deref().unwrap_or_else(|| tr("guildTools.fuelHint")), fuel,
            (!fuel && reason.is_some()) || form.saving, "", gpui::rgb(0x84cc16),
            |f, value| if let Some(d) = &mut f.options { d.value.fuel_assignment = value; }, true, cx))
    }

    pub(super) fn role_privileges(&self, category: &str, form: &RoleForm, query: &str, cx: &mut Context<Self>) -> Option<AnyElement> {
        let draft = form.options.as_ref().filter(|_| self.role_draft_visible(form))?;
        let matches = |term: &str| query.is_empty() || term.to_lowercase().contains(query);
        let value = &draft.value;
        let busy = form.saving || form.deleting;
        match category {
            "important" if [tr("guildTools.mfa"), tr("guildTools.mfaHint"), "2FA"].iter().any(|s| matches(s)) => {
                Some(self.ss_role_setting_item("mfa", tr("guildTools.mfa"), tr("guildTools.mfaHint"),
                    value.requires_2fa, busy, "", tw::emerald_500(),
                    |f, value| if let Some(d) = &mut f.options { d.value.requires_2fa = value; }, true, cx))
            }
            "messages" if [tr("guildTools.exempt"), tr("guildTools.exemptHint")].iter().any(|s| matches(s)) => {
                Some(self.ss_role_setting_item("slowmode-exempt", tr("guildTools.exempt"), tr("guildTools.exemptHint"),
                    value.slowmode_exempt, busy, "", tw::emerald_500(),
                    |f, value| if let Some(d) = &mut f.options { d.value.slowmode_exempt = value; }, true, cx))
            }
            "members" if show_role_grants(form.permissions) => {
                let (targets,hints) = self.role_targets(draft);
                let all = matches(tr("guildTools.delegation")) || hints.iter().any(|key| matches(tr(*key)));
                let rows = self.server_settings.as_ref()?.roles.as_ref()?.roles.as_ref()?;
                let selected = value.grants.as_deref().unwrap_or_default();
                let mut cards = row().id("role-grant-list").max_h(px(176.)).overflow_y_scroll().py(px(2.));
                let mut count = 0;
                for target in targets.iter().filter_map(|id| rows.iter().find(|r| &r.id == id)).filter(|r| all || matches(&r.name)) {
                    let id = target.id.clone();
                    let checked = selected.contains(&id);
                    let disabled = busy || !checked && selected.len() >= 100;
                    count += 1;
                    cards = cards.child(div().id(SharedString::from(format!("role-grant-{id}")))
                        .debug_selector(|| format!("role-grant-{id}"))
                        .flex().items_center().gap(px(8.)).max_w_full().h(px(32.)).rounded_full().px(px(10.))
                        .border_1().border_color(Theme::border_default()).bg(alpha(Theme::surface_overlay(), 0.4))
                        .when(checked, |d| d.bg(Theme::accent_subtle()).border_color(alpha(Theme::accent_primary(), 0.4)))
                        .child(div().size(px(10.)).flex_none().rounded_full().bg(gpui::rgb(target.color_hex())))
                        .child(note(target.name.clone()).min_w_0().truncate().text_size(px(12.)))
                        .child(icon(if checked { action_icons::CONFIRMED } else { "icons/solar-add-circle-bold-duotone.svg" },
                            16., if checked { Theme::accent_primary_text() } else { Theme::text_muted() }))
                        .when(disabled, |d| d.opacity(0.5))
                        .when(!disabled, |d| d.cursor_pointer().hover(|s| s.bg(Theme::interactive_hover()))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                cx.stop_propagation();
                                if let Some(f) = this.ss_role_form_mut().filter(|f| !f.saving && !f.deleting && show_role_grants(f.permissions)) {
                                    if let Some(d) = &mut f.options { d.toggle_grant(&id); }
                                    cx.notify();
                                }
                            }))));
                }
                if !all && count == 0 { return None; }
                Some(div().w_full().flex().flex_col().gap(px(4.)).px(px(16.)).py(px(12.))
                    .child(note(tr("guildTools.delegation")).text_size(px(14.)).font(crate::theme::inter(FontWeight::MEDIUM)))
                    .children(hints.into_iter().map(|key| note(tr(key)).text_size(px(12.)).text_color(Theme::text_muted())))
                    .when(count > 0, |d| d.child(cards.mt(px(6.))))
                    .into_any_element())
            }
            _ => None,
        }
    }
}

#[cfg(all(test, debug_assertions))]
#[gpui::test]
fn role_options_share_the_save_bar_and_recheck_permissions(cx: &mut gpui::TestAppContext) {
    cx.update(|cx| {
        jubbio_ui::init(cx);
        crate::input::bind_keys(cx);
        let view = cx.new(|cx| HomeView::create(cx, false));
        view.update(cx, |view, cx| {
            view.ss_fixture(cx);
            view.ss_role_preview_fixture("general", cx);
            assert!(!view.ss_tab_dirty("roles", cx));
            let draft = view.ss_role_form_mut().unwrap().options.as_mut().unwrap();
            assert_eq!(draft.value.secondary_color, Some(0xa78bfa));
            draft.gradient(false);
            draft.value.slowmode_exempt = true;
            draft.value.requires_2fa = false;
            draft.toggle_grant("102");
            assert!(view.ss_any_dirty(cx));
            view.ss_tab_revert("roles", cx);
            assert!(!view.ss_tab_dirty("roles", cx));
            let form = view.server_settings.as_ref().unwrap().roles.as_ref().unwrap().form.as_ref().unwrap();
            let draft = form.options.as_ref().unwrap();
            assert!(draft.value.requires_2fa);
            assert_eq!(draft.value.secondary_color, Some(0xa78bfa));
            assert!(view.role_privileges("important", form, "2fa", cx).is_some());
            assert!(view.role_privileges("members", form, "", cx).is_some());
            view.ss_role_form_mut().unwrap().permissions |= crate::permissions::MANAGE_ROLES;
            let form = view.server_settings.as_ref().unwrap().roles.as_ref().unwrap().form.as_ref().unwrap();
            assert!(view.role_privileges("members", form, "", cx).is_none());
            view.ss_role_preview_fixture("new", cx);
            let form = view.ss_role_form_mut().unwrap();
            assert!(form.options.is_none() && form.editing_id.is_none() && form.members.is_none());
        });
    });
}
