//! The category settings panel (`components/app/server/CategorySettingsPanel.tsx` +
//! `SettingPanelLayout.tsx`, and `settings/CategoryGeneralSettings.tsx` /
//! `settings/CategoryPermissionsSettings.tsx`; Slint secondary reference).
//!
//! Opened from a category header's right-click menu ("Kategori Ayarları") by the server owner.
//! Uses the shared `jubbio-ui::SettingPanelLayout`; screen bindings live in `layout.rs`.
//!
//! Tabs (React): General (name) and Permissions (public / private visibility, a "sync to channels"
//! action, an allow-list of roles & members with a per-target tri-state permission matrix, and a
//! "Give access" picker).
use crate::channel_settings::cs_confirm;
use crate::home::HomeView;
use crate::input::{Edited, TextInput};
use crate::rest::channels::Category;
use crate::server_settings::counter;

use crate::theme::{alpha, tw, Theme};
use crate::ui::icon;
use gpui::{
    div, prelude::*, px, AnyElement, Context, Entity, FontWeight, SharedString,
    Window,
};

mod hooks;
mod layout;
mod general;

const NAME_MAX: usize = 50;

use crate::settings_permissions::PermissionForm as CategoryPermsForm;

/// Open/close + per-tab state of the category settings panel.
pub struct CategorySettingsState {
    pub guild_id: String,
    pub category_id: String,
    pub category_name: String,
    pub active: &'static str,
    pub saving: bool,
    pub confirm_delete: bool,
    pub general_loaded: bool,
    pub base_name: String,
    pub content_scroll: gpui::ScrollHandle,
    pub nav_scroll: gpui::ScrollHandle,
    pub motion: jubbio_ui::setting_panel::PanelMotion,
    pub name: Entity<TextInput>,
    pub perms: CategoryPermsForm,
}

impl CategorySettingsState {
    fn new(guild_id: String, category_id: String, category_name: String, cx: &mut Context<HomeView>) -> Self {
        let name = cx.new(|cx| {
            TextInput::new(crate::i18n::tr("serverSettings.categorySettings.namePlaceholder"), false, cx)
                .with_max_len(NAME_MAX).with_text_size(14.0)
                .with_placeholder_alpha(1.0)
        });
        cx.subscribe(&name, |this, _, _: &Edited, cx| {
            if this.category_settings.is_some() {
                cx.notify();
            }
        })
        .detach();
        Self {
            guild_id,
            category_id,
            base_name: category_name.clone(),
            category_name,
            active: "general",
            saving: false,
            confirm_delete: false,
            general_loaded: false,
            content_scroll: gpui::ScrollHandle::new(),
            nav_scroll: gpui::ScrollHandle::new(),
            motion: Default::default(),
            name,
            perms: CategoryPermsForm::default(),
        }
    }

    pub(crate) fn tabs(&self) -> Vec<super::server_settings::Tab> {
        use super::server_settings::Tab;
        let tr = crate::i18n::tr;
        vec![
            Tab::new(
                "general",
                tr("serverSettings.categorySettings.generalTab"),
                "icons/solar-settings-bold.svg",
                &tr("serverSettings.categorySettings.generalGroup"),
            ),
            Tab::new(
                "permissions",
                tr("serverSettings.categorySettings.permissionsTab"),
                "icons/solar-shield-bold-duotone.svg",
                &tr("serverSettings.categorySettings.accessGroup"),
            ),
        ]
    }


    fn general_dirty(&self, cx: &Context<HomeView>) -> bool {
        self.general_loaded && self.name.read(cx).text() != self.base_name
    }

    fn perms_dirty(&self) -> bool {
        self.perms.loaded
            && (self.perms.is_private != self.perms.base_is_private
                || self.perms.targets.iter().any(|t| t.allow != t.base_allow || t.deny != t.base_deny))
    }


}

