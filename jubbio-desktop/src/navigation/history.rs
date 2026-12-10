//! Navigation data independent of the UI and network, including history traversal rules.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Route {
    Friends,
    Home,
    Tasks,
    Feed,
    Discover,
    Store,
    StoreApp(String),
    Nexus,
    Guild(String, Option<String>),
    GuildOrientation(String, bool),
    Dm(String),
}

#[derive(Default)]
pub struct History {
    pub(super) entries: Vec<Route>,
    pub(super) current: usize,
    /// A history destination waiting for this specific guild's channel list.
    pub pending_guild: Option<(String, String)>,
    /// A newly created DM waiting for the refreshed DM list; never consumed by guild loading.
    pub pending_dm: Option<String>,
    pub dm_reload_epoch: u64,
    /// A message destination whose channel or conversation is still being resolved.
    pub(crate) message_request: Option<u64>,
    /// `(channel, message)`: the conversation being opened is opened AT this message, so its loader
    /// fetches the page around it instead of the newest page (see `HomeView::take_jump_on_open`).
    pub(crate) jump_on_open: Option<(String, String)>,
    /// The route the progress line (`PageProgressBar`) last started for, and when.
    pub progress_route: Option<Route>,
    pub progress_at: Option<std::time::Instant>,
}

impl History {
    pub fn starting_at(route: Route) -> Self {
        Self {
            entries: vec![route],
            ..Self::default()
        }
    }

    pub(crate) fn record(&mut self, route: Route) {
        if self.entries.is_empty() {
            self.entries.push(route);
            self.current = 0;
            return;
        }
        match (&self.entries[self.current], &route) {
            (current, new) if current == new => return,
            (Route::Guild(a, None), Route::Guild(b, Some(_))) if a == b => {
                self.entries[self.current] = route;
                return;
            }
            _ => {}
        }
        self.entries.truncate(self.current + 1);
        self.entries.push(route);
        self.current = self.entries.len() - 1;
    }

    pub(crate) fn replace_current(&mut self, route: Route) {
        if self.entries.is_empty() {
            self.record(route);
        } else {
            self.entries[self.current] = route;
        }
    }

    pub fn annotate(&mut self, guild: &str, channel: &str) {
        if let Some(Route::Guild(id, open)) = self.entries.get_mut(self.current) {
            if id == guild {
                *open = Some(channel.to_owned());
            }
        }
    }

    pub fn take_guild_channel(&mut self, guild: &str, exists: impl Fn(&str) -> bool) -> Option<String> {
        if !self.pending_guild.as_ref().is_some_and(|(id, _)| id == guild) {
            return None;
        }
        self.pending_guild
            .take()
            .map(|(_, channel)| channel)
            .filter(|channel| exists(channel))
    }

    pub(crate) fn forget_guild(&mut self, guild: &str) {
        if self.pending_guild.as_ref().is_some_and(|(id, _)| id == guild) {
            self.pending_guild = None;
        }
        let mut index = 0;
        let mut current = self.current;
        self.entries.retain(|route| {
            let removed = matches!(route, Route::Guild(id, _) | Route::GuildOrientation(id, _) if id == guild);
            if removed && index < self.current {
                current -= 1;
            }
            index += 1;
            !removed
        });
        self.current = current.min(self.entries.len().saturating_sub(1));
    }

    pub(super) fn target(&self, forward: bool, available: impl Fn(&Route) -> bool) -> Option<usize> {
        let mut indices = if forward {
            self.current.saturating_add(1)..self.entries.len()
        } else {
            0..self.current
        };
        let ok = |index: &usize| available(&self.entries[*index]);
        if forward {
            indices.find(ok)
        } else {
            indices.rfind(ok)
        }
    }
}

/// Unlike a page-local counter, this does not repeat when a page is closed and reopened.
pub(crate) fn next_request_epoch() -> u64 {
    static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
    NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn store_detail_and_discover_are_distinct_history_destinations() {
        let mut h = History::starting_at(Route::Home);
        h.record(Route::Discover);
        h.record(Route::Store);
        h.record(Route::StoreApp("a".into()));
        h.current = h.target(false, |_| true).unwrap();
        assert_eq!(h.entries[h.current], Route::Store);
        h.current = h.target(false, |_| true).unwrap();
        assert_eq!(h.entries[h.current], Route::Discover);
        h.current = h.target(true, |_| true).unwrap();
        assert_eq!(h.entries[h.current], Route::Store);
        h.current = h.target(true, |_| true).unwrap();
        assert_eq!(h.entries[h.current], Route::StoreApp("a".into()));
    }

    #[test]
    fn revisiting_current_page_preserves_forward_but_new_navigation_truncates_it() {
        let mut h = History::starting_at(Route::Friends);
        h.record(Route::Store);
        h.record(Route::Discover);
        h.current = 1;
        h.record(Route::Store);
        assert_eq!(h.target(true, |_| true), Some(2));
        h.record(Route::Nexus);
        assert_eq!(h.target(true, |_| true), None);
        assert_eq!(h.entries, vec![Route::Friends, Route::Store, Route::Nexus]);
    }

    #[test]
    fn traversal_skips_removed_items_and_empty_history_is_safe() {
        assert!(History::default().target(false, |_| true).is_none());
        assert!(History::default().target(true, |_| true).is_none());
        let mut h = History::starting_at(Route::Friends);
        h.record(Route::Guild("gone".into(), None));
        h.record(Route::Store);
        assert_eq!(h.target(false, |r| !matches!(r, Route::Guild(..))), Some(0));
    }

    #[test]
    fn automatic_channel_selection_updates_same_guild_stop() {
        let mut h = History::starting_at(Route::Friends);
        h.record(Route::Guild("g".into(), None));
        h.annotate("other", "wrong");
        h.annotate("g", "first");
        h.annotate("g", "fallback");
        assert_eq!(h.entries.len(), 2);
        assert_eq!(h.entries[1], Route::Guild("g".into(), Some("fallback".into())));
        assert_ne!(next_request_epoch(), next_request_epoch());
    }

    #[test]
    fn pending_channels_are_scoped_to_their_destination() {
        let mut h = History::default();
        h.pending_dm = Some("dm".into());
        h.pending_guild = Some(("guild".into(), "channel".into()));
        assert_eq!(h.take_guild_channel("other", |_| true), None);
        assert_eq!(h.take_guild_channel("guild", |_| true), Some("channel".into()));
        assert_eq!(h.pending_dm.as_deref(), Some("dm"));
        h.pending_guild = Some(("guild".into(), "removed".into()));
        assert_eq!(h.take_guild_channel("guild", |_| false), None);
        assert!(h.pending_guild.is_none());
    }
}
