//! Shared action icons match the web client.

pub(crate) const COPY: &str = "icons/solar-copy-bold-duotone.svg";
pub(crate) const BOOKMARK: &str = "icons/solar-bookmark-bold-duotone.svg";
pub(crate) const EMOJI: &str = "icons/solar-emoji-funny-circle-bold.svg";
pub(crate) const CHECKLIST: &str = "icons/solar-checklist-minimalistic-bold-duotone.svg";
pub(crate) const DISCUSSION: &str = "icons/solar-dialog-2-bold.svg";
pub(crate) const SECURITY_WARNING: &str = "icons/solar-shield-warning-bold.svg";
pub(crate) const WHATS_NEW: &str = "icons/solar-stars-bold-duotone.svg";
pub(crate) const SELECT_MESSAGE: &str = "icons/solar-check-square-bold-duotone.svg";
pub(crate) const PIN: &str = "icons/solar-pin-bold-duotone.svg";
pub(crate) const DURATION: &str = "icons/solar-clock-circle-bold-duotone.svg";
pub(crate) const READ: &str = "icons/lucide-check-check.svg";
pub(crate) const MENTION: &str = "icons/solar-mention-circle-bold.svg";
pub(crate) const CHECK: &str = "icons/solar-check-bold-duotone.svg";
pub(crate) const CONFIRMED: &str = "icons/solar-check-circle-bold-duotone.svg";
pub(crate) const EVENT: &str = "icons/solar-calendar-date-bold-duotone.svg";
pub(crate) const REMINDER: &str = "icons/solar-bell-bold-duotone.svg";
pub(crate) const REMINDER_OFF: &str = "icons/solar-bell-off-bold-duotone.svg";
pub(crate) const EDIT: &str = "icons/solar-pen-bold-duotone.svg";
pub(crate) const REMOVE: &str = "icons/solar-trash-bin-trash-bold-duotone.svg";
pub(crate) const MEMBERS: &str = "icons/solar-users-group-rounded-bold-duotone.svg";
pub(crate) const SETTINGS: &str = "icons/solar-settings-bold-duotone.svg";
pub(crate) const HELP: &str = "icons/solar-question-circle-bold-duotone.svg";
pub(crate) const PREVIEW: &str = "icons/solar-eye-bold-duotone.svg";
pub(crate) const HIDDEN: &str = "icons/solar-eye-closed-bold-duotone.svg";
pub(crate) const TROPHY: &str = "icons/solar-cup-bold-duotone.svg";
pub(crate) const STOP: &str = "icons/solar-stop-bold-duotone.svg";
pub(crate) const END_POLL: &str = "icons/solar-flag-checkered-bold.svg";
pub(crate) const POLL: &str = "icons/solar-chart-square-bold-duotone.svg";
pub(crate) const KEY: &str = "icons/solar-key-bold.svg";
pub(crate) const LOCK_PASSWORD: &str = "icons/solar-lock-password-bold.svg";
pub(crate) const LOCK: &str = "icons/solar-lock-bold.svg";

/// A selected option is distinguishable even without color.
pub(crate) fn choice(selected: bool) -> &'static str {
    if selected {
        CONFIRMED
    } else {
        "icons/solar-circle-linear.svg"
    }
}

pub(crate) fn choice_mark(selected: bool) -> gpui::Svg {
    let ink = if selected {
        crate::theme::Theme::accent_primary_text()
    } else {
        crate::theme::Theme::text_secondary()
    };
    super::icon(choice(selected), 15., ink)
}
