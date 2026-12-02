//! What each category settings tab adds to the common panel: unsaved edits, saving, how it saves and reverts, and its body.
//! The panel glue (`layout.rs`) never names a tab; a new tab is registered here.
use super::*;

impl CategorySettingsState {
    pub(super) fn active_dirty(&self, cx: &Context<HomeView>) -> bool {
        match self.active {
            "general" => self.general_dirty(cx),
            "permissions" => self.perms_dirty(),
            _ => false,
        }
    }

    pub(super) fn active_saving(&self) -> bool {
        match self.active {
            "permissions" => self.perms.saving || self.perms.assigning || self.perms.syncing,
            _ => self.saving,
        }
    }
}

impl HomeView {
    pub(super) fn cats_save(&mut self, cx: &mut Context<Self>) {
        match self.category_settings.as_ref().map(|s| s.active) {
            Some("general") => self.cats_save_general(cx),
            Some("permissions") => self.cats_save_permissions(cx),
            _ => {}
        }
    }

    pub(super) fn cats_reset(&mut self, cx: &mut Context<Self>) {
        if self.category_settings.as_ref().is_some_and(|s| s.active_saving()) { return; }
        let Some(state) = self.category_settings.as_mut() else { return };
        match state.active {
            "general" => {
                let base = state.base_name.clone();
                state.name.update(cx, |i, cx| i.set_text(&base, cx));
            }
            "permissions" => {
                state.perms.is_private = state.perms.base_is_private;
                for target in &mut state.perms.targets {
                    target.allow = target.base_allow;
                    target.deny = target.base_deny;
                }
            }
            _ => {}
        }
        cx.notify();
    }

    /// The body of the tab (the shared panel supplies the title row, scrolling and the save bar).
    pub(super) fn cats_tab_body(&mut self, active: &'static str, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        match active {
            "general" => self.cats_general(cx),
            "permissions" => self.permission_settings(crate::settings_permissions::Scope::Category, window, cx),

            _ => div().into_any_element(),
        }
    }
}
