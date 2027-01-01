//! Ephemeral direct-message notices. This state never holds a Message, URL,
//! attachment, avatar, or a string which could be exposed by a Debug dump.
use std::collections::VecDeque;
use std::time::{Duration, Instant};

pub const LIFETIME: Duration = Duration::from_secs(7);
const DEDUP_LIMIT: usize = 128;
const SINGLE_VIEW: i64 = 1 << 24;
const EPHEMERAL: i64 = 1 << 6;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Preferences {
    pub enabled: bool,
    pub preview: bool,
    pub silent_sharing: bool,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub struct Key {
    pub owner: i64,
    pub generation: u64,
    pub channel: u64,
    pub message: u64,
    pub sender: i64,
    pub mentioned: bool,
}

#[derive(Default)]
pub struct Access {
    pub owner: i64,
    pub generation: u64,
    pub peer: i64,
    pub background: bool,
    pub unlocked: bool,
    pub allowed: bool,
    pub muted: bool,
    pub dnd: bool,
    pub blocked: bool,
    pub sharing: bool,
}

pub struct Incoming<'a> {
    pub key: Key,
    pub name: &'a str,
    pub text: &'a str,
    pub flags: i64,
    pub replay: bool,
    pub age_seconds: Option<i64>,
    pub sensitive: bool,
    pub anonymous: bool,
}

// No rich text, remote media, control escapes, bidi overrides or multi-line layout.
fn line(text: &str, limit: usize) -> String {
    text.split_whitespace()
        .flat_map(|s| s.chars().chain([' ']))
        .filter(|ch| {
            !ch.is_control()
                && !matches!(ch, '\u{061c}' | '\u{200b}'..='\u{200f}' |
            '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}' | '\u{feff}')
        })
        .take(limit)
        .collect::<String>()
        .trim()
        .to_owned()
}

fn permits(key: Key, prefs: Preferences, access: &Access, starting_share: bool) -> bool {
    prefs.enabled
        && access.background
        && access.unlocked
        && access.allowed
        && !access.dnd
        && !access.muted
        && !access.blocked
        && !((access.sharing || starting_share) && prefs.silent_sharing)
        && key.channel > 0
        && key.message > 0
        && key.owner > 0
        && key.sender > 0
        && key.owner == access.owner
        && key.sender == access.peer
        && key.owner != key.sender
        && key.generation == access.generation
}

struct Notice {
    key: Key,
    shown: Instant,
    preview: Option<(String, String)>,
}

struct PendingShares {
    session: String,
    completed: u64,
    outstanding: u64,
}

#[derive(Default)]
pub struct Alerts {
    notice: Option<Notice>,
    seen: VecDeque<(i64, u64, u64)>,
    // The media engine reports screen=true only after publication. Hide text
    // from the moment the user asks to share, including the first frame.
    pending: Option<PendingShares>,
}

impl Alerts {
    pub fn key(&self) -> Option<Key> {
        self.notice.as_ref().map(|n| n.key)
    }

    pub fn clear(&mut self) -> bool {
        self.notice.take().is_some()
    }

    pub fn remove(&mut self, channel: &str, message: &str) -> bool {
        self.key()
            .is_some_and(|key| channel.parse().ok() == Some(key.channel) && message.parse().ok() == Some(key.message))
            && self.clear()
    }

    /// A failed or rejected share must release the privacy gate for future
    /// messages. No timeout is safe here: publication may still be starting.
    /// Multiple picker submissions can complete between two overlay refreshes.
    pub fn sharing_report(&mut self, engine: Option<(&str, u64)>) {
        let Some(pending) = self.pending.as_mut() else { return };
        let Some((_, completed)) = engine.filter(|(session, _)| *session == pending.session.as_str()) else {
            self.pending = None;
            return;
        };
        pending.outstanding = pending
            .outstanding
            .saturating_sub(completed.wrapping_sub(pending.completed));
        pending.completed = completed;
        if pending.outstanding == 0 {
            self.pending = None;
        }
    }

    pub fn sharing_started(&mut self, prefs: Preferences, engine: (&str, u64)) {
        self.sharing_report(Some(engine));
        let pending = self.pending.get_or_insert_with(|| PendingShares {
            session: engine.0.to_owned(),
            completed: engine.1,
            outstanding: 0,
        });
        pending.outstanding += 1;
        if prefs.silent_sharing {
            self.clear();
        } else if let Some(notice) = self.notice.as_mut() {
            notice.preview = None;
        }
    }

