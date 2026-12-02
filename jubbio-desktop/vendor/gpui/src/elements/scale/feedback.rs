//! One pointer press belongs to the deepest actionable element, never its clickable ancestors.
#[derive(Default)]
pub(crate) struct PressFeedback {
    pub enabled: bool,
    owner: Option<usize>,
}

impl PressFeedback {
    pub fn claim(&mut self, owner: usize) -> bool {
        if !self.enabled {
            return false;
        }
        if self.owner.is_none() {
            self.owner = Some(owner);
        }
        self.owns(owner)
    }
    pub fn owns(&self, owner: usize) -> bool {
        self.enabled && self.owner == Some(owner)
    }
    pub fn release(&mut self) {
        self.owner = None;
    }
}

pub(crate) fn press_candidate(explicit: Option<bool>, click: bool, pointer: bool, scroll: bool) -> bool {
    explicit.unwrap_or(click && pointer && !scroll)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn nested_buttons_only_scale_the_innermost_target() {
        let mut feedback = PressFeedback {
            enabled: true,
            ..Default::default()
        };
        assert!(feedback.claim(20));
        assert!(!feedback.claim(10));
        feedback.release();
        assert!(!feedback.owns(20));
        assert!(feedback.claim(10));
    }
    #[test]
    fn disabled_feedback_cannot_claim_a_press() {
        let mut feedback = PressFeedback::default();
        assert!(!feedback.claim(10));
        assert!(!feedback.owns(10));
    }
    #[test]
    fn input_and_scroll_containers_are_not_automatic_buttons() {
        assert!(press_candidate(None, true, true, false));
        assert!(!press_candidate(None, true, false, false));
        assert!(!press_candidate(None, false, true, false));
        assert!(!press_candidate(None, true, true, true));
        assert!(!press_candidate(Some(false), true, true, false));
        assert!(press_candidate(Some(true), true, false, false));
    }
}
