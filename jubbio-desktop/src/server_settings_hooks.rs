//! What each server-settings tab adds to the common panel: whether it has unsaved edits, whether it is saving, how it
//! saves and reverts, and what its body is. The panel code (`server_settings.rs`) never names a tab; a new tab is
//! registered here. Tabs without their own form share the General tab's state (name, description, switches).
use crate::home::HomeView;
use gpui::{div, prelude::*, AnyElement, Context, Window};

impl HomeView {
    /// Unsaved edits of the tab.
    pub(crate) fn ss_tab_dirty(&self, tab: &str, cx: &Context<Self>) -> bool {
        if self.ss_owner_dirty(tab) { return true; }
        match tab {
            "roles" => self.ss_roles_dirty(cx),
            "orientation" => self.ss_orientation_dirty(),
            "template" => self.ss_template_dirty(cx),
            "community" => self.ss_community_dirty(),
            "creator-stream" => self.ss_creator_dirty(cx),
            "onboarding" => self.ss_onboarding_dirty(),
            _ => self.server_settings.as_ref().is_some_and(|state| state.dirty(cx)),
        }
    }

    /// A save of the tab is running.
    pub(crate) fn ss_tab_saving(&self, tab: &str) -> bool {
        if self.ss_owner_saving(tab) { return true; }
        match tab {
            "roles" => self.ss_roles_saving(),
            "orientation" => self.ss_orientation_saving(),
            "template" => self.ss_template_saving(),
            "community" => self.ss_community_saving(),
            "creator-stream" => self.ss_creator_saving(),
            "onboarding" => self.ss_onboarding_saving(),
            _ => self.server_settings.as_ref().is_some_and(|state| state.saving),
        }
    }

    pub(crate) fn ss_tab_save(&mut self, tab: &str, cx: &mut Context<Self>) {
        // The admission policy must succeed before the community changes
        // from the same Save click can be applied.
        let wait_for_policy = tab == "community" && self.ss_owner_dirty(tab);
        self.ss_owner_save(tab, cx);
        if wait_for_policy {
            return;
        }
        match tab {
            "roles" => self.ss_roles_save(cx),
            "orientation" => self.ss_orientation_save(false, cx),
            "template" => self.ss_template_save(cx),
            "community" => {
                if let Some(submission) = self.ss_community_submission() {
                    self.ss_community_save(submission, cx);
                }
            }
            "creator-stream" => self.ss_creator_save(cx),
            "onboarding" => self.ss_onboarding_save(cx),
            _ => self.save_server_settings(cx),
        }
    }

    pub(crate) fn ss_tab_revert(&mut self, tab: &str, cx: &mut Context<Self>) {
        self.ss_owner_reset(tab, cx);
        match tab {
            "roles" => self.ss_roles_reset(cx),
            "orientation" => self.ss_orientation_reset(cx),
            "template" => self.ss_template_reset(cx),
            "community" => self.ss_community_reset(cx),
            "creator-stream" => self.ss_creator_reset(cx),
            "onboarding" => self.ss_onboarding_reset(cx),
            _ => self.reset_server_settings(cx),
        }
    }

    /// The body of the tab (the shared panel supplies the title row, scrolling and the save bar).
    pub(crate) fn ss_tab_body(&mut self, tab: &'static str, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        match tab {
            "" => div().into_any_element(),
            "general" => self.ss_general(window, cx),
            "roles" => self.ss_roles(window, cx),
            "members" => self.ss_members(window, cx),
            "bans" => self.ss_bans(cx),
            "audit-log" => self.ss_audit(cx),
            "invites" => self.ss_invites(window, cx),
            "server-tag" => self.ss_server_tag(cx),
            "community" => self.ss_community(window, cx),
            "stickers" => {
                let guild = self.server_settings.as_ref().map(|s| (s.guild_id.clone(), s.instance));
                self.sticker_panel_body(guild, window, cx)
            }
            "soundboard" => self.ss_soundboard(cx),
            "emojis" => self.ss_emojis(window, cx),
            "partnership" => self.ss_partnership(window, cx),
            "template" => self.ss_template(window, cx),
            "theme" => self.ss_theme(window, cx),
            "creator-stream" => self.ss_creator(window, cx),
            "onboarding" => self.ss_onboarding(window, cx),
            "orientation" => self.ss_orientation(window, cx),
            "ownership" => self.ss_ownership(cx),
            other => self.ss_placeholder(other, cx),
        }
    }
}
