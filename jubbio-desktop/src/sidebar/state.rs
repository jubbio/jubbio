use super::*;
use crate::app_api::FriendSuggestion;
use crate::home::Fetch;
use crate::rest::{companion::CompanionState, referrals::ReferralSummary};
use std::{collections::HashSet, time::{Duration, Instant}};

#[derive(Default)]
pub(crate) struct State {
    owner: Option<i64>,
    generation: u64,
    loading: bool,
    updated: Option<Instant>,
    suggestions_requested: bool,
    pub suggestions: Vec<FriendSuggestion>,
    summary: Option<ReferralSummary>,
    companion: Option<CompanionState>,
    seen: Vec<String>,
    /// Raised by the suggestions carousel while a drag moves it (its slides ignore the click that ends it).
    pub dragged: std::rc::Rc<std::cell::Cell<bool>>,
    pub pending: HashSet<i64>,
    refresh: Option<gpui::Task<()>>,
}

#[derive(Default, serde::Serialize, serde::Deserialize)]
pub(crate) struct CachedSidebar {
    pub(super) suggestions: Vec<FriendSuggestion>,
    #[serde(default)]
    seen: Vec<String>,
    summary: Option<ReferralSummary>,
    companion: Option<CompanionState>,
}

impl State {
    pub(crate) fn cached(&self) -> CachedSidebar {
        CachedSidebar {
            suggestions: self.suggestions.clone(),
            seen: self.seen.clone(),
            summary: self.summary.clone(),
            companion: self.companion.clone(),
        }
    }

    pub(crate) fn restore(owner: i64, cache: CachedSidebar) -> Self {
        Self { owner: Some(owner), suggestions: cache.suggestions, summary: cache.summary, seen: cache.seen,
            companion: cache.companion, ..Default::default() }
    }
}

fn revisions(summary: &ReferralSummary) -> Vec<String> {
    let mut ids: Vec<_> = summary.daily_tasks.iter().flatten().filter(|task| task.eligible && !task.claimed)
        .map(|task| format!("{}:{}", serde_json::to_value(&task.id).ok().and_then(|v| v.as_str().map(str::to_owned)).unwrap_or_default(), task.day)).collect();
    if !summary.code.is_empty() && summary.rules.points_per_invite > 0 { ids.push("invite-friends:2".to_owned()); }
    ids
}

impl HomeView {
    /// All wallet readers publish into the same account-scoped sidebar cache.
    pub(crate) fn publish_sidebar_wallet(&mut self, summary: ReferralSummary) {
        if self.home_sidebar.owner == self.data().map(|data| data.me.id)
            && self.home_sidebar.generation == self.realtime.generation {
            self.home_sidebar.summary = Some(summary);
            self.home_sidebar.updated = Some(Instant::now());
        }
    }

    pub(super) fn show_sidebar_suggestions(&self) -> bool {
        self.display_me().is_none_or(|me| crate::home_data::show_friend_suggestions(&me.settings))
    }

    pub(super) fn ensure_sidebar_data(&mut self, cx: &mut Context<Self>) {
        let Some(owner) = self.data().map(|d| d.me.id) else { return };
        let generation = self.realtime.generation;
        let suggestions = self.show_sidebar_suggestions();
        if self.home_sidebar.owner != Some(owner) || self.home_sidebar.generation != generation || self.home_sidebar.refresh.is_none() {
            let old = std::mem::take(&mut self.home_sidebar);
            let cached = if old.owner == Some(owner) {
                CachedSidebar { suggestions: old.suggestions, summary: old.summary, companion: old.companion, seen: old.seen }
            } else {
                CachedSidebar::default()
            };
            self.home_sidebar = State { generation, seen: crate::store::sidebar_tasks_seen(owner), ..State::restore(owner, cached) };
            self.home_sidebar.refresh = Some(cx.spawn(async move |this, cx| loop {
                cx.background_executor().timer(Duration::from_secs(60)).await;
                let keep = this.update(cx, |this, cx| {
                    if this.realtime.generation != generation || this.data().map(|d| d.me.id) != Some(owner) { return false; }
                    if !matches!(this.active_route(), crate::navigation::Route::Guild(..) | crate::navigation::Route::GuildOrientation(..)) { this.ensure_sidebar_data(cx); }
                    true
                }).unwrap_or(false);
                if !keep { break; }
            }));
        }
        if !suggestions { self.home_sidebar.suggestions_requested = false; }
        if self.active_route() == crate::navigation::Route::Tasks {
            self.mark_sidebar_tasks_seen();
        }
        // The open wallet owns its refresh; avoid a second request from the sidebar timer.
        if self.settings.as_ref().is_some_and(|s| s.active == crate::user_settings::Tab::Referrals) { return; }
        let load_suggestions = suggestions && !self.home_sidebar.suggestions_requested;
        if self.home_sidebar.loading || (!load_suggestions && self.home_sidebar.updated.is_some_and(|at| at.elapsed() < Duration::from_secs(60))) { return; }
        let load_companion = self.home_sidebar.companion.is_none() || self.home_sidebar.updated.is_none();
        self.home_sidebar.loading = true;
        self.home_sidebar.updated = Some(Instant::now());
        self.home_sidebar.suggestions_requested |= load_suggestions;
        self.run_in_background(
            move |api| Ok((
                load_suggestions.then(|| api.friend_suggestions().ok()).flatten(),
                crate::rest::referrals::summary(&api).ok(),
                load_companion.then(|| crate::rest::companion::get_companion(&api).ok()).flatten(),
            )),
            move |this, result, cx| {
                if this.realtime.generation != generation || this.data().map(|d| d.me.id) != Some(owner) { return; }
                let had_new_tasks = this.sidebar_new_tasks();
                let mut suggestions_changed = false;
                this.home_sidebar.loading = false;
                if let Ok((suggestions, summary, companion)) = result {
                    if let Some(suggestions) = suggestions {
                        suggestions_changed = this.show_sidebar_suggestions()
                            && this.home_sidebar.suggestions != suggestions.suggestions;
                        crate::startup::reconcile(&mut this.home_sidebar.suggestions, suggestions.suggestions, |row| row.user_id);
                    }
                    if let Some(summary) = summary {
                        if let Some(settings) = this.settings.as_mut().filter(|settings| settings.active != crate::user_settings::Tab::Referrals) {
                            settings.referral = Some(Fetch::Ready(summary.clone()));
                            settings.referral_error = None;
                        }
                        this.home_sidebar.summary = Some(summary);
                    }
                    if let Some(companion) = companion { this.home_sidebar.companion = Some(companion); }
                    this.schedule_startup_save(cx);
                }
                if this.active_route() == crate::navigation::Route::Tasks { this.mark_sidebar_tasks_seen(); }
                if suggestions_changed || had_new_tasks != this.sidebar_new_tasks() {
                    this.invalidate_dm_sidebar(cx);
                }
            }, cx,
        );
    }