    pub fn receive(&mut self, event: Incoming<'_>, prefs: Preferences, access: &Access, now: Instant) -> bool {
        let key = event.key;
        let id = (key.owner, key.channel, key.message);
        if self.seen.contains(&id) || key.message == 0 {
            return false;
        }
        self.seen.push_back(id);
        if self.seen.len() > DEDUP_LIMIT {
            self.seen.pop_front();
        }
        if event.replay
            || event.sensitive
            || event.flags & (SINGLE_VIEW | EPHEMERAL) != 0
            || !matches!(event.age_seconds, Some(-5..=20))
            || !permits(key, prefs, access, self.pending.is_some())
            || event.text.trim() == "📷 ①"
        {
            return false;
        }
        let preview = (prefs.preview
            && !access.sharing
            && self.pending.is_none()
            && !event.anonymous
            && !event.text.contains("||")
            && !event.text.contains("://"))
        .then(|| (line(event.name, 36), line(event.text, 92)))
        .filter(|(name, text)| !name.is_empty() && !text.is_empty());
        self.notice = Some(Notice {
            key,
            shown: now,
            preview,
        });
        true
    }

    pub fn refresh(&mut self, prefs: Preferences, access: &Access, now: Instant) -> bool {
        let Some(notice) = self.notice.as_mut() else {
            return false;
        };
        if !permits(notice.key, prefs, access, self.pending.is_some())
            || now.saturating_duration_since(notice.shown) >= LIFETIME
        {
            return self.clear();
        }
        (!prefs.preview || access.sharing || self.pending.is_some()) && notice.preview.take().is_some()
    }

