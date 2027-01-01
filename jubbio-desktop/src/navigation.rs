//! Back / forward history of the title bar (`jubbio-native/src/home_navigation.rs`: `Route`, `History`).
//!
//! A route is what a user click opens: the friends page, a server (with its channel) or a
//! conversation. Entries whose server or conversation is gone are skipped when stepping.
use crate::home::HomeView;
use gpui::Context;

mod entrance;
mod history;
mod message;
#[cfg(test)]
pub(crate) use message::tests::{fixture as suggestion_fixture, response as suggestion_response, MockServer as SuggestionServer};
pub(crate) use entrance::{animations_enabled, RouteMotion};
pub(crate) use history::next_request_epoch;
pub use history::{History, Route};

impl HomeView {
    /// Starts the page entrance on a route change. The web's `PageProgressBar` line is left out on purpose: it makes the
    /// desktop app feel like a website.
    pub(crate) fn follow_route(&mut self) {
        let route = self.active_route();
        if self.nav.shown_route.as_ref() != Some(&route) {
            self.route_motion.navigate(&route);
            self.nav.shown_route = Some(route);
        }
    }

    /// The visible page, shared by history, title bar and sidebar highlights. `selected == None`
    /// only means there is no selected guild; it does not mean that Home/Friends is open.
    pub(crate) fn active_route(&self) -> Route {
        if let Some(state) = &self.server {
            if let Some(guild) = self.data().and_then(|data| data.guilds.get(state.guild)) {
                if let Some(panel) = &state.orientation {
                    return Route::GuildOrientation(guild.id.clone(), panel.guide);
                }
                return Route::Guild(guild.id.clone(), self.primary_channel());
            }
        }
        if self.tasks.is_some() {
            return Route::Tasks;
        }
        if self.feed.is_some() {
            return Route::Feed;
        }
        if self.discover.is_some() {
            return Route::Discover;
        }
        if self.store.is_some() {
            return self
                .store_detail
                .as_ref()
                .map(|state| Route::StoreApp(state.app_id.clone()))
                .unwrap_or(Route::Store);
        }
        if self.nexus_page_open() {
            return Route::Nexus;
        }
        if self.dashboard_is_open() || self.startup_shell() {
            return Route::Home;
        }
        if let Some(dm) = self
            .dm
            .as_ref()
            .and_then(|state| self.data().and_then(|data| data.dms.get(state.index)))
        {
            return Route::Dm(dm.channel_id.clone());
        }
        Route::Friends
    }

    /// Clear unrelated page state in one place. Keep the store list while showing its detail so
    /// returning to it retains the search, filters and scroll position.
    pub(crate) fn prepare_route(&mut self, route: &Route, cx: &mut Context<Self>) {
        self.guild_suggestions.role = None;
        self.nav.message_request = None;
        self.clear_composer_expiry();
        self.reset_composer_autocomplete();
        self.message_ui.composer_mention_here = false;
        self.message_ui.composer_mention_everyone = false;
        self.clear_composer_command();
        self.dismiss_attachment_preview(cx);
        crate::ui::scrollbar::cancel_drag();
        self.member_edit = None;
        self.invalidate_stream_settings();
        if !matches!(route, Route::Feed) {
            crate::video::hide_stream();
        }
        if !matches!(route, Route::Guild(..) | Route::GuildOrientation(..)) {
            self.server = None;
            self.selected = None;
            self.nav.pending_guild = None;
        }
        self.nav.pending_dm = None;
        if !matches!(route, Route::Dm(_)) {
            self.dm = None;
            self.edit_group = None;
        }
        if !matches!(route, Route::Tasks) {
            self.tasks = None;
        }
        if !matches!(route, Route::Feed) {
            self.feed = None;
        }
        if !matches!(route, Route::Home) {
            if self.dashboard_is_open() {
                self.dashboard_save_note(cx);
            }
            self.home_dash = None;
        }
        if !matches!(route, Route::Discover) {
            self.drop_discovery_guest();
            self.discover = None;
        }
        if !matches!(route, Route::Store | Route::StoreApp(_)) {
            self.store = None;
        }
        if !matches!(route, Route::StoreApp(_)) {
            self.store_detail = None;
        }
        if !matches!(route, Route::Nexus) {
            self.nexus = None;
            self.message_ui.nexus_from_upload = false;
            self.message_ui.nexus_embedded = false;
        }
        self.clear_idle_store_oauth_on_navigation();
    }

