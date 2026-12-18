//! Shared channel/category permission state and editor bindings.
mod api;
mod groups;
mod model;
mod picker;
use groups::groups;
pub use model::{PermTarget, PermissionForm, PickerItem};
mod events;

fn tr(key: &str) -> &'static str {
    crate::i18n::tr_dynamic(key)
}
use crate::{home::HomeView, input::TextInput};
use crate::{
    theme::{alpha, tw, Theme},
    ui::{icon, Button, ButtonVariant},
};
use gpui::Entity;
use gpui::{div, prelude::*, px, AnyElement, Context, SharedString, Window};
use jubbio_ui::permission_manager::{
    PermissionAction, PermissionGroup, PermissionLabels, PermissionManager, PermissionRow, PermissionTarget,
};
use std::rc::Rc;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Scope {
    Channel,
    Category,
}

impl Scope {
    pub(crate) fn form<'a>(self, view: &'a HomeView) -> Option<&'a PermissionForm> {
        match self {
            Self::Channel => view.channel_settings.as_ref().map(|s| &s.perms),
            Self::Category => view.category_settings.as_ref().map(|s| &s.perms),
        }
    }
    pub(crate) fn form_mut<'a>(self, view: &'a mut HomeView) -> Option<&'a mut PermissionForm> {
        match self {
            Self::Channel => view.channel_settings.as_mut().map(|s| &mut s.perms),
            Self::Category => view.category_settings.as_mut().map(|s| &mut s.perms),
        }
    }
    pub(crate) fn key(self, suffix: &str) -> String {
        format!(
            "serverSettings.{}Settings.{suffix}",
            if self == Self::Channel { "channel" } else { "category" }
        )
    }
}

