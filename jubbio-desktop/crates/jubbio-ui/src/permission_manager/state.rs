//! Shared tri-state bit arithmetic. No permission outside `bit` may be changed.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum PermissionState {
    Deny,
    Neutral,
    Allow,
}

impl PermissionState {
    pub fn from_masks(allow: u64, deny: u64, bit: u64) -> Self {
        if allow & bit != 0 {
            Self::Allow
        } else if deny & bit != 0 {
            Self::Deny
        } else {
            Self::Neutral
        }
    }
    pub fn write(self, allow: &mut u64, deny: &mut u64, bit: u64) {
        *allow &= !bit;
        *deny &= !bit;
        match self {
            Self::Allow => *allow |= bit,
            Self::Deny => *deny |= bit,
            Self::Neutral => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::PermissionState::*;
    #[test]
    fn edits_preserve_high_and_unrelated_flags() {
        let high = 1_u64 << 50;
        let other = 1_u64 << 43;
        let (mut allow, mut deny) = (other, high | 1024);
        Allow.write(&mut allow, &mut deny, high);
        assert_eq!((allow, deny), (other | high, 1024));
        Deny.write(&mut allow, &mut deny, high);
        assert_eq!((allow, deny), (other, high | 1024));
        Neutral.write(&mut allow, &mut deny, high);
        assert_eq!((allow, deny), (other, 1024));
    }
    #[test]
    fn clicking_selected_state_is_idempotent() {
        let (mut allow, mut deny) = (0, 0);
        Allow.write(&mut allow, &mut deny, 2048);
        Allow.write(&mut allow, &mut deny, 2048);
        assert_eq!(super::PermissionState::from_masks(allow, deny, 2048), Allow);
        Deny.write(&mut allow, &mut deny, 2048);
        Deny.write(&mut allow, &mut deny, 2048);
        assert_eq!(super::PermissionState::from_masks(allow, deny, 2048), Deny);
    }
    #[test]
    fn parsing_matches_react_allow_precedence() {
        assert_eq!(super::PermissionState::from_masks(1024, 1024, 1024), Allow);
        assert_eq!(super::PermissionState::from_masks(0, 1024, 1024), Deny);
        assert_eq!(super::PermissionState::from_masks(0, 0, 1024), Neutral);
    }
}