impl HomeView {
    pub(crate) fn bench_category_settings(&mut self, tab: &str, cx: &mut Context<Self>) {
        let mut state = CategorySettingsState::new("qa-guild".into(), "qa-category".into(), "Test kategorisi".into(), cx);
        state.active = state.tabs().into_iter().find(|item| item.id == tab).expect("invalid category benchmark tab").id;
        state.name.update(cx, |input, cx| input.set_text("Test kategorisi", cx));
        state.general_loaded = true;
        state.perms.loaded = true;
        self.category_settings = Some(state);
    }

    pub(crate) fn open_category_settings(&mut self, guild_id: String, category_id: String, category_name: String, cx: &mut Context<Self>) {
        let state = CategorySettingsState::new(guild_id.clone(), category_id.clone(), category_name, cx);
        self.category_settings = Some(state);
        self.load_category_settings_general(guild_id, category_id, cx);
        cx.notify();
    }

    pub(crate) fn close_category_settings(&mut self, cx: &mut Context<Self>) {
        if self.category_settings.is_some() {
            self.category_settings = None;
            cx.notify();
        }
    }

    fn cats_select_tab(&mut self, id: &'static str, cx: &mut Context<Self>) {
        if self.cats_block_navigation(cx) {
            return;
        }
        let Some(state) = self.category_settings.as_mut() else { return };
        if state.active == id {
            return;
        }
        state.active = id;
        state.motion.tab_changed();
        state.content_scroll.set_offset(gpui::point(px(0.0), px(0.0)));
        let (guild, category) = (state.guild_id.clone(), state.category_id.clone());
        if id == "permissions" && !state.perms.loaded {
            self.load_category_permissions(guild, category, cx);
        } else {
            cx.notify();
        }
    }