    pub(super) fn sidebar_new_tasks(&self) -> bool {
        let (summary, seen) = match self.display_sidebar() {
            Some(cache) => (&cache.summary, &cache.seen),
            None => (&self.home_sidebar.summary, &self.home_sidebar.seen),
        };
        summary.as_ref().is_some_and(|s| revisions(s).iter().any(|id| !seen.contains(id)))
    }

    pub(crate) fn cached_sidebar_tasks(&self) -> Option<ReferralSummary> {
        if self.data().map(|data| data.me.id) != self.home_sidebar.owner
            || self.home_sidebar.generation != self.realtime.generation
            || !self.home_sidebar.updated.is_some_and(|at| at.elapsed() < Duration::from_secs(60)) { return None; }
        self.home_sidebar.summary.clone()
    }

    fn mark_sidebar_tasks_seen(&mut self) {
        let Some(summary) = self.home_sidebar.summary.as_ref() else { return };
        let before = self.home_sidebar.seen.len();
        for id in revisions(summary) { if !self.home_sidebar.seen.contains(&id) { self.home_sidebar.seen.push(id); } }
        if self.home_sidebar.seen.len() != before {
            if self.home_sidebar.seen.len() > 100 { self.home_sidebar.seen.drain(..self.home_sidebar.seen.len()-100); }
            if let Some(owner) = self.home_sidebar.owner { crate::store::save_sidebar_tasks_seen(owner, &self.home_sidebar.seen); }
        }
    }


    pub(super) fn suggestion_action(&mut self, suggestion: FriendSuggestion, cx: &mut Context<Self>) {
        let user = suggestion.user_id;
        if self.stores.blocked_users.contains_key(&user.to_string()) { return; }
        let request = self.request_id_for(user, false);
        if request.is_none() && !self.guard_moderation(crate::moderation_ui::Action::FriendRequest, None, cx) { return; }
        if !self.home_sidebar.pending.insert(user) { return; }
        let cancel = request.is_some();
        let canceled_request = request.clone();
        let revision = self.stores.friendship_revision.clone();
        let meta = suggestion.user_metadata.clone();
        self.run_in_background(
            move |api| if let Some(request) = request { api.cancel_friend_request(&request) } else { api.send_friend_request(&meta.username) },
            move |this, result, cx| {
                this.home_sidebar.pending.remove(&user);
                if let Ok(response) = result {
                    if cancel {
                        if this.request_id_for(user, false) == canceled_request { this.stores.outgoing_requests.remove(&user.to_string()); }
                    }
                    else {
                        let request_id = response.request_id.or_else(|| response.request.as_ref().map(|r| r.id.clone()));
                        // The socket remains authoritative; seed the same request shape immediately.
                        if this.stores.friendship_revision == revision && !this.stores.outgoing_requests.contains_key(&user.to_string()) {
                            this.stores.outgoing_requests.insert(user.to_string(), serde_json::json!({
                                "user_id": user, "id": user, "request_id": request_id,
                                "username": suggestion.user_metadata.username, "display_name": suggestion.user_metadata.display_name,
                                "avatar_url": suggestion.user_metadata.avatar_url,
                            }));
                        }
                    }
                }
                cx.notify();
            }, cx,
        );
        cx.notify();
    }
}