    fn route_available(&self, route: &Route) -> bool {
        let Some(data) = self.data() else { return false };
        match route {
            Route::Home
            | Route::Friends
            | Route::Tasks
            | Route::Feed
            | Route::Discover
            | Route::Store
            | Route::StoreApp(_)
            | Route::Nexus => true,
            Route::Guild(id, _) | Route::GuildOrientation(id, _) => data.guilds.iter().any(|guild| &guild.id == id),
            Route::Dm(channel) => data.dms.iter().any(|dm| &dm.channel_id == channel),
        }
    }

    pub fn can_go(&self, forward: bool) -> bool {
        (!forward && (self.has_server_preview() || self.discovery_check_open()))
            || self.nav.target(forward, |route| self.route_available(route)).is_some()
    }

    pub(crate) fn return_to_store(&mut self, cx: &mut Context<Self>) {
        if self
            .nav
            .target(false, |route| self.route_available(route))
            .is_some_and(|index| self.nav.entries[index] == Route::Store)
        {
            self.nav_step(false, cx);
        } else {
            self.open_store_by_user(cx);
        }
    }

    /// Steps one entry back or forward and shows it.
    pub fn nav_step(&mut self, forward: bool, cx: &mut Context<Self>) {
        if !forward && self.is_role_preview() {
            self.close_role_preview(cx);
            return;
        }
        if !forward && (self.has_server_preview() || self.discovery_check_open()) {
            self.close_discovery_guest(cx);
            return;
        }
        let Some(index) = self.nav.target(forward, |route| self.route_available(route)) else {
            return;
        };
        let route = self.nav.entries[index].clone();
        self.nav.current = index;
        self.nav.pending_guild = None;
        self.nav.pending_dm = None;
        match route {
            Route::Friends => self.select(None, cx),
            Route::Home => self.open_home(cx),
            Route::Tasks => self.open_tasks(cx),
            Route::Feed => self.open_feed(cx),
            Route::Discover => self.open_discover(cx),
            Route::Store => self.open_store(cx),
            Route::StoreApp(id) => self.show_store_detail(id, cx),
            Route::Nexus => self.open_nexus(cx),
            Route::Guild(id, channel) => {
                let Some(position) = self.data().and_then(|data| data.guilds.iter().position(|g| g.id == id)) else {
                    return;
                };
                if let Some(channel) = channel.as_deref() {
                    if self.server.as_ref().is_some_and(|state| state.guild == position) {
                        if let Some(forum) = self.server.as_mut().and_then(|state| state.forum.as_mut())
                            .filter(|forum| forum.expanded && forum.channel == channel)
                        {
                            forum.expanded = false;
                            cx.notify();
                            return;
                        }
                        if let Some(topic) = self.forum_unread.get(channel).filter(|topic| topic.guild == id).cloned() {
                            self.open_sidebar_thread(topic.forum, topic.post, cx);
                            return;
                        }
                    }
                }
                self.nav.pending_guild = channel.map(|channel| (id, channel));
                self.select(Some(position), cx);
            }
            Route::GuildOrientation(id, guide) => {
                let Some(position) = self.data().and_then(|data| data.guilds.iter().position(|g| g.id == id)) else {
                    return;
                };
                if !self.server.as_ref().is_some_and(|server| server.guild == position) {
                    self.select(Some(position), cx);
                }
                self.open_sidebar_orientation(guide, false, cx);
            }
            Route::Dm(channel) => {
                if let Some(position) = self
                    .data()
                    .and_then(|data| data.dms.iter().position(|dm| dm.channel_id == channel))
                {
                    self.open_dm(position, cx);
                }
            }
        }
        cx.notify();
    }

