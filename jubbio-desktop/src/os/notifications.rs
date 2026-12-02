//! Desktop notification settings, system history and click routing.

use std::sync::Mutex;

#[cfg(windows)]
mod windows;
#[cfg(windows)]
pub use self::windows::{register_process_identity, register_shortcut};

pub type Target = (Option<String>, String);
static CLICK: Mutex<Option<Target>> = Mutex::new(None);

pub(crate) fn sound_enabled(settings: &serde_json::Value, presence: i64) -> bool {
    presence != 2
        && settings
            .pointer("/notifications/enableSound")
            .and_then(|value| value.as_bool())
            .unwrap_or(true)
        && !(presence == 4
            && settings
                .pointer("/notifications/muteSoundsWhenInvisible")
                .and_then(|value| value.as_bool())
                .unwrap_or(false))
}

pub(crate) fn message_history(account: i64, id: &str, target: &Target, title: &str, body: &str) {
    #[cfg(windows)]
    if !cfg!(test) && valid_id(id) && valid_id(&target.1) && target.0.as_deref().is_none_or(valid_id) {
        windows::enqueue(
            account,
            format!("message-{id}"),
            title,
            body,
            format!(
                "jubbio://notification/{account}/{}/{}/{id}",
                target.0.as_deref().unwrap_or("0"),
                target.1
            ),
        );
    }
    #[cfg(not(windows))]
    let _ = (account, id, target, title, body);
}

pub(crate) fn friend_history(account: i64, id: &str, title: &str, body: &str) {
    #[cfg(windows)]
    if !cfg!(test) && valid_id(id) {
        windows::enqueue(
            account,
            format!("friend-{id}"),
            title,
            body,
            format!("jubbio://notification-friends/{account}"),
        );
    }
    #[cfg(not(windows))]
    let _ = (account, id, title, body);
}

pub(super) fn valid_id(id: &str) -> bool {
    !id.is_empty() && id.len() <= 20 && id.bytes().all(|byte| byte.is_ascii_digit())
}

/// Open the notification's conversation in the main window.
pub fn request_open(target: Target) {
    *CLICK.lock().unwrap() = Some(target);
}

pub fn take_click() -> Option<Target> {
    CLICK.lock().unwrap().take()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn notification_sound_matches_presence_and_preferences() {
        assert!(sound_enabled(&json!({}), 1));
        assert!(!sound_enabled(&json!({}), 2));
        assert!(sound_enabled(&json!({}), 3));
        assert!(sound_enabled(&json!({}), 4));
        assert!(!sound_enabled(
            &json!({"notifications":{"muteSoundsWhenInvisible":true}}),
            4
        ));
        assert!(!sound_enabled(&json!({"notifications":{"enableSound":false}}), 1));
    }
}
