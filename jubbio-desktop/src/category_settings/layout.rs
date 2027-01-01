//! Screen-specific actions and content for the shared settings layout.
use super::*;
use crate::ui::setting_panel::{labels, panel_tabs, SettingPanelLayout};
use std::rc::Rc;

impl HomeView {
    pub(crate) fn category_settings_layer(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let state = self.category_settings.as_ref()?;
        let dirty = state.active_dirty(cx);
        let saving = state.active_saving();
        let invalid = state.active == "general"
            && crate::settings_permissions::name_error(state.name.read(cx).text(), true).is_some();
        let (active, title, id) = (state.active, state.category_name.clone(), state.category_id.clone());
        let tabs = panel_tabs(state.tabs());
        let (content_scroll, nav_scroll) = (state.content_scroll.clone(), state.nav_scroll.clone());
        let title_icon = icon(
            "icons/solar-folder-bold-duotone.svg",
            20.0,
            Theme::accent_primary_text(),
        );
        let frame = self.category_settings.as_mut()?.motion.frame(dirty);
        let content = self.cats_tab_body(active, window, cx);
        let danger = self.cats_delete_button(cx);
        let mut panel = SettingPanelLayout::new(labels())
            .rtl(crate::i18n::rtl())
            .title(title)
            .title_icon(title_icon)
            .entity_id(id)
            .tabs(tabs)
            .active(active)
            .content(content)
            .scroll_handles(&content_scroll, &nav_scroll)
            .dirty(dirty)
            .saving(saving)
            .invalid(invalid)
            .motion(frame, window)
            .danger(crate::i18n::tr("settings.dangerZone"), danger)
            .on_select(Rc::new(|id, this, _, cx| this.cats_select_tab(id, cx)))
            .on_close(Rc::new(|this, _, cx| this.cats_try_close(cx)))
            .on_escape(Rc::new(|this, _, cx| {
                this.cats_settings_escape(cx);
            }))
            .on_copy(Rc::new(|this, _, cx| {
                let Some(state) = this.category_settings.as_mut() else {
                    return;
                };
                let id = state.category_id.clone();
                state.motion.copied();
                cx.write_to_clipboard(gpui::ClipboardItem::new_string(id.clone()));
                let message = crate::i18n::format(
                    "settings.idCopied",
                    &[("type", crate::i18n::tr("settings.entityCategory"))],
                );
                this.toast(crate::auth::ToastKind::Success, &message, &id, cx);
                cx.notify();
            }))
            .on_save(Rc::new(|this, _, cx| this.cats_save(cx)))
            .on_revert(Rc::new(|this, _, cx| this.cats_reset(cx)));
        if let Some(picker) = self.permission_picker(crate::settings_permissions::Scope::Category, cx) {
            let state = self.category_settings.as_mut().unwrap();
            let frozen = state.perms.picker_background.get_or_insert_with(|| jubbio_ui::Frozen::new(cx)).clone();
            panel = panel.overlay(picker).freeze_content(frozen);
        } else if let Some(state) = self.category_settings.as_mut() {
            state.perms.picker_background = None;
        }
        if let Some(confirm) = self.cats_confirm_dialog(cx) {
            panel = panel.overlay(confirm);
        }
        Some(panel.render(cx))
    }

    pub(super) fn cats_block_navigation(&mut self, cx: &mut Context<Self>) -> bool {
        let Some(state) = self.category_settings.as_ref() else {
            return false;
        };
        if state.active_saving() {
            return true;
        }
        if !state.active_dirty(cx) {
            return false;
        }
        self.category_settings.as_mut().unwrap().motion.warn();
        self.toast(
            crate::auth::ToastKind::Warning,
            &crate::i18n::tr("settings.unsavedWarning"),
            "",
            cx,
        );
        cx.notify();
        true
    }

    fn cats_try_close(&mut self, cx: &mut Context<Self>) {
        if !self.cats_block_navigation(cx) {
            self.close_category_settings(cx);
        }
    }

    pub(crate) fn cats_settings_escape(&mut self, cx: &mut Context<Self>) -> bool {
        let Some(state) = self.category_settings.as_mut() else {
            return false;
        };
        if state.perms.picker_open {
            if state.perms.assigning {
                return true;
            }
            state.perms.picker_open = false;
        } else if state.confirm_delete {
            state.confirm_delete = false;
        } else {
            self.cats_try_close(cx);
            return true;
        }
        cx.notify();
        true
    }

    fn cats_delete_button(&self, cx: &mut Context<Self>) -> AnyElement {
        jubbio_ui::DangerButton::new("cats-delete", crate::i18n::tr("serverSettings.categorySettings.deleteCategory"))
            .icon("icons/solar-trash-bin-trash-bold-duotone.svg")
            .on_click(cx.listener(|this, _, _, cx| {
                if let Some(state) = this.category_settings.as_mut() {
                    state.confirm_delete = true;
                    cx.notify();
                }
            }))
            .into_any_element()
    }
}
