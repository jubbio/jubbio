//! Changes to this device's call layout are kept apart from account audio preferences.
//! Only commit the switches that were touched. The in-call menu may also update the layout.
use crate::voice::panel::ViewPrefs;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum Section {
    #[default]
    Audio,
    Video,
    Shortcuts,
    Sounds,
}

impl Section {
    pub(super) const ALL: [(Self, &'static str, &'static str); 4] = [
        (Self::Audio, "server.voiceSettings", "icons/solar-microphone-bold-duotone.svg"),
        (Self::Video, "voice.videoSettings", "icons/solar-videocamera-record-bold-duotone.svg"),
        (Self::Shortcuts, "voice.shortcuts", "icons/solar-keyboard-bold-duotone.svg"),
        (Self::Sounds, "soundboard.title", "icons/solar-soundwave-bold-duotone.svg"),
    ];

    pub(super) fn id(self) -> &'static str {
        match self {
            Self::Audio => "voice-tab-audio",
            Self::Video => "voice-tab-video",
            Self::Shortcuts => "voice-tab-shortcuts",
            Self::Sounds => "voice-tab-soundboard",
        }
    }

    pub(super) fn columns(width: f32) -> u16 {
        if width >= 544.0 { 4 } else if width >= 264.0 { 2 } else { 1 }
    }
}

#[derive(Clone, Copy)]
pub(super) enum Switch {
    Camera,
    Mirror,
    HidePreview,
    NoVideo,
    Speakers,
}

impl Switch {
    pub(super) fn label(self) -> &'static str {
        match self {
            Self::Camera => "voice.showOwnCamera",
            Self::Mirror => "voice.mirrorCamera",
            Self::HidePreview => "voice.hideStreamPreview",
            Self::NoVideo => "voice.showNoVideo",
            Self::Speakers => "voice.prioritizeSpeakers",
        }
    }

    fn current(self, view: &ViewPrefs) -> bool {
        match self {
            Self::Camera => view.show_own_camera,
            Self::Mirror => view.mirror_camera,
            Self::HidePreview => view.hide_screen_preview,
            Self::NoVideo => view.show_without_video,
            Self::Speakers => view.prioritize_speakers,
        }
    }
}

#[derive(Clone, Copy, Default, Debug, PartialEq, Eq)]
pub(super) struct Changes([Option<bool>; 5]);

impl Changes {
    pub(super) fn pending(self) -> bool {
        self.0.iter().any(Option::is_some)
    }

    pub(super) fn value(self, key: Switch, view: &ViewPrefs) -> bool {
        self.0[key as usize].unwrap_or_else(|| key.current(view))
    }

    pub(super) fn toggle(&mut self, key: Switch, view: &ViewPrefs) {
        let next = !self.value(key, view);
        self.0[key as usize] = (key.current(view) != next).then_some(next);
    }

    /// Screen preview has its own engine command. Let the caller send it once.
    pub(super) fn merge(self, view: &mut ViewPrefs) -> bool {
        view.show_own_camera = self.value(Switch::Camera, view);
        view.mirror_camera = self.value(Switch::Mirror, view);
        view.show_without_video = self.value(Switch::NoVideo, view);
        view.prioritize_speakers = self.value(Switch::Speakers, view);
        self.value(Switch::HidePreview, view) != view.hide_screen_preview
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn room() -> ViewPrefs {
        ViewPrefs {
            show_own_camera: true, show_without_video: true, prioritize_speakers: false,
            hide_screen_preview: false, participant_sounds: true, mirror_camera: true,
        }
    }

    #[test]
    fn tab_layout_adapts_at_the_same_breakpoint_as_voice_settings() {
        for (width, expected) in [(200., 1), (300., 2), (543., 2), (544., 4), (848., 4)] {
            assert_eq!(Section::columns(width), expected);
        }
        let mut ids: Vec<_> = Section::ALL.into_iter().map(|(section, ..)| section.id()).collect();
        ids.sort();
        ids.dedup();
        assert_eq!(ids.len(), 4);
    }

    #[test]
    fn toggling_twice_removes_each_pending_edit_without_mutating_the_call() {
        let live = room();
        let mut draft = Changes::default();
        for key in [Switch::Camera, Switch::Mirror, Switch::HidePreview, Switch::NoVideo, Switch::Speakers] {
            assert!(!key.label().is_empty());
            draft.toggle(key, &live);
            assert!(draft.pending());
            assert_ne!(draft.value(key, &live), key.current(&live));
            draft.toggle(key, &live);
            assert!(!draft.pending());
        }
    }

    #[test]
    fn audio_menu_changes_survive_settings_save_and_preview_is_only_toggled_once() {
        let mut live = room();
        let mut draft = Changes::default();
        draft.toggle(Switch::HidePreview, &live);
        draft.toggle(Switch::Mirror, &live);
        draft.toggle(Switch::NoVideo, &live);
        live.show_own_camera = false;
        live.prioritize_speakers = true;
        live.participant_sounds = false;
        assert!(draft.merge(&mut live));
        assert!(!live.hide_screen_preview);
        live.hide_screen_preview = true;
        assert!(!draft.merge(&mut live));
        assert!(!live.show_own_camera && !live.mirror_camera && !live.show_without_video);
        assert!(live.prioritize_speakers && !live.participant_sounds);
    }
}