impl HomeView {
    pub(crate) fn permission_settings(
        &mut self,
        scope: Scope,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let Some(form) = scope.form(self) else {
            return div().into_any_element();
        };
        if let Some(error) = &form.load_error {
            return div()
                .flex()
                .flex_col()
                .items_start()
                .gap(px(12.0))
                .child(error.clone())
                .child(Button::new("permissions-retry", tr("common.retry"))
                    .on_click(cx.listener(move |this, _, _, cx| this.permission_reload(scope, cx))))
                .into_any_element();
        }
        let (loaded, private, saving, syncing, selected, removing, rows) = (
            form.loaded,
            form.is_private,
            form.saving,
            form.syncing,
            form.active_target.clone(),
            form.removing.clone(),
            form.targets.clone(),
        );
        let guild = match scope {
            Scope::Channel => self.channel_settings.as_ref().unwrap().guild_id.clone(),
            Scope::Category => self.category_settings.as_ref().unwrap().guild_id.clone(),
        };
        let kind = if scope == Scope::Channel {
            self.channel_settings.as_ref().unwrap().channel_type.as_str()
        } else {
            "category"
        }
        .to_owned();
        let mut targets = Vec::new();
        for row in rows.iter().filter(|r| !r.target_name.trim().is_empty()) {
            let user = self.stores.users.get(&row.target_id);
            let role = self
                .stores
                .guild_roles
                .get(&guild)
                .and_then(|roles| roles.get(&row.target_id));
            let username = (!row.is_role)
                .then(|| {
                    user.and_then(|v| v.get("username"))
                        .and_then(|v| v.as_str())
                        .map(str::to_owned)
                })
                .flatten();
            let url = user
                .and_then(|v| v.get("avatar_url"))
                .and_then(|v| v.as_str())
                .map(str::to_owned)
                .or_else(|| row.avatar_url.clone());
            let avatar = url.as_deref().and_then(|url| self.images.get(url, 24, cx));
            let color = role
                .and_then(|v| v.get("color"))
                .and_then(|v| v.as_u64())
                .filter(|v| *v != 0)
                .map(|v| gpui::rgb(v as u32))
                .unwrap_or(gpui::rgb(0x5865f2));
            let owner = self
                .guild_rows
                .get(&guild)
                .and_then(|v| v.get("owner_id").and_then(crate::wire::id))
                .is_some_and(|id| id == row.target_id);
            targets.push(PermissionTarget {
                id: row.permission_id.clone(),
                name: row.target_name.clone(),
                role: row.is_role,
                username,
                avatar,
                color,
                owner: !row.is_role && owner,
                primary: role
                    .and_then(|v| v.get("is_primary"))
                    .and_then(|v| v.as_bool())
                    .unwrap_or(false),
                removable: !(row.is_role && row.target_name == "all"),
                allow: row.allow,
                deny: row.deny,
            });
        }
        let mut content = div()
            .w_full()
            .flex()
            .flex_col()
            .gap(px(32.0))
            .child(self.permission_visibility(scope, private, saving, cx))
            .child(crate::server_settings::separator());
        if scope == Scope::Category {
            content = content
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .gap(px(12.0))
                        .px(px(16.0))
                        .py(px(12.0))
                        .rounded(px(12.0))
                        .border_1()
                        .border_color(Theme::border_default())
                        .bg(alpha(Theme::surface_overlay(), 0.4))
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .flex()
                                .items_center()
                                .gap(px(12.0))
                                .child(icon(
                                    "icons/lucide-refresh-cw.svg",
                                    18.0,
                                    Theme::text_secondary(),
                                ))
                                .child(
                                    div()
                                        .flex_1()
                                        .min_w_0()
                                        .child(text(&tr(&scope.key("syncPermissions")), 14.0, Theme::text_primary()))
                                        .child(text(
                                            &tr(&scope.key("syncPermissionsDesc")),
                                            12.0,
                                            Theme::text_tertiary(),
                                        )),
                                ),
                        )
                        .child(
                            Button::new("permissions-sync", tr(&scope.key("syncToChannels")))
                                .disabled(syncing || saving)
                                .on_click(cx.listener(|this, _, _, cx| this.cats_sync(cx))),
                        ),
                )
                .child(crate::server_settings::separator());
        }
        if !loaded {
            return content.child(permission_skeleton()).into_any_element();
        }
        let manager: PermissionManager<HomeView> = PermissionManager {
            scroll: match scope {
                Scope::Channel => self.channel_settings.as_ref().unwrap().content_scroll.clone(),
                Scope::Category => self.category_settings.as_ref().unwrap().content_scroll.clone(),
            },
            panel_id: match scope {
                Scope::Channel => format!("channel-{}", self.channel_settings.as_ref().unwrap().channel_id),
                Scope::Category => format!("category-{}", self.category_settings.as_ref().unwrap().category_id),
            },
            target_layout: scope.form(self).unwrap().target_layout.clone(),
            labels: PermissionLabels {
                title: format!(
                    "{} {}",
                    tr(if scope == Scope::Category {
                        "roles.category"
                    } else {
                        "roles.channel"
                    }),
                    tr("roles.permissionsLabel")
                ),
                description: tr("roles.managePermissionsDescription").into(),
                select_target: tr("roles.selectRoleOrMember").into(),
                permissions: tr("roles.permissionsLabel").into(),
                give_access: tr("roles.giveAccess").into(),
                roles: tr("roles.roles").into(),
                members: tr("roles.members").into(),
                role: tr("roles.role").into(),
                member: tr("roles.member").into(),
                empty_title: tr("roles.editPermissions").into(),
                empty_description: tr("roles.editPermissionsDescription").into(),
            },
            targets,
            groups: groups(&kind),
            selected,
            removing,
            disabled: saving || syncing,
            on_action: Rc::new(move |action, this, _, cx| this.permission_action(scope, action, cx)),
        };
        let slot = crate::scroll_cull::cull::probe(
            window, cx, &manager.scroll,
            SharedString::from(format!("permission-manager-{}", manager.panel_id)),
        );
        let editor = slot.visible.then(|| manager.render(window, cx));
        content.child(slot.wrap_isolated(editor)).into_any_element()
    }

    fn permission_action(&mut self, scope: Scope, action: PermissionAction, cx: &mut Context<Self>) {
        let Some(form) = scope.form_mut(self) else { return };
        if form.saving || form.assigning || form.syncing {
            return;
        }
        match action {
            PermissionAction::Select(id) => form.active_target = Some(id),
            PermissionAction::Set { target, bit, state } => {
                if let Some(row) = form.targets.iter_mut().find(|r| r.permission_id == target) {
                    row.set(bit, state);
                }
            }
            PermissionAction::Remove(id) => match scope {
                Scope::Channel => self.cs_remove_permission(id, cx),
                Scope::Category => self.cats_remove_permission(id, cx),
            },
            PermissionAction::GiveAccess => {
                match scope {
                    Scope::Channel => self.cs_open_picker(cx),
                    Scope::Category => self.cats_open_picker(cx),
                };
            }
        }
        cx.notify();
    }

    fn permission_visibility(&self, scope: Scope, private: bool, disabled: bool, cx: &mut Context<Self>) -> AnyElement {
        div()
            .flex()
            .flex_col()
            .gap(px(12.0))
            .child(crate::ui::SectionHeader::new(&tr(&scope.key("accessStatus"))).icon("icons/solar-eye-bold-duotone.svg").description(&tr(&scope.key("accessStatusDesc"))).mb(8.0).element())
            .child(
                div()
                    .id("permissions-visibility")
                    .w_full()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap(px(12.0))
                    .px(px(16.0))
                    .py(px(12.0))
                    .rounded(px(12.0))
                    .bg(if private {
                        alpha(Theme::surface_inset(), 0.4)
                    } else {
                        alpha(tw::emerald_500(), 0.1)
                    })
                    .when(!disabled, |d| d.cursor_pointer())
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if !disabled {
                            if let Some(form) = scope.form_mut(this) {
                                form.is_private = !private;
                            }
                            cx.notify();
                        }
                    }))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .items_center()
                            .gap(px(12.0))
                            .child(icon(
                                if private {
                                    "icons/solar-lock-bold-duotone.svg"
                                } else {
                                    "icons/solar-global-bold-duotone.svg"
                                },
                                24.0,
                                if private {
                                    Theme::text_secondary()
                                } else {
                                    tw::emerald_400()
                                },
                            ))
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .child(text(
                                        &tr(&scope.key(if scope == Scope::Channel {
                                            "channelAccess"
                                        } else {
                                            "categoryAccess"
                                        })),
                                        14.0,
                                        Theme::text_primary(),
                                    ))
                                    .child(text(
                                        &tr(&scope.key(match (scope, private) {
                                            (Scope::Channel, true) => "channelPrivate",
                                            (Scope::Channel, false) => "channelPublic",
                                            (Scope::Category, true) => "categoryPrivate",
                                            _ => "categoryPublic",
                                        })),
                                        12.0,
                                        Theme::text_tertiary(),
                                    )),
                            ),
                    )
                    .child(
                        div()
                            .id("permissions-switch-hitbox")
                            .on_mouse_down(gpui::MouseButton::Left, |_, _, cx| cx.stop_propagation())
                            .on_click(|_, _, cx| cx.stop_propagation())
                            .child(
                                crate::ui::IosSwitch::new("permissions-public", !private)
                                    .disabled(disabled)
                                    .on_toggle(cx.listener(move |this, _, _, cx| {
                                        if !disabled {
                                            if let Some(form) = scope.form_mut(this) {
                                                form.is_private = !private;
                                            }
                                            cx.notify();
                                        }
                                    })),
                            ),
                    ),
            )
            .when(scope == Scope::Channel && private, |d| {
                d.child(
                    div()
                        .px(px(12.0))
                        .py(px(10.0))
                        .rounded(px(8.0))
                        .border_1()
                        .border_color(alpha(tw::blue_500(), 0.2))
                        .bg(alpha(tw::blue_500(), 0.1))
                        .child(text(
                            &tr("serverSettings.channelSettings.privateChannelNote"),
                            12.0,
                            tw::blue_300(),
                        )),
                )
            })
            .into_any_element()
    }
}

