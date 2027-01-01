pub fn mention_scope(open: Option<(Option<String>, String)>, guild: &str, channel: &str) -> bool {
    open.is_some_and(|(g, c)| g.as_deref() == Some(guild) && c == channel && !guild.is_empty() && !channel.is_empty())
}

pub fn archive_cursor(next: Option<String>, current: Option<&str>, mentions: &[serde_json::Value]) -> Option<String> {
    next.or_else(|| {
        if mentions.len() != 50 {
            return None;
        }
        let id = &mentions.last()?["id"];
        id.as_str()
            .map(str::to_owned)
            .or_else(|| id.as_u64().map(|i| i.to_string()))
    })
    .filter(|s| !s.is_empty() && Some(s.as_str()) != current)
}

pub fn label<'a>(guild: bool, nick: &'a str, display: &'a str, username: &'a str) -> &'a str {
    [if guild { nick } else { "" }, display, username]
        .into_iter()
        .find(|s| !s.trim().is_empty())
        .unwrap_or("")
}

/// Legacy channel entries without a type are plain text, as in the web picker.
pub fn channel_mentionable(kind: &str) -> bool {
    matches!(kind, "" | "text" | "announcement" | "forum" | "rules" | "url")
}

pub fn shortcut_labels(enabled: bool, guide: bool) -> impl Iterator<Item = (&'static str, &'static str)> {
    [
        ("guide", "orientation.guide", enabled && guide),
        ("channels", "messageTools.channels", true),
        ("questions", "messageTools.questions", enabled),
    ]
    .into_iter()
    .filter(|x| x.2)
    .map(|(id, key, _)| (id, key))
}

pub fn editable(kind: &str, content: &str, flags: i64, normal: bool) -> bool {
    normal
        && flags & (64 | (1 << 24)) == 0
        && matches!(kind, "" | "default" | "reply" | "0" | "19" | "text")
        && !content.trim().is_empty()
}

pub const KEYS: [&str; 4] = ["Alt+Shift+R", "Alt+Shift+Y", "Shift+F8", "off"];

pub fn key_match(index: usize, key: &str, alt: bool, shift: bool, ctrl: bool, repeat: bool) -> bool {
    if ctrl || repeat || !shift {
        return false;
    }
    match index {
        0 => alt && key.eq_ignore_ascii_case("r"),
        1 => alt && key.eq_ignore_ascii_case("y"),
        2 => !alt && key.eq_ignore_ascii_case("f8"),
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn stale_right_click_cannot_insert_into_another_chat() {
        let scope = |g: Option<&str>, c: &str| Some((g.map(str::to_owned), c.to_owned()));
        assert!(mention_scope(scope(Some("1"), "2"), "1", "2"));
        assert!(!mention_scope(scope(Some("1"), "3"), "1", "2"));
        assert!(!mention_scope(scope(None, "2"), "1", "2"));
        assert!(!mention_scope(scope(Some("3"), "2"), "1", "2"));
    }
    #[test]
    fn mention_cursor_accepts_legacy_pages_and_stops_on_repeated_ids() {
        let page = vec![serde_json::json!({"id":"700","read":true}); 50];
        assert_eq!(archive_cursor(None, None, &page).as_deref(), Some("700"));
        assert_eq!(archive_cursor(Some("".to_owned()), None, &page), None);
        assert_eq!(archive_cursor(None, Some("700"), &page), None);
        assert_eq!(archive_cursor(None, None, &page[..49]), None);
    }
    #[test]
    fn nickname_is_scoped_and_untrusted_empty_labels_fall_back() {
        assert_eq!(label(true, "Takma", "Ali", "ali_1"), "Takma");
        assert_eq!(label(false, "Takma", "Ali", "ali_1"), "Ali");
        assert_eq!(label(true, "  ", "", "ali_1"), "ali_1");
    }
    #[test]
    fn channel_picker_accepts_text_and_navigation_targets() {
        for kind in ["", "text", "announcement", "forum", "rules", "url"] {
            assert!(channel_mentionable(kind), "{kind}");
        }
        for kind in ["voice", "stage", "stream", "app", "category", "thread"] {
            assert!(!channel_mentionable(kind), "{kind}");
        }
    }
    #[test]
    fn special_targets_follow_guild_setup() {
        let names = |enabled, guide| shortcut_labels(enabled, guide).map(|x| x.0).collect::<Vec<_>>();
        assert_eq!(names(false, true), vec!["channels"]);
        assert_eq!(names(true, false), vec!["channels", "questions"]);
        assert_eq!(names(true, true), vec!["guide", "channels", "questions"]);
    }
    #[test]
    fn editing_excludes_sensitive_messages_and_generated_content() {
        assert!(editable("reply", "Merhaba", 0, true));
        assert!(!editable("reply", "", 0, true));
        assert!(!editable("poll", "Merhaba", 0, true));
        assert!(!editable("default", "Merhaba", 1 << 24, true));
        assert!(!editable("default", "Merhaba", 0, false));
    }
    #[test]
    fn read_chords_are_exclusive_and_can_be_disabled() {
        for (i, (key, alt)) in [("R", true), ("y", true), ("f8", false)].into_iter().enumerate() {
            for j in 0..KEYS.len() {
                assert_eq!(key_match(j, key, alt, true, false, false), i == j);
            }
            assert!(!key_match(i, key, alt, true, true, false));
            assert!(!key_match(i, key, alt, true, false, true));
        }
    }
}
