//! Identity-aware pointer ownership. A late leave from row A must not clear row B.
#[derive(Default)]
pub(super) struct Hover {
    row: Option<(&'static str, usize)>,
    panel: bool,
    epoch: u64,
    keyboard: bool,
}

impl Hover {
    pub fn reset(&mut self) {
        self.row = None;
        self.panel = false;
        self.keyboard = false;
        self.epoch = self.epoch.wrapping_add(1);
    }
    pub fn enter(&mut self, row: (&'static str, usize)) -> bool {
        let changed = self.row != Some(row) || self.keyboard;
        // The old submenu may be removed before its leave listener runs.
        if row.0 == "menu-row" {
            self.panel = false;
        }
        self.row = Some(row);
        self.keyboard = false;
        self.epoch = self.epoch.wrapping_add(1);
        changed
    }

    pub fn leave(&mut self, row: (&'static str, usize)) -> Option<u64> {
        if self.row != Some(row) { return None; }
        self.row = None;
        self.ticket()
    }

    pub fn panel(&mut self, over: bool) -> Option<u64> {
        if self.panel == over { return None; }
        self.panel = over;
        self.ticket()
    }

    fn ticket(&mut self) -> Option<u64> {
        self.epoch = self.epoch.wrapping_add(1);
        (!self.panel && self.row.is_none() && !self.keyboard).then_some(self.epoch)
    }

    pub fn expired(&self, epoch: u64) -> bool {
        epoch == self.epoch && self.row.is_none() && !self.panel && !self.keyboard
    }

    pub fn keyboard(&mut self) {
        self.keyboard = true;
        self.epoch = self.epoch.wrapping_add(1);
    }

    pub fn exit_window(&mut self) -> bool {
        self.row = None;
        self.panel = false;
        self.epoch = self.epoch.wrapping_add(1);
        !self.keyboard
    }
}

#[cfg(test)]
mod tests {
    use super::Hover;
    const A: (&str, usize) = ("menu-row", 0);
    const B: (&str, usize) = ("menu-row", 1);

    #[test]
    fn late_old_leave_does_not_clear_new_row() {
        let mut hover = Hover::default();
        hover.enter(A);
        hover.enter(B);
        assert!(hover.leave(A).is_none());
        assert!(!hover.enter(B));
    }

    #[test]
    fn reentry_invalidates_pending_close() {
        let mut hover = Hover::default();
        hover.enter(A);
        let ticket = hover.leave(A).unwrap();
        hover.enter(B);
        assert!(!hover.expired(ticket));
    }

    #[test]
    fn submenu_crossing_and_return_keep_parent_alive() {
        let mut hover = Hover::default();
        hover.enter(A);
        let ticket = hover.leave(A).unwrap();
        hover.panel(true);
        assert!(!hover.expired(ticket));
        hover.enter(A);
        assert!(hover.panel(false).is_none());
    }

    #[test]
    fn actual_exit_expires_but_keyboard_navigation_does_not() {
        let mut hover = Hover::default();
        hover.enter(A);
        let ticket = hover.leave(A).unwrap();
        assert!(hover.expired(ticket));
        hover.keyboard();
        assert!(!hover.expired(ticket));
        assert!(!hover.exit_window());
    }

    #[test]
    fn native_exit_allows_same_row_to_be_entered_again() {
        let mut hover = Hover::default();
        assert!(hover.enter(A));
        assert!(hover.exit_window());
        assert!(hover.enter(A));
    }

    #[test]
    fn replacing_entries_cancels_old_close_ticket() {
        let mut hover = Hover::default();
        hover.enter(A);
        let ticket = hover.leave(A).unwrap();
        hover.reset();
        assert!(!hover.expired(ticket));
    }

    #[test]
    fn removed_submenu_cannot_keep_another_row_highlighted() {
        let mut hover = Hover::default();
        hover.enter(A);
        hover.panel(true);
        hover.enter(B);
        let ticket = hover.leave(B).unwrap();
        assert!(hover.expired(ticket));
    }
}
