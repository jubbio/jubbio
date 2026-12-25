//! LiveKit owns the stage and its membership. REST actions never grant media locally.
use serde::Deserialize;
use std::collections::BTreeMap;

#[derive(Clone, Default, Deserialize, Debug, PartialEq, Eq)]
#[serde(default)]
pub(super) struct Member {
    pub stage: bool,
    pub stage_speaker: bool,
    pub stage_moderator: bool,
    pub stage_invited: bool,
    pub stage_can_request: bool,
    pub hand_raised_at: Option<String>,
}

impl Member {
    pub fn read(text: &str) -> Self {
        serde_json::from_str(text).unwrap_or_default()
    }

    pub fn speaker(&self) -> bool {
        self.stage && self.stage_speaker
    }
}

#[derive(Clone, Default, Deserialize, Debug, PartialEq, Eq)]
pub(super) struct Instance {
    pub topic: String,
    #[serde(default)]
    pub started_at: String,
}

#[derive(Clone, Default, Deserialize, Debug, PartialEq, Eq)]
#[serde(default)]
pub(super) struct RoomState {
    pub stage: Option<Instance>,
    #[serde(skip)]
    pub members: BTreeMap<String, Member>,
}

impl RoomState {
    pub fn live(text: &str) -> Option<Instance> {
        serde_json::from_str::<Self>(text).ok()?.stage
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn stage_grants_and_room_metadata() {
        let member =
            Member::read(r#"{"stage":true,"stage_moderator":true,"stage_can_request":true,"hand_raised_at":"12:00"}"#);
        assert!(member.stage_moderator && member.stage_can_request && !member.speaker());
        assert_eq!(member.hand_raised_at.as_deref(), Some("12:00"));
        assert!(!Member::read(r#"{"stage_invited":true,"stage":true}"#).speaker());
        assert!(!Member::read("bad").speaker());
        assert!(Member::read(r#"{"stage":true,"stage_speaker":true}"#).speaker());
        assert_eq!(
            RoomState::live(r#"{"stage":{"topic":"Music","started_at":"now"},"other":1}"#)
                .unwrap()
                .topic,
            "Music"
        );
        assert!(RoomState::live(r#"{"stage":null}"#).is_none());
    }
}