fn text(value: &str, size: f32, color: gpui::Rgba) -> AnyElement {
    div()
        .text_size(px(size))
        .line_height(px(size * 1.4))
        .text_color(color)
        .child(SharedString::from(value.to_owned()))
        .into_any_element()
}

pub(crate) fn permission_skeleton() -> AnyElement {
    let block = |w: f32, h: f32| div().w(px(w)).h(px(h)).rounded(px(6.0)).bg(Theme::surface_overlay());
    div()
        .w_full()
        .flex()
        .flex_col()
        .gap(px(16.0))
        .child(block(220.0, 20.0))
        .child(block(340.0, 14.0))
        .child(
            div()
                .flex()
                .gap(px(16.0))
                .child(
                    div()
                        .w(px(220.0))
                        .flex_none()
                        .flex()
                        .flex_col()
                        .gap(px(8.0))
                        .children((0..4).map(|_| block(220.0, 48.0))),
                )
                .child(
                    div()
                        .flex_1()
                        .h(px(280.0))
                        .rounded(px(12.0))
                        .bg(Theme::surface_overlay()),
                ),
        )
        .into_any_element()
}

pub use jubbio_ui::permission_manager::PermissionState as PermState;

pub(crate) fn settings_label(value: &str) -> AnyElement {
    div()
        .mb(px(6.0))
        .text_size(px(14.0))
        .line_height(px(19.0))
        .text_color(Theme::text_tertiary())
        .child(SharedString::from(value.to_owned()))
        .into_any_element()
}

/// Mirrors validateGeneralName: trim, UTF-16 length and the web's injection checks.
pub(crate) fn name_error(name: &str, category: bool) -> Option<String> {
    let field = if category { crate::i18n::tr("server.createCategory.categoryName") } else { crate::i18n::tr("server.createChannel.channelName") };
    let name = name.trim();
    if name.is_empty() {
        return Some(crate::i18n::format("validation.nameRequired", &[("field", field)]));
    }
    if name.encode_utf16().count() > 50 {
        return Some(crate::i18n::format("validation.nameTooLong", &[("field", field)]));
    }
    let lower = name.to_lowercase();
    let bytes = name.as_bytes();
    let tag = bytes.iter().enumerate().any(|(i, b)| {
        *b == b'<'
            && (name[i + 1..].contains('>')
                || bytes.get(i + 1).is_some_and(u8::is_ascii_alphabetic)
                || (bytes.get(i + 1) == Some(&b'/') && bytes.get(i + 2).is_some_and(u8::is_ascii_alphabetic)))
    });
    if tag || lower.contains("javascript:") || lower.contains("data:") {
        return Some(crate::i18n::format("validation.nameNoHtml", &[("field", field)]));
    }
    None
}
