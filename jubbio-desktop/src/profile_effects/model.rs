//! Same order as EFFECT_SETS. Only indices into this local catalogue can resolve to artwork.
use serde_json::Value;

pub const FIELDS: [&str; 3] = ["mini_background", "avatar_effect", "profile_effect"];
pub const FREE: usize = 4;
pub const SETS: [[&str; 3]; 10] = [
    ["summit", "crescent", "aurora"],
    ["sakura", "blossom", "petals"],
    ["turkiye_flag", "turkiye_frame", "turkiye"],
    ["azerbaijan_flag", "azerbaijan_frame", "azerbaijan"],
    ["tide", "koi", "abyss"],
    ["synthwave", "headset", "afterglow"],
    ["saturn", "orbit", "eclipse"],
    ["grove", "fae", "fireflies"],
    ["ember", "phoenix", "inferno"],
    ["voltage", "shards", "overdrive"],
];

#[derive(Clone, Copy, Default, Debug, PartialEq, Eq)]
pub struct Choices(pub [Option<usize>; 3]);

impl Choices {
    pub fn parse(value: &Value) -> Self {
        Self::from_names(FIELDS.map(|name| value[name].as_str()))
    }

    pub fn from_names(names: [Option<&str>; 3]) -> Self {
        Self(std::array::from_fn(|slot| {
            let key = names[slot]?;
            SETS.iter().position(|set| set[slot] == key)
        }))
    }

    pub fn names(self) -> [Option<&'static str>; 3] {
        std::array::from_fn(|slot| self.0[slot].map(|i| SETS[i][slot]))
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum HoverTarget {
    Member,
    Option(usize),
}

#[derive(Clone, Default)]
pub struct Editor {
    pub tab: Option<usize>,
    // None leaves the server's latest value intact. Some(None) clears it.
    edits: [Option<Option<usize>>; 3],
    pub trial: Option<Choices>,
    pub replay: u64,
    pub expanded: bool,
    pub(super) hovered: Option<HoverTarget>,
}

impl Editor {
    pub fn current(&self, saved: Choices) -> Choices {
        Choices(std::array::from_fn(|i| self.edits[i].unwrap_or(saved.0[i])))
    }

    pub fn preview(&self, saved: Choices) -> Choices {
        self.trial.unwrap_or_else(|| self.current(saved))
    }

    pub fn dirty(&self) -> bool {
        self.edits.iter().any(Option::is_some)
    }

    pub fn sync_access(&mut self, nexus: bool) {
        if nexus {
            self.trial = None;
        } else {
            for edit in &mut self.edits {
                if matches!(*edit, Some(Some(i)) if i >= FREE) {
                    *edit = None;
                }
            }
        }
    }

    pub fn patch(&self) -> [Option<String>; 3] {
        std::array::from_fn(|slot| {
            self.edits[slot].map(|choice| choice.map_or_else(String::new, |i| SETS[i][slot].to_owned()))
        })
    }

    pub fn select_tab(&mut self, slot: Option<usize>) {
        self.tab = slot;
        self.trial = None;
        self.hovered = None;
        self.replay = self.replay.wrapping_add(1);
    }

    pub(super) fn hover(&mut self, target: HoverTarget, over: bool) {
        if over {
            self.hovered = Some(target);
        } else if self.hovered == Some(target) {
            self.hovered = None;
        }
    }

    pub fn choose(&mut self, saved: Choices, index: Option<usize>, nexus: bool) {
        let mut next = self.current(saved);
        if let Some(slot) = self.tab {
            next.0[slot] = index;
        } else {
            next.0 = [index; 3];
        }
        self.replay = self.replay.wrapping_add(1);
        if !nexus && index.is_some_and(|i| i >= FREE) {
            self.trial = (self.trial != Some(next)).then_some(next);
            return;
        }
        self.trial = None;
        self.edits = std::array::from_fn(|i| (saved.0[i] != next.0[i]).then_some(next.0[i]));
    }

    pub fn reset(&mut self) {
        self.edits = [None; 3];
        self.trial = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn leaving_a_section_cancels_the_trial_and_keeps_the_draft() {
        let saved = Choices::default();
        let mut edit = Editor::default();
        edit.choose(saved, Some(1), false);
        edit.select_tab(Some(2));
        edit.choose(saved, Some(FREE), false);
        assert_ne!(edit.preview(saved), edit.current(saved));
        edit.choose(saved, Some(FREE), false);
        assert_eq!(edit.preview(saved), edit.current(saved));
        edit.choose(saved, Some(FREE), false);
        edit.select_tab(edit.tab);
        assert_eq!(edit.preview(saved), Choices([Some(1); 3]));
        edit.choose(saved, None, false);
        assert_eq!(edit.patch(), [Some("sakura".into()), Some("blossom".into()), None]);
        edit.select_tab(None);
        edit.choose(saved, None, false);
        assert!(!edit.dirty());
    }

    #[test]
    fn stale_leave_cannot_stop_the_new_hover_and_switching_tabs_stops_playback() {
        let mut edit = Editor::default();
        edit.hover(HoverTarget::Member, true);
        edit.hover(HoverTarget::Option(2), true);
        edit.hover(HoverTarget::Member, false);
        assert!(edit.hovered == Some(HoverTarget::Option(2)));
        edit.select_tab(Some(1));
        assert!(edit.hovered.is_none());
    }

    #[test]
    fn access_changes_drop_only_premium_edits_and_never_apply_trials() {
        let saved = Choices([Some(0); 3]);
        let mut edit = Editor::default();
        edit.choose(saved, Some(FREE), true);
        edit.select_tab(Some(1));
        edit.choose(saved, Some(2), true);
        edit.select_tab(Some(2));
        edit.choose(saved, None, true);
        edit.sync_access(false);
        assert_eq!(edit.patch(), [None, Some("turkiye_frame".into()), Some(String::new())]);
        edit.choose(saved, Some(FREE), false);
        edit.sync_access(true);
        assert_eq!(edit.preview(saved), Choices([Some(0), Some(2), None]));
    }
    #[test]
    fn edits_only_send_changed_slots_and_never_locked_trials() {
        let saved = Choices::from_names([Some("summit"), Some("koi"), None]);
        let mut edit = Editor::default();
        edit.tab = Some(1);
        edit.choose(saved, None, false);
        assert_eq!(edit.patch(), [None, Some(String::new()), None]);
        edit.tab = None;
        edit.choose(saved, Some(8), false);
        assert_eq!(edit.preview(saved), Choices([Some(8); 3]));
        assert_eq!(edit.patch(), [None, Some(String::new()), None]);
        edit.reset();
        assert!(!edit.dirty());
        assert_eq!(edit.preview(saved), saved);
        edit.choose(saved, Some(9), true);
        assert_eq!(
            edit.patch(),
            [Some("voltage".into()), Some("shards".into()), Some("overdrive".into())]
        );
    }
    #[test]
    fn slots_are_validated_and_retain_remote_edits() {
        let saved = Choices::parse(
            &serde_json::json!({"avatar_effect":"sakura","mini_background":"../test","profile_effect":"fireflies"}),
        );
        assert_eq!(saved.0, [None, None, Some(7)]);
        let mut edit = Editor::default();
        edit.tab = Some(1);
        edit.choose(saved, Some(1), false);
        assert_eq!(
            edit.current(Choices([Some(1), None, None])).names(),
            [Some("sakura"), Some("blossom"), None]
        );
    }
}
