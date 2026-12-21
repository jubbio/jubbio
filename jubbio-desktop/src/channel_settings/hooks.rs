//! What each channel settings tab adds to the common panel: unsaved edits, saving, how it saves and reverts, and its body.
//! The panel glue (`layout.rs`) never names a tab; a new tab is registered here.
use super::*;

impl ChannelSettingsState {
    pub(super) fn active_dirty(&self, cx: &Context<HomeView>) -> bool {
        match self.active {
            "general" => self.general_dirty(cx),
            "permissions" => self.perms_dirty(),
            "forum" => self.forum_dirty(),
            _ => false,
        }
    }

    pub(super) fn active_saving(&self) -> bool {
        match self.active {
            "permissions" => self.perms.saving || self.perms.assigning || self.perms.syncing,
            "forum" => self.forum.saving,
            _ => self.saving,
        }
    }
}

impl HomeView {
    /// Saves the active tab (React `handleSave`).
    pub(super) fn cs_save(&mut self, cx: &mut Context<Self>) {
        match self.channel_settings.as_ref().map(|s| s.active) {
            Some("general") => self.cs_save_general(cx),
            Some("permissions") => self.cs_save_permissions(cx),
            Some("forum") => self.cs_save_forum(cx),
            _ => {}
        }
    }

    pub(super) fn cs_reset(&mut self, cx: &mut Context<Self>) {
        if self.channel_settings.as_ref().is_some_and(|s| s.active_saving()) { return; }
        let Some(state) = self.channel_settings.as_mut() else { return };
        match state.active {
            "general" => {
                let (n, t) = (state.general.base_name.clone(), state.general.base_topic.clone());
                state.general.nsfw = state.general.base_nsfw;
                state.general.slowmode = state.general.base_slowmode;
                state.general.bitrate = state.general.base_bitrate;
                state.general.user_limit = state.general.base_user_limit;
                state.general.custom_user_limit = ![2, 4, 8, 15, 25].contains(&state.general.user_limit);
                state.general.avatar_upload = None;
                state.general.avatar_preview = None;
                state.general.avatar_removed = false;
                let limit = state.general.user_limit.to_string();
                state.user_limit_input.update(cx, |i, cx| i.set_text(&limit, cx));
                state.name.update(cx, |i, cx| i.set_text(&n, cx));
                state.topic.update(cx, |i, cx| i.set_text(&t, cx));
                if let Some(input) = &state.url {
                    input.update(cx, |i, cx| i.set_text(&state.general.base_url, cx));
                }
            }
            "permissions" => {
                state.perms.is_private = state.perms.base_is_private;
                for target in &mut state.perms.targets {
                    target.allow = target.base_allow;
                    target.deny = target.base_deny;
                }
            }
            "forum" => {
                state.forum.settings = state.forum.base.clone();
                if let Some(base) = state.forum.base.clone() {
                    self.cs_forum_fill_inputs(&base, cx);
                }
            }
            _ => {}
        }
        cx.notify();
    }

    /// The body of the tab (the shared panel supplies the title row, scrolling and the save bar).
    pub(super) fn cs_tab_body(&mut self, active: &'static str, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        match active {
            "general" => self.cs_general(cx),
            "permissions" => self.permission_settings(crate::settings_permissions::Scope::Channel, window, cx),
            "webhooks" => self.cs_webhooks(cx),
            "forum" => self.cs_forum(cx),
            _ => div().into_any_element(),
        }
    }
}
