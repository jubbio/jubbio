//! Same breakpoints and minimum usable editor widths as ChatSidePanel.
pub(super) const DEFAULT_WIDTH: f32 = 480.;
pub(super) const MIN_WIDTH: f32 = 380.;

pub(super) fn split_width(available: f32, preferred: f32) -> Option<f32> {
    if !available.is_finite() || available < 800. {
        return None;
    }
    Some(preferred.clamp(MIN_WIDTH, available - MIN_WIDTH))
}

pub(super) fn valid_title(raw: &str) -> Option<&str> {
    let name = raw.trim();
    (!name.is_empty() && name.chars().count() <= 100 && !name.chars().any(char::is_control)).then_some(name)
}

pub(super) fn valid_id(value: &str) -> bool {
    !value.starts_with('0') && value.bytes().all(|b| b.is_ascii_digit()) && value.parse::<i64>().is_ok_and(|id| id > 0)
}

#[derive(Default, Debug)]
pub(super) struct Hover {
    inside: bool,
    pub(super) preview: bool,
}

impl Hover {
    /// A state change while the pointer stays in the button is not a new entry.
    pub(super) fn move_pointer(&mut self, inside: bool, joined: bool) -> bool {
        let was = self.preview;
        if self.inside != inside {
            self.inside = inside;
            self.preview = inside && joined;
        }
        was != self.preview
    }
    pub(super) fn membership_changed(&mut self) {
        self.preview = false;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_join_never_previews_leave_until_a_fresh_pointer_entry() {
        let mut button = Hover::default();
        assert!(!button.move_pointer(true, false));
        button.membership_changed();
        assert!(!button.move_pointer(true, true));
        assert!(!button.preview);
        assert!(!button.move_pointer(false, true));
        assert!(button.move_pointer(true, true));
        assert!(button.preview);
        button.membership_changed();
        assert!(!button.preview);
        assert!(!button.move_pointer(true, false));
    }
    #[test]
    fn preserves_room_for_both_composers_and_folds_narrow_windows() {
        for width in [0., 320., 799., f32::NAN] {
            assert_eq!(split_width(width, DEFAULT_WIDTH), None);
        }
        assert_eq!(split_width(800., DEFAULT_WIDTH), Some(420.));
        assert_eq!(split_width(1100., 120.), Some(380.));
        assert_eq!(split_width(1100., 1300.), Some(720.));
        assert_eq!(split_width(1100., DEFAULT_WIDTH), Some(480.));
    }
    #[test]
    fn thread_links_and_titles_use_real_source_ids_and_printable_names() {
        assert!(valid_id("544165459991"));
        for bad in [
            "",
            "0",
            "-1",
            "+1",
            "01",
            "1/2",
            " 5",
            "pending-123",
            "9223372036854775808",
            "18446744073709551616",
        ] {
            assert!(!valid_id(bad), "{bad}");
        }
        assert_eq!(valid_title("  haftalık notlar "), Some("haftalık notlar"));
        assert_eq!(valid_title(" \t"), None);
        assert_eq!(valid_title("çok\nsatır"), None);
        assert!(valid_title(&"ğ".repeat(100)).is_some());
        assert!(valid_title(&"ğ".repeat(101)).is_none());
    }
}
