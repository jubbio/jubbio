//! Unread totals of the other saved accounts (React `useAccountUnread`). They are read while the
//! account menu is open, again every 30 seconds, cleared on failure and never stored.
use super::HomeView;
use gpui::{AppContext, Context, Task};
use serde_json::Value;
use std::{collections::HashMap, time::Duration};

const REFRESH: Duration = Duration::from_secs(30);
const TIMEOUT: Duration = Duration::from_secs(7);
/// The server answers for at most this many accounts.
const MAX_ACCOUNTS: usize = 5;
const MAX_SAFE_UNREAD: u64 = 9_007_199_254_740_991;

#[derive(PartialEq)]
struct Key {
    viewer: i64,
    generation: u64,
    ids: Vec<i64>,
}

#[derive(Default)]
pub(super) struct LiveCounts {
    key: Option<Key>,
    values: HashMap<i64, u64>,
    /// Dropped with its key, so an answer for an earlier menu or account never arrives.
    task: Option<Task<()>>,
}

impl LiveCounts {
    /// The caller is the task itself, so it is released rather than cancelled here.
    fn reset(&mut self) {
        self.key = None;
        self.values.clear();
        if let Some(task) = self.task.take() {
            task.detach();
        }
    }

    #[cfg(any(test, debug_assertions))]
    pub(super) fn preview(&mut self, user: i64, count: u64) {
        self.values.insert(user, count);
    }
}

fn read(body: &Value, ids: &[i64]) -> HashMap<i64, u64> {
    ids.iter()
        .filter_map(|id| Some((*id, body["counts"][id.to_string()].as_u64()?)))
        .filter(|(_, count)| (1..=MAX_SAFE_UNREAD).contains(count))
        .collect()
}

#[cfg(not(test))]
fn saved_token(base: &str, user: i64) -> Option<String> {
    crate::store::get_refresh(base, user).ok()
}
#[cfg(test)]
fn saved_token(_: &str, user: i64) -> Option<String> {
    Some(format!("saved-{user}"))
}

fn label(count: u64) -> String {
    crate::i18n::format("profileExtras.unread", &[("count", &count.to_string())])
}

impl HomeView {
    /// Called by the main render pass.
    pub(crate) fn sync_menu_counts(&mut self, visible: bool, cx: &mut Context<Self>) {
        if self.bench.is_some() {
            return;
        }
        let key = self
            .data()
            .filter(|_| visible && self.menu_open && !self.user_menu_state.account_busy)
            .map(|data| Key {
                viewer: data.me.id,
                generation: self.realtime.generation,
                ids: self
                    .user_menu_state
                    .accounts
                    .iter()
                    .map(|account| account.user_id)
                    .filter(|id| *id != data.me.id)
                    .take(MAX_ACCOUNTS)
                    .collect(),
            })
            .filter(|key| !key.ids.is_empty());
        if self.user_menu_state.live_counts.key == key {
            return;
        }
        let task = key.as_ref().zip(self.data()).map(|(key, data)| {
            let session = data.session.clone();
            let ids = key.ids.clone();
            cx.spawn(async move |view, cx| loop {
                let (session, wanted) = (session.clone(), ids.clone());
                let values = cx
                    .background_spawn(async move {
                        let base = session.base();
                        let tokens: Vec<_> = wanted.iter().filter_map(|id| saved_token(&base, *id)).collect();
                        if tokens.is_empty() {
                            return HashMap::new();
                        }
                        crate::app_api::AppApi::for_session(session, 0)
                            .ok()
                            .and_then(|api| api.accounts_unread(&tokens, TIMEOUT))
                            .map(|body| read(&body, &wanted))
                            .unwrap_or_default()
                    })
                    .await;
                let shown = view.update(cx, |view, cx| {
                    view.user_menu_state.live_counts.values = values;
                    cx.notify();
                });
                if shown.is_err() {
                    return;
                }
                cx.background_executor().timer(REFRESH).await;
                // Like a hidden browser tab: stop here, and the first frame after the window
                // comes back starts over. An unfocused window that is still visible keeps going.
                if crate::activity::games::window_hidden() {
                    let _ = view.update(cx, |view, _| view.user_menu_state.live_counts.reset());
                    return;
                }
            })
        });
        self.user_menu_state.live_counts = LiveCounts {
            key,
            values: HashMap::new(),
            task,
        };
    }

    pub(super) fn menu_account_count(&self, account: i64) -> Option<(u64, String)> {
        let count = *self.user_menu_state.live_counts.values.get(&account)?;
        Some((count, label(count)))
    }

    pub(super) fn menu_unread_total(&self) -> Option<(u64, String)> {
        let count = self.user_menu_state.live_counts.values.values().fold(0, |sum: u64, n| sum.saturating_add(*n));
        (count > 0).then(|| (count, label(count)))
    }
}

#[cfg(test)]
#[test]
fn only_positive_safe_counts_of_requested_accounts_are_shown() {
    let body = serde_json::json!({"counts":{"2":7,"3":0,"4":-1,"5":"8","6":MAX_SAFE_UNREAD + 1,"9":4}});
    assert_eq!(read(&body, &[2, 3, 4, 5, 6, 7]), HashMap::from([(2, 7)]));
    assert!(read(&Value::Null, &[2]).is_empty());
}
