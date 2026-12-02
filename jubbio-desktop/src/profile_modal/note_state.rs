//! Per-profile note draft and reversible disclosure. Rendering never changes the animation target.
use std::time::{Duration, Instant};

pub(super) const PANEL_HEIGHT: f32 = 132.0;
const DURATION: Duration = Duration::from_millis(260);

pub(super) struct NoteEditor {
    pub text: String,
    pub saved: bool,
    pub busy: bool,
    pub requested: bool,
    pub focus: bool,
    pub reveal: bool,
    pub revision: u64,
    pub write_version: u64,
    dirty: bool,
    interacted: bool,
    open: bool,
    from: f32,
    changed_at: Instant,
}

impl Default for NoteEditor {
    fn default() -> Self {
        Self {
            text: String::new(),
            saved: false,
            busy: false,
            requested: false,
            focus: false,
            reveal: false,
            revision: 0,
            write_version: 0,
            dirty: false,
            interacted: false,
            open: false,
            from: 0.0,
            changed_at: Instant::now(),
        }
    }
}

impl NoteEditor {
    pub fn new(requested: bool) -> Self {
        Self {
            requested,
            ..Self::default()
        }
    }
    pub fn is_open(&self) -> bool {
        self.open
    }
    pub fn fraction(&self, now: Instant) -> f32 {
        let t = (now.saturating_duration_since(self.changed_at).as_secs_f32() / DURATION.as_secs_f32()).min(1.0);
        let target = if self.open { 1.0 } else { 0.0 };
        self.from + (target - self.from) * (1.0 - (1.0 - t).powi(5))
    }
    pub fn animating(&self, now: Instant) -> bool {
        let target = if self.open { 1.0 } else { 0.0 };
        self.from != target && now.saturating_duration_since(self.changed_at) < DURATION
    }
    pub fn visible(&self, now: Instant) -> bool {
        self.open || self.animating(now)
    }
    fn set_open(&mut self, open: bool, now: Instant) {
        if self.open == open {
            return;
        }
        self.from = self.fraction(now);
        self.open = open;
        self.changed_at = now;
        self.focus = open;
        self.reveal = open;
    }
    pub fn toggle(&mut self, now: Instant) {
        self.interacted = true;
        self.set_open(!self.open, now);
    }
    pub fn open(&mut self, now: Instant) {
        self.interacted = true;
        self.set_open(true, now);
    }
    pub fn close(&mut self, now: Instant) {
        self.interacted = true;
        self.set_open(false, now);
        self.focus = false;
    }
    pub fn edit(&mut self, text: &str) {
        self.text = text.to_owned();
        self.dirty = true;
        self.interacted = true;
        self.revision = self.revision.wrapping_add(1);
    }
    /// Return whether the input should adopt the loaded text. A late response cannot replace a
    /// draft or undo the user's explicit close. Programmatic input updates do not emit Edited.
    pub fn loaded(&mut self, note: Option<String>, write_version: u64, now: Instant) -> bool {
        if write_version != self.write_version {
            self.requested = false;
            return false;
        }
        self.requested = true;
        self.saved = note.as_deref().is_some_and(|s| !s.trim().is_empty());
        if self.dirty {
            return false;
        }
        self.text = note.unwrap_or_default();
        if self.saved && !self.interacted {
            self.set_open(true, now);
        }
        true
    }
    pub fn begin_write(&mut self) -> u64 {
        self.busy = true;
        self.write_version = self.write_version.wrapping_add(1);
        self.revision
    }
    pub fn saved(&mut self, revision: u64) {
        self.busy = false;
        self.saved = true;
        if revision == self.revision {
            self.dirty = false;
        }
    }
    pub fn deleted(&mut self, revision: u64) -> bool {
        self.busy = false;
        self.saved = false;
        if revision != self.revision {
            return false;
        }
        self.text.clear();
        self.dirty = false;
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn repeated_open_does_not_restart_an_in_progress_transition() {
        let now = Instant::now();
        let mut note = NoteEditor::new(false);
        note.open(now);
        let later = now + Duration::from_millis(100);
        let before = note.fraction(later);
        note.open(later);
        assert_eq!(note.fraction(later), before);
        assert!(!note.animating(now + DURATION));
    }
    #[test]
    fn rapid_toggle_reverses_from_current_height_and_finishes_open() {
        let now = Instant::now();
        let mut note = NoteEditor::default();
        note.toggle(now);
        let middle = now + Duration::from_millis(80);
        let before = note.fraction(middle);
        note.toggle(middle);
        assert!((note.fraction(middle) - before).abs() < 0.0001);
        note.toggle(middle + Duration::from_millis(20));
        let end = middle + Duration::from_secs(1);
        assert!(note.is_open() && note.visible(end));
        assert_eq!(note.fraction(end), 1.0);
        assert!(!note.animating(end));
    }
    #[test]
    fn hover_rerenders_cannot_change_completed_note_height() {
        let now = Instant::now();
        let mut note = NoteEditor::default();
        note.toggle(now);
        for elapsed in [300, 500, 1000, 2000] {
            assert_eq!(
                note.fraction(now + Duration::from_millis(elapsed)) * PANEL_HEIGHT,
                PANEL_HEIGHT
            );
        }
    }
    #[test]
    fn late_fetch_preserves_typed_draft() {
        let mut note = NoteEditor::default();
        note.edit("my new draft");
        assert!(!note.loaded(Some("old server note".into()), 0, Instant::now()));
        assert_eq!(note.text, "my new draft");
        assert!(note.saved);
    }
    #[test]
    fn late_fetch_does_not_reopen_explicitly_closed_editor() {
        let now = Instant::now();
        let mut note = NoteEditor::default();
        note.toggle(now);
        note.close(now + Duration::from_millis(50));
        assert!(note.loaded(Some("saved note".into()), 0, now + Duration::from_secs(1)));
        assert!(!note.is_open());
    }
    #[test]
    fn delete_response_does_not_clear_new_typing() {
        let mut note = NoteEditor::default();
        note.edit("saved note");
        let revision = note.revision;
        note.edit("new draft while deleting");
        assert!(!note.deleted(revision));
        assert_eq!(note.text, "new draft while deleting");
    }
    #[test]
    fn saved_note_auto_opens_once_and_finishes_closed_after_cancel() {
        let now = Instant::now();
        let mut note = NoteEditor::default();
        assert!(note.loaded(Some("saved note".into()), 0, now));
        assert!(note.is_open() && note.focus);
        note.close(now + DURATION);
        assert!(!note.visible(now + DURATION * 2));
        assert_eq!(note.fraction(now + DURATION * 2), 0.0);
    }
    #[test]
    fn old_lookup_cannot_undo_a_completed_save() {
        let mut note = NoteEditor::default();
        note.edit("new saved note");
        let revision = note.begin_write();
        note.saved(revision);
        assert!(!note.loaded(None, 0, Instant::now()));
        assert!(note.saved);
        assert_eq!(note.text, "new saved note");
        assert!(!note.requested);
    }
}