    fn load_category_settings_general(&mut self, guild_id: String, category_id: String, cx: &mut Context<Self>) {
        let Some(session) = self.data().map(|data| data.session.clone()) else { return };
        let Some(instance) = self.category_settings.as_ref().map(|s| s.name.entity_id()) else { return };
        let task = cx.background_spawn(async move {
            let api = crate::app_api::AppApi::for_session(session, 0)?;
            crate::rest::channels::get_category(&api, &guild_id, &category_id)
        });
        cx.spawn(async move |this, cx| {
            let result = task.await;
            this.update(cx, |this, cx| {
                let Some(state) = this.category_settings.as_mut().filter(|s| s.name.entity_id() == instance) else { return };
                if let Ok(data) = result {
                    apply_category_general(state, &data, cx);
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    pub(crate) fn load_category_permissions(&mut self, _guild_id: String, _category_id: String, cx: &mut Context<Self>) {
        self.permission_reload(crate::settings_permissions::Scope::Category, cx);
    }



    fn cats_save_general(&mut self, cx: &mut Context<Self>) {
        let Some(session) = self.data().map(|data| data.session.clone()) else { return };
        let Some(state) = self.category_settings.as_mut() else { return };
        if state.saving || !state.general_dirty(cx) {
            return;
        }
        let name = state.name.read(cx).text().to_owned();
        if crate::settings_permissions::name_error(&name, true).is_some() {
            return;
        }
        let (guild, category) = (state.guild_id.clone(), state.category_id.clone());
        let instance = state.name.entity_id();
        state.saving = true;
        cx.notify();
        let mut data = crate::rest::channels::UpdateCategoryData::default();
        data.name = Some(name.clone());
        let task = cx.background_spawn(async move {
            let api = crate::app_api::AppApi::for_session(session, 0)?;
            crate::rest::channels::update_category(&api, &guild, &category, &data)
        });
        cx.spawn(async move |this, cx| {
            let result = task.await;
            this.update(cx, |this, cx| {
                let Some(state) = this.category_settings.as_mut().filter(|s| s.name.entity_id() == instance) else { return };
                state.saving = false;
                match result {
                    Ok(updated) => {
                        let committed = crate::server_settings::decode_entities(&updated.name);
                        if state.name.read(cx).text() == name {
                            state.name.update(cx, |input, cx| input.set_text(&committed, cx));
                        }
                        state.base_name = committed.clone();
                        state.category_name = committed;
                    }
                    Err(error) => this.toast(crate::auth::ToastKind::Error, &error.message, "", cx),
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    pub(crate) fn cats_save_permissions(&mut self, cx: &mut Context<Self>) {
        self.permission_save(crate::settings_permissions::Scope::Category, cx);
    }

    /// Syncs the category's permissions to all its channels (React `syncCategoryPermissions`).
    pub(crate) fn cats_sync(&mut self, cx: &mut Context<Self>) {
        let Some(session) = self.data().map(|data| data.session.clone()) else { return };
        let Some(state) = self.category_settings.as_mut() else { return };
        if state.perms.syncing {
            return;
        }
        let (guild, category) = (state.guild_id.clone(), state.category_id.clone());
        let instance = state.name.entity_id();
        state.perms.syncing = true;
        cx.notify();
        let task = cx.background_spawn(async move {
            let api = crate::app_api::AppApi::for_session(session, 0)?;
            crate::rest::channels::sync_category_permissions(&api, &guild, &category)
        });
        cx.spawn(async move |this, cx| {
            let result = task.await;
            this.update(cx, |this, cx| {
                if let Some(state) = this.category_settings.as_mut().filter(|s| s.name.entity_id() == instance) {
                    state.perms.syncing = false;
                    if let Err(error) = result {
                        this.toast(crate::auth::ToastKind::Error, &error.message, "", cx);
                    }
                    cx.notify();
                }
            })
            .ok();
        })
        .detach();
    }

    pub(crate) fn cats_remove_permission(&mut self, permission_id: String, cx: &mut Context<Self>) {
        self.permission_remove(crate::settings_permissions::Scope::Category, permission_id, cx);
    }

    pub(crate) fn cats_open_picker(&mut self, cx: &mut Context<Self>) {
        self.permission_open_picker(crate::settings_permissions::Scope::Category, cx);
    }

    pub(crate) fn cats_assign(&mut self, cx: &mut Context<Self>) {
        self.permission_assign(crate::settings_permissions::Scope::Category, cx);
    }

    fn cats_delete_category(&mut self, cx: &mut Context<Self>) {
        let Some(session) = self.data().map(|data| data.session.clone()) else { return };
        let Some(state) = self.category_settings.as_ref() else { return };
        let (guild, category) = (state.guild_id.clone(), state.category_id.clone());
        let task = cx.background_spawn(async move {
            let api = crate::app_api::AppApi::for_session(session, 0)?;
            crate::rest::channels::delete_category(&api, &guild, &category)
        });
        cx.spawn(async move |this, cx| {
            let result = task.await;
            this.update(cx, |this, cx| {
                if result.is_ok() {
                    this.close_category_settings(cx);
                } else if let Some(state) = this.category_settings.as_mut() {
                    state.confirm_delete = false;
                    cx.notify();
                }
            })
            .ok();
        })
        .detach();
    }
}

fn apply_category_general(state: &mut CategorySettingsState, data: &Category, cx: &mut Context<HomeView>) {
    let name = crate::server_settings::decode_entities(&data.name);
    state.name.update(cx, |i, cx| i.set_text(&name, cx));
    state.base_name = name.clone();
    state.category_name = name;
    state.general_loaded = true;
    let is_private = data.is_private.unwrap_or(false);
    state.perms.is_private = is_private;
    state.perms.base_is_private = is_private;
}


// ---------------------------------------------------------------------------
// Rendering.
// ---------------------------------------------------------------------------

impl HomeView {
    fn cats_confirm_dialog(&mut self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let state = self.category_settings.as_ref()?;
        if !state.confirm_delete {
            return None;
        }
        let name = state.category_name.clone();
        Some(cs_confirm(
            &crate::i18n::tr("serverSettings.categorySettings.deleteCategory"),
            &name,
            &crate::i18n::tr("serverSettings.categorySettings.deleteCategoryConfirmDesc"),
            cx.listener(|this, _, _, cx| this.cats_delete_category(cx)),
            cx.listener(|this, _, _, cx| {
                if let Some(state) = this.category_settings.as_mut() {
                    state.confirm_delete = false;
                    cx.notify();
                }
            }),
            cx,
        ))
    }
}
