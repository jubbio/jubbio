use std::{collections::BTreeSet, sync::Arc, time::Duration};

pub(super) const SELECTION_LIMIT: usize = 100;
pub(super) type Batch = Arc<[String]>;

#[derive(Default)]
pub(super) enum Dialog {
    #[default]
    Closed,
    Confirm,
    Progress {
        total: usize,
        confirmed: usize,
        shown: usize,
        batch: Batch,
        waiting: bool,
    },
}

#[derive(Default)]
pub(in crate::chat) struct MessageSelection {
    pub(super) scope: Option<(Option<String>, String)>,
    pub(super) ids: BTreeSet<String>,
    pub(super) anchor: Option<String>,
    pub(super) dialog: Dialog,
    // /clear can include messages outside the loaded history. Keep the manual selection separate.
    pub(super) clear: Option<ClearPreview>,
}

pub(super) struct ClearPreview {
    pub generation: u64,
    pub ids: BTreeSet<String>,
}

impl MessageSelection {
    pub(in crate::chat) fn dialog_open(&self) -> bool {
        !matches!(self.dialog, Dialog::Closed)
    }

    pub(in crate::chat) fn cancel_clear(&mut self) {
        if self.clear.take().is_some() {
            self.dialog = Dialog::Closed;
        }
    }

    pub(super) fn targets(&self) -> &BTreeSet<String> {
        self.clear.as_ref().map_or(&self.ids, |preview| &preview.ids)
    }

    pub(super) fn start(&mut self) -> Option<Batch> {
        let ids = self.targets();
        if ids.is_empty() || ids.len() > SELECTION_LIMIT || self.running() {
            return None;
        }
        let (total, confirmed) = match self.dialog {
            Dialog::Progress { total, confirmed, .. } => (total, confirmed),
            _ => (ids.len(), 0),
        };
        let batch: Batch = ids.iter().cloned().collect();
        self.dialog = Dialog::Progress {
            total,
            confirmed,
            shown: confirmed,
            batch: batch.clone(),
            waiting: true,
        };
        Some(batch)
    }

    pub(super) fn running(&self) -> bool {
        matches!(self.dialog, Dialog::Progress { waiting, confirmed, shown, .. } if waiting || shown < confirmed)
    }

    pub(super) fn current(&self, request: &Batch) -> bool {
        matches!(&self.dialog, Dialog::Progress { batch, waiting: true, .. } if Arc::ptr_eq(batch, request))
    }

    // Events may precede the HTTP result. A successful ID can only leave the set once.
    pub(super) fn record(&mut self, id: &str) -> bool {
        if let Dialog::Progress {
            confirmed,
            waiting: true,
            ..
        } = &mut self.dialog
        {
            let removed = if let Some(preview) = &mut self.clear {
                preview.ids.remove(id)
            } else {
                self.ids.remove(id)
            };
            if removed {
                *confirmed += 1;
                return true;
            }
        }
        false
    }

    pub(super) fn complete(&mut self, request: &Batch, successes: Option<&[String]>) {
        if !self.current(request) {
            return;
        }
        for id in successes.unwrap_or_default() {
            self.record(id);
        }
        if let Dialog::Progress { waiting, .. } = &mut self.dialog {
            *waiting = false;
        }
    }

    pub(super) fn tick_delay(&self) -> Duration {
        let total = match self.dialog {
            Dialog::Progress { total, .. } => total,
            _ => 1,
        };
        Duration::from_millis((2400 / total as u64).clamp(24, 85))
    }

    // Return None to stop the timer, including after navigating away or retrying.
    pub(super) fn tick(&mut self, request: &Batch) -> Option<bool> {
        let Dialog::Progress {
            batch,
            confirmed,
            shown,
            waiting,
            ..
        } = &mut self.dialog
        else {
            return None;
        };
        if !Arc::ptr_eq(request, batch) {
            return None;
        }
        if *shown < *confirmed {
            *shown += 1;
            return Some(true);
        }
        waiting.then_some(false)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bulk_delete_shows_every_confirmed_count_even_for_one_fast_response() {
        let mut state = MessageSelection::default();
        state.ids.extend((1..=100).map(|id| id.to_string()));
        let batch = state.start().unwrap();
        assert_eq!(batch.len(), 100);
        assert_eq!(state.tick(&batch), Some(false));
        assert_eq!(state.tick_delay(), Duration::from_millis(24));
        state.complete(&batch, Some(&batch));
        for expected in 1..=100 {
            assert!(state.running());
            assert_eq!(state.tick(&batch), Some(true));
            assert!(matches!(state.dialog, Dialog::Progress { shown, .. } if shown == expected));
        }
        assert!(!state.running());
        assert_eq!(state.tick(&batch), None);
    }

    #[test]
    fn bulk_delete_waits_for_confirmation_and_resumes_after_partial_failure() {
        let mut state = MessageSelection::default();
        state.ids.extend(["1".into(), "2".into(), "3".into()]);
        let batch = state.start().unwrap();
        assert!(state.record("1"));
        assert!(!state.record("1"));
        assert!(!state.record("4"));
        assert_eq!(state.tick(&batch), Some(true));
        assert_eq!(state.tick(&batch), Some(false));
        state.complete(&batch, Some(&["1".into(), "3".into()]));
        assert!(state.start().is_none());
        assert_eq!(state.tick(&batch), Some(true));
        assert!(!state.running());
        let retry = state.start().unwrap();
        assert_eq!(retry.as_ref(), &["2"]);
        assert!(matches!(state.dialog, Dialog::Progress { shown: 2, total: 3, .. }));
        state.complete(&batch, Some(&["2".into()]));
        assert_eq!(state.tick(&batch), None);
        assert!(state.running());
        state.complete(&retry, Some(&retry));
        assert_eq!(state.tick(&retry), Some(true));
        assert!(matches!(state.dialog, Dialog::Progress { shown: 3, total: 3, .. }));
        assert!(!state.running());
        assert!(state.ids.is_empty());
    }
}
