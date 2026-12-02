//! The editor's preview of the member journey (`member_journey.rs`): it runs on the draft; nothing is submitted and no role
//! is granted.
use super::*;
use crate::member_journey::{Journey, JourneyView};

impl HomeView {
    pub(crate) fn ss_orientation_open_preview(&mut self, cx: &mut Context<Self>) {
        if let Some(o) = self.server_settings.as_mut().and_then(|s| s.orientation.as_mut()) {
            o.preview = true;
            o.preview_state = Journey::default();
            cx.notify();
        }
    }

    /// "Try it as a new member": the settings close and the published flow opens over the server, with a bar back.
    pub(crate) fn ss_orientation_try_as_member(&mut self, cx: &mut Context<Self>) {
        let Some(s) = self.server_settings.as_ref() else { return };
        let guild = s.guild_id.clone();
        let Some(o) = s.orientation.as_ref() else { return };
        let Ok(config) = serde_json::from_str::<crate::rest::onboarding::OnboardingConfig>(&o.published) else { return };
        if !config.enabled {
            return;
        }
        let mut j = Journey::default();
        j.answers = config.prompts.iter().map(|p| (p.id.clone(), Vec::new())).collect();
        let author = o.authors.iter().find(|a| a.0 == config.guide.welcome_author_id).map(|a| (a.1.clone(), None));
        self.close_server_settings(cx);
        self.member_journey = Some(crate::member_journey::MemberJourney {
            load: crate::member_journey::Load::Ready,
            guild,
            revision: 0,
            version: 0,
            config,
            j,
            saving: false,
            author,
            dismissible: true,
        });
        cx.notify();
    }

    pub(crate) fn ss_orientation_journey_state(&mut self) -> Option<&mut Journey> {
        self.server_settings.as_mut()?.orientation.as_mut().filter(|o| o.preview).map(|o| &mut o.preview_state)
    }

    /// The next screen; after the last one the guide dialog (when the guide is on), else the preview ends.
    pub(crate) fn ss_orientation_journey_finish(&mut self, last_step: usize, cx: &mut Context<Self>) {
        if let Some(o) = self.server_settings.as_mut().and_then(|s| s.orientation.as_mut()).filter(|o| o.preview) {
            if o.preview_state.step < last_step {
                o.preview_state.step += 1;
            } else if o.config.guide.enabled {
                o.preview_state.guide = true;
                o.preview_state.tab = 2;
            } else {
                o.preview = false;
            }
            cx.notify();
        }
    }

    pub(crate) fn ss_orientation_journey_view(&self) -> Option<JourneyView> {
        let state = self.server_settings.as_ref()?;
        let o = state.orientation.as_ref().filter(|o| o.preview)?;
        Some(JourneyView {
            preview: true,
            name: state.guild_name.clone(),
            icon_url: self
                .data()
                .and_then(|d| d.guilds.iter().find(|g| g.id == state.guild_id).and_then(|g| g.avatar_url.clone()))
                .filter(|u| !u.is_empty()),
            config: o.config.clone(),
            j: o.preview_state.clone(),
            roles: o.roles.iter().map(|r| (r.id.clone(), r.name.clone(), r.color)).collect(),
            channels: self.ss_orientation_channels(),
            authors: o.authors.clone(),
            me_name: self.data().map(|d| d.me.display_name.clone().unwrap_or_else(|| d.me.username.clone())).unwrap_or_default(),
            load: crate::member_journey::Load::Ready,
        })
    }

    /// The overlay of the settings panel.
    pub(crate) fn ss_orientation_preview(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        self.server_settings.as_ref()?.orientation.as_ref().filter(|o| o.preview)?;
        self.journey_layer(false, window, cx)
    }
}