    // Recheck on render too. The 500 ms focus timer is not a privacy boundary.
    pub fn visible(&self, prefs: Preferences, access: &Access, now: Instant) -> Option<Option<(&str, &str)>> {
        let notice = self.notice.as_ref()?;
        if !permits(notice.key, prefs, access, self.pending.is_some())
            || now.saturating_duration_since(notice.shown) >= LIFETIME
        {
            return None;
        }
        Some(
            notice
                .preview
                .as_ref()
                .filter(|_| prefs.preview && !access.sharing && self.pending.is_none())
                .map(|(name, text)| (name.as_str(), text.as_str())),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn enabled() -> Preferences {
        Preferences {
            enabled: true,
            preview: true,
            silent_sharing: false,
        }
    }

    fn allowed() -> Access {
        Access {
            owner: 7,
            generation: 2,
            peer: 8,
            background: true,
            unlocked: true,
            allowed: true,
            ..Access::default()
        }
    }

    fn incoming(message: u64) -> Incoming<'static> {
        Incoming {
            key: Key {
                owner: 7,
                generation: 2,
                channel: 10,
                sender: 8,
                message,
                mentioned: false,
            },
            text: "a\tline\nwith\u{202e}  control",
            name: "Sender",
            flags: 0,
            replay: false,
            sensitive: false,
            age_seconds: Some(1),
            anonymous: false,
        }
    }

    #[test]
    fn opt_in_is_separate_from_disclosing_text_and_sender() {
        let now = Instant::now();
        let mut queue = Alerts::default();
        assert!(!queue.receive(incoming(1), Preferences::default(), &allowed(), now));
        let prefs = Preferences {
            enabled: true,
            ..Default::default()
        };
        assert!(queue.receive(incoming(2), prefs, &allowed(), now));
        assert_eq!(queue.visible(enabled(), &allowed(), now), Some(None));
        assert!(queue.receive(incoming(3), enabled(), &allowed(), now));
        assert_eq!(
            queue.visible(enabled(), &allowed(), now),
            Some(Some(("Sender", "a line with control")))
        );
        assert_eq!(queue.visible(enabled(), &allowed(), now + LIFETIME), None);
        assert!(queue.refresh(enabled(), &allowed(), now + LIFETIME));
    }

    #[test]
    fn screen_capture_hides_before_first_frame_and_never_resurrects_content() {
        let mut queue = Alerts::default();
        let now = Instant::now();
        let mut access = allowed();
        assert!(queue.receive(incoming(1), enabled(), &access, now));
        queue.sharing_started(enabled(), ("engine", 0));
        assert_eq!(queue.visible(enabled(), &access, now), Some(None));
        access.sharing = true;
        queue.sharing_report(Some(("engine", 1)));
        assert!(queue.receive(incoming(2), enabled(), &access, now));
        assert_eq!(queue.visible(enabled(), &allowed(), now), Some(None));
        let quiet = Preferences {
            silent_sharing: true,
            ..enabled()
        };
        assert!(queue.refresh(quiet, &access, now));
        assert!(!queue.receive(incoming(3), quiet, &access, now));
        assert_eq!(queue.visible(enabled(), &allowed(), now), None);
        assert!(queue.receive(incoming(4), enabled(), &allowed(), now));
        assert_eq!(queue.visible(enabled(), &access, now), Some(None));
        assert!(queue.refresh(enabled(), &access, now));
        assert_eq!(queue.visible(enabled(), &allowed(), now), Some(None));
    }

    #[test]
    fn silent_capture_blocks_new_messages_while_publication_is_still_starting() {
        let mut queue = Alerts::default();
        let now = Instant::now();
        let quiet = Preferences {
            silent_sharing: true,
            ..enabled()
        };
        queue.sharing_started(quiet, ("engine", 0));
        assert!(!queue.receive(incoming(1), quiet, &allowed(), now));
        assert!(queue.receive(incoming(2), enabled(), &allowed(), now));
        assert_eq!(queue.visible(enabled(), &allowed(), now), Some(None));
        assert_eq!(queue.visible(quiet, &allowed(), now), None);
        assert!(queue.refresh(quiet, &allowed(), now));
        queue.sharing_report(Some(("engine", 1)));
        assert_eq!(queue.visible(enabled(), &allowed(), now), None);
        assert!(queue.receive(incoming(3), enabled(), &allowed(), now));
        assert!(queue
            .visible(enabled(), &allowed(), now + Duration::from_millis(6999))
            .is_some());
        assert_eq!(queue.visible(enabled(), &allowed(), now + Duration::from_secs(7)), None);
    }

    #[test]
    fn failed_and_superseded_shares_release_only_after_the_last_result_or_engine_change() {
        let mut queue = Alerts::default();
        let now = Instant::now();
        let quiet = Preferences {
            silent_sharing: true,
            ..enabled()
        };
        queue.sharing_started(quiet, ("first", 20));
        queue.sharing_started(quiet, ("first", 20));
        queue.sharing_report(Some(("first", 21)));
        assert!(!queue.receive(incoming(1), quiet, &allowed(), now));
        queue.sharing_report(Some(("first", 22)));
        assert!(queue.receive(incoming(2), quiet, &allowed(), now));
        queue.sharing_started(quiet, ("first", 22));
        queue.sharing_report(Some(("second", 0)));
        assert!(queue.receive(incoming(3), quiet, &allowed(), now));
        queue.sharing_started(quiet, ("second", 0));
        queue.sharing_report(None);
        assert!(queue.receive(incoming(4), quiet, &allowed(), now));
    }

    #[test]
    fn permission_identity_focus_and_lock_apply_to_arrival_and_display() {
        let now = Instant::now();
        for denied in [
            Access {
                muted: true,
                ..allowed()
            },
            Access { dnd: true, ..allowed() },
            Access {
                blocked: true,
                ..allowed()
            },
            Access {
                allowed: false,
                ..allowed()
            },
            Access {
                unlocked: false,
                ..allowed()
            },
            Access {
                background: false,
                ..allowed()
            },
            Access { owner: 8, ..allowed() },
            Access {
                generation: 9,
                ..allowed()
            },
            Access { peer: 31, ..allowed() },
        ] {
            let mut queue = Alerts::default();
            assert!(!queue.receive(incoming(1), enabled(), &denied, now));
            assert!(queue.receive(incoming(2), enabled(), &allowed(), now));
            assert_eq!(queue.visible(enabled(), &denied, now), None);
            assert!(queue.refresh(enabled(), &denied, now));
            assert_eq!(queue.visible(enabled(), &allowed(), now), None);
        }
    }

    #[test]
    fn own_single_view_suppressed_expired_replays_and_duplicate_envelopes_stay_hidden() {
        let now = Instant::now();
        let mut queue = Alerts::default();
        let mut own = incoming(1);
        own.key.sender = 7;
        for event in [
            own,
            Incoming {
                flags: SINGLE_VIEW,
                ..incoming(2)
            },
            Incoming {
                flags: EPHEMERAL,
                ..incoming(3)
            },
            Incoming {
                replay: true,
                ..incoming(4)
            },
            Incoming {
                age_seconds: Some(21),
                ..incoming(5)
            },
            Incoming {
                age_seconds: None,
                ..incoming(6)
            },
            Incoming {
                sensitive: true,
                ..incoming(7)
            },
            Incoming {
                text: "📷 ①",
                ..incoming(8)
            },
        ] {
            assert!(!queue.receive(event, enabled(), &allowed(), now));
        }
        assert!(!queue.receive(incoming(2), enabled(), &allowed(), now));
        assert!(queue.receive(incoming(9), enabled(), &allowed(), now));
        assert!(!queue.receive(incoming(9), enabled(), &allowed(), now));
        assert!(!queue.remove("11", "9"));
        assert!(queue.remove("10", "9"));
    }

    #[test]
    fn spoilers_links_attachments_and_untrusted_previews_are_never_cached() {
        let mut queue = Alerts::default();
        let now = Instant::now();
        for (i, text) in ["||secret||", "https://example.invalid", ""].iter().enumerate() {
            assert!(queue.receive(
                Incoming {
                    text,
                    ..incoming(i as u64 + 1)
                },
                enabled(),
                &allowed(),
                now
            ));
            assert_eq!(queue.visible(enabled(), &allowed(), now), Some(None));
        }
        assert!(queue.receive(
            Incoming {
                anonymous: true,
                ..incoming(11)
            },
            enabled(),
            &allowed(),
            now
        ));
        assert_eq!(queue.visible(enabled(), &allowed(), now), Some(None));
        assert_eq!(line(&"ğ".repeat(500), 92).chars().count(), 92);
    }
}
