pub fn media_visible(flags: i64, deleted: bool, ephemeral: bool, can_read: bool, blocked: bool) -> bool {
    can_read && !blocked && !deleted && !ephemeral && flags & ((1 << 24) | 64) == 0
}

/// React `AudioPlayer.tsx`: the row counts as visible from one hundredth of its waveform on.
pub fn inline_visible(top: f32, bottom: f32, visible_top: f32, visible_bottom: f32) -> bool {
    bottom > top && bottom.min(visible_bottom) - top.max(visible_top) >= (bottom - top) * 0.01
}

#[derive(Debug, PartialEq)]
pub struct AudioKey {
    pub generation: u64,
    pub channel: String,
    pub message: String,
    pub file: String,
}

impl AudioKey {
    pub fn current(&self, generation: u64, channel: &str) -> bool {
        self.generation == generation && self.channel == channel
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn audio_lifetime_tracks_account_and_channel_not_viewport() {
        let key = AudioKey {
            generation: 3,
            channel: "10".into(),
            message: "123".into(),
            file: "1".into(),
        };
        assert!(key.current(3, "10"));
        assert!(!key.current(3, "12"));
        assert!(!key.current(4, "10"));
        assert!(media_visible(0, false, false, true, false));
        assert!(!media_visible(0, true, false, true, false));
        assert!(!media_visible(0, false, false, false, false));
    }
    #[test]
    fn restricted_media_is_not_playable() {
        assert!(!media_visible(1 << 24, false, false, true, false));
        assert!(!media_visible(0, false, false, true, true));
        assert!(!media_visible(0, false, true, true, false));
    }
    #[test]
    fn audio_floats_only_while_its_waveform_is_out_of_view() {
        assert!(inline_visible(100., 128., 100., 600.));
        assert!(inline_visible(80., 108., 100., 600.));
        assert!(!inline_visible(72., 100., 100., 600.));
        assert!(!inline_visible(600., 628., 100., 600.));
        assert!(!inline_visible(0., 0., 0., 600.));
    }
}
