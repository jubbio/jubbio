pub const MAX_POSITION: i64 = 172_799;

pub fn position(base: i64, elapsed: u64, playing: bool, duration: i64) -> i64 {
    let end = if duration > 0 {
        duration.min(MAX_POSITION)
    } else {
        MAX_POSITION
    };
    base.saturating_add(if playing {
        elapsed.min(MAX_POSITION as u64) as i64
    } else {
        0
    })
    .clamp(0, end)
}

pub fn clock(seconds: i64) -> String {
    let s = seconds.max(0);
    if s >= 3_600 {
        format!("{}:{:02}:{:02}", s / 3_600, s / 60 % 60, s % 60)
    } else {
        format!("{}:{:02}", s / 60, s % 60)
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Control {
    Toggle,
    Jump(i64),
    Scrub(i64),
    Native { playing: bool, pos: i64, seek: bool },
    Stop,
}

impl Control {
    /// Preserve gesture order while a command is pending. Stopping the session
    /// takes precedence over pending seeks and pauses.
    pub fn enqueue(self, pending: &mut std::collections::VecDeque<Self>) {
        if self == Self::Stop {
            pending.clear();
        } else if pending.len() >= 10 || pending.contains(&Self::Stop) {
            return;
        }
        pending.push_back(self);
    }

    /// Position, play/pause state and whether to force a seek. Skip controls
    /// preserve the paused state and clamp at both ends, including short clips.
    pub fn apply(self, now: i64, playing: bool, duration: i64) -> Option<(i64, bool, bool)> {
        let (target, next, seek) = match self {
            Self::Toggle => (now, !playing, false),
            Self::Jump(delta) => (now.saturating_add(delta), playing, true),
            Self::Scrub(to) => (to, playing, true),
            Self::Native { playing, pos, seek } => (pos, playing, seek),
            Self::Stop => return None,
        };
        Some((position(target, 0, false, duration), next, seek))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn rapid_commands_stay_in_order_and_stop_supersedes_seeks() {
        let mut queue = std::collections::VecDeque::new();
        for cmd in [Control::Jump(10), Control::Toggle, Control::Jump(-10)] {
            cmd.enqueue(&mut queue);
        }
        let (mut pos, mut playing) = (93, false);
        while let Some(cmd) = queue.pop_front() {
            (pos, playing, _) = cmd.apply(pos, playing, 100).unwrap();
        }
        assert_eq!((pos, playing), (90, true));
        for _ in 0..100 {
            Control::Jump(10).enqueue(&mut queue);
        }
        assert_eq!(queue.len(), 10);
        Control::Stop.enqueue(&mut queue);
        Control::Toggle.enqueue(&mut queue);
        assert_eq!(queue, [Control::Stop]);
    }
    #[test]
    fn ten_second_jumps_preserve_pause_and_limit_seeks() {
        assert_eq!(Control::Jump(-10).apply(8, false, 100), Some((0, false, true)));
        assert_eq!(Control::Jump(10).apply(33, true, 100), Some((43, true, true)));
        assert_eq!(Control::Jump(10).apply(96, false, 100), Some((100, false, true)));
        assert_eq!(Control::Scrub(99).apply(45, true, 50), Some((50, true, true)));
        assert_eq!(
            Control::Scrub(500_000).apply(23, true, 0),
            Some((MAX_POSITION, true, true))
        );
    }
    #[test]
    fn playback_state_and_elapsed_time() {
        assert_eq!(position(15, 7, true, 100), 22);
        assert_eq!(position(15, 7, false, 100), 15);
        assert_eq!(Control::Toggle.apply(22, true, 100), Some((22, false, false)));
        assert_eq!(Control::Stop.apply(28, false, 100), None);
        assert_eq!(
            Control::Native {
                playing: true,
                pos: 25,
                seek: false
            }
            .apply(22, false, 100),
            Some((25, true, false))
        );
        assert_eq!(clock(-5), "0:00");
        assert_eq!(clock(3599), "59:59");
        assert_eq!(clock(3600), "1:00:00");
    }
}
