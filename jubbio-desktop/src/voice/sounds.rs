//! React voice sound transitions, independent of rendering and audio hardware.
use super::engine::Phase;
use std::collections::BTreeSet;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Effect { Join, Leave, MicOn, MicOff, DeafenOn, DeafenOff, CameraOn, CameraOff, ShareOn, ShareOff }
impl Effect {
    pub fn asset(self) -> &'static str {
        match self {
            Self::Join => "sounds/join.wav", Self::Leave => "sounds/leave.wav",
            Self::MicOn => "sounds/mic_on.wav", Self::MicOff => "sounds/mic_off.wav",
            Self::DeafenOn => "sounds/deafen_on.wav", Self::DeafenOff => "sounds/deafen_off.wav",
            Self::CameraOn => "sounds/cam_on.wav", Self::CameraOff => "sounds/cam_off.wav",
            Self::ShareOn => "sounds/share_on.wav", Self::ShareOff => "sounds/share_off.wav",
        }
    }
}

/// Failed capture must not sound like a successful microphone unmute.
pub fn microphone_effect(pending: &mut Option<bool>, phase: Phase, muted: bool, failed: bool) -> Option<Effect> {
    if failed || phase == Phase::Closed { *pending = None; return None; }
    let enabled = (*pending)?;
    if phase != Phase::Connected || muted == enabled { return None; }
    *pending = None;
    Some(if enabled { Effect::MicOn } else { Effect::MicOff })
}

#[derive(Default)]
pub struct RoomSounds {
    joined: bool,
    connected: bool,
    members: BTreeSet<String>,
    media: BTreeSet<(String, bool)>,
}
impl RoomSounds {
    pub fn observe(&mut self, phase: Phase, members: BTreeSet<String>, media: BTreeSet<(String, bool)>, participant_sounds: bool) -> Vec<Effect> {
        if phase == Phase::Closed { return self.leave().into_iter().collect(); }
        if phase != Phase::Connected { self.connected = false; return Vec::new(); }
        let mut effects = Vec::new();
        if !self.joined { self.joined = true; effects.push(Effect::Join); }
        else if self.connected {
            if participant_sounds {
                effects.extend(members.difference(&self.members).map(|_| Effect::Join));
                effects.extend(self.members.difference(&members).map(|_| Effect::Leave));
            }
            for (id, screen) in media.difference(&self.media) {
                effects.push(if *screen { Effect::ShareOn } else { Effect::CameraOn });
                let _ = id;
            }
            for (id, screen) in self.media.difference(&media) {
                // A departing participant must only emit their leave sound.
                if members.contains(id) { effects.push(if *screen { Effect::ShareOff } else { Effect::CameraOff }); }
            }
        }
        self.connected = true; self.members = members; self.media = media;
        effects
    }
    pub fn reconnecting(&mut self) { self.connected = false; }
    pub fn leave(&mut self) -> Option<Effect> {
        let played = self.joined;
        *self = Self::default();
        played.then_some(Effect::Leave)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn ids(values: &[&str]) -> BTreeSet<String> { values.iter().map(|v| v.to_string()).collect() }
    #[test]
    fn failed_or_unacknowledged_unmute_does_not_play_a_success_effect() {
        let mut pending = Some(true);
        assert_eq!(microphone_effect(&mut pending, Phase::Connected, true, false), None);
        assert_eq!(microphone_effect(&mut pending, Phase::Connected, false, true), None);
        assert_eq!(pending, None);
        pending = Some(true);
        assert_eq!(microphone_effect(&mut pending, Phase::Connected, false, false), Some(Effect::MicOn));
        assert_eq!(microphone_effect(&mut pending, Phase::Connected, false, false), None);
    }
    #[test]
    fn initial_population_and_reconnect_do_not_replay_member_or_media_sounds() {
        let mut sounds = RoomSounds::default();
        let media = BTreeSet::from([("a".into(), true)]);
        assert_eq!(sounds.observe(Phase::Connected, ids(&["a"]), media.clone(), true), vec![Effect::Join]);
        assert!(sounds.observe(Phase::Reconnecting, ids(&[]), BTreeSet::new(), true).is_empty());
        assert!(sounds.observe(Phase::Connected, ids(&["a", "b"]), media, true).is_empty());
        assert_eq!(sounds.leave(), Some(Effect::Leave));
        assert_eq!(sounds.leave(), None);
    }
    #[test]
    fn transitions_and_disabled_sounds_still_update_membership() {
        let mut sounds = RoomSounds::default();
        sounds.observe(Phase::Connected, ids(&["a"]), BTreeSet::new(), true);
        assert_eq!(sounds.observe(Phase::Connected, ids(&["a", "b"]), BTreeSet::new(), true), vec![Effect::Join]);
        assert!(sounds.observe(Phase::Connected, ids(&["a"]), BTreeSet::new(), false).is_empty());
        assert!(sounds.observe(Phase::Connected, ids(&["a"]), BTreeSet::new(), true).is_empty());
        assert_eq!(sounds.observe(Phase::Connected, ids(&["a"]), BTreeSet::from([("a".into(), false)]), true), vec![Effect::CameraOn]);
        assert_eq!(sounds.observe(Phase::Connected, ids(&["a"]), BTreeSet::new(), true), vec![Effect::CameraOff]);
        assert_eq!(sounds.observe(Phase::Closed, ids(&[]), BTreeSet::new(), true), vec![Effect::Leave]);
        assert!(sounds.observe(Phase::Closed, ids(&[]), BTreeSet::new(), true).is_empty());
    }
}