    /// A click on the rail: a server, or the home button (`None`).
    pub fn select_by_user(&mut self, target: Option<usize>, cx: &mut Context<Self>) {
        // The server that is already open: nothing to open again and nothing to request.
        if target.is_some()
            && self.selected == target
            && self.server.as_ref().is_some_and(|state| Some(state.guild) == target)
        {
            return;
        }
        if target.is_some_and(|index| self.data().and_then(|data| data.guilds.get(index)).is_none()) {
            return;
        }
        self.nav.pending_guild = None;
        self.select(target, cx);
        let route = match target {
            Some(index) => self
                .data()
                .and_then(|data| data.guilds.get(index))
                .map(|guild| Route::Guild(guild.id.clone(), self.server.as_ref().and_then(|s| s.channel.clone()))),
            None => Some(Route::Friends),
        };
        if let Some(route) = route {
            self.nav.record(route);
        }
    }

    /// A click on the sidebar "Tasks" button: shows the tasks page and records the route.
    pub fn open_tasks_by_user(&mut self, cx: &mut Context<Self>) {
        self.open_tasks(cx);
        self.nav.record(Route::Tasks);
    }

    /// A click on the sidebar "Feed" button: shows the live feed page and records the route.
    pub fn open_feed_by_user(&mut self, cx: &mut Context<Self>) {
        self.open_feed(cx);
        self.nav.record(Route::Feed);
    }

    /// A click on the sidebar "Keşfet" button: shows the discover page and records the route.
    pub fn open_discover_by_user(&mut self, cx: &mut Context<Self>) {
        self.open_discover(cx);
        self.nav.record(Route::Discover);
    }

    /// A click on the sidebar "Mağaza" button: shows the store page and records the route.
    pub fn open_store_by_user(&mut self, cx: &mut Context<Self>) {
        self.open_store(cx);
        self.nav.record(Route::Store);
    }

    /// A click on the sidebar "Nexus" button: shows the Nexus subscription page and records it.
    pub fn open_nexus_by_user(&mut self, cx: &mut Context<Self>) {
        self.open_nexus(cx);
        self.nav.record(Route::Nexus);
    }

    /// Opens the available home page and records the route.
    pub fn open_home_by_user(&mut self, cx: &mut Context<Self>) {
        self.open_home(cx);
        self.nav.record(self.active_route());
    }

    /// A click on a conversation.
    pub fn open_dm_by_user(&mut self, index: usize, cx: &mut Context<Self>) {
        self.open_dm(index, cx);
        if let Some(channel) = self
            .data()
            .and_then(|data| data.dms.get(index))
            .map(|dm| dm.channel_id.clone())
        {
            self.nav.record(Route::Dm(channel));
        }
    }

    /// A click on a channel of the open server.
    pub fn open_channel_by_user(&mut self, channel: String, cx: &mut Context<Self>) {
        let target = channel.clone();
        if self.guard_selected_room(&channel, move |this, cx| this.open_channel_by_user(target, cx), cx) { return; }
        if self.is_url_channel(&channel) {
            return;
        }
        self.nav.message_request = None;
        let guild = self
            .server
            .as_ref()
            .and_then(|state| self.data().and_then(|data| data.guilds.get(state.guild)))
            .map(|guild| guild.id.clone());
        self.open_channel(channel.clone(), cx);
        if let Some(guild) = guild {
            self.record_sidebar_onboarding_activity(guild.clone(), &channel, None, cx);
            self.nav.record(Route::Guild(guild, Some(channel)));
        }
    }

    /// A click on a forum channel of the open server (`forum.rs`). Records the same Guild route as
    /// a text channel so back/forward navigation treats it like any other channel.
    pub fn open_forum_channel_by_user(&mut self, channel: String, cx: &mut Context<Self>) {
        let target = channel.clone();
        if self.guard_selected_room(&channel, move |this, cx| this.open_forum_channel_by_user(target, cx), cx) { return; }
        self.nav.message_request = None;
        let guild = self
            .server
            .as_ref()
            .and_then(|state| self.data().and_then(|data| data.guilds.get(state.guild)))
            .map(|guild| guild.id.clone());
        self.open_forum_channel(channel.clone(), cx);
        if let Some(guild) = guild {
            self.nav.record(Route::Guild(guild, Some(channel)));
        }
    }
}
