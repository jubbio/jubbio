use super::*;
use crate::ui::MenuEntry;
use std::time::{Duration, Instant};

#[derive(Default)]
pub(crate) struct Preferences {
    user: i64,
    pub(super) favorites: Vec<Sticker>,
    checked: Option<Instant>,
    busy: bool,
    failed: bool,
}

impl Preferences {
    pub(super) fn saved(&self, id: &str) -> bool {
        self.favorites.iter().any(|row| row.id == id)
    }
}

impl HomeView {
    pub(super) fn ensure_sticker_preferences(&mut self, refresh: bool, cx: &mut Context<Self>) {
        let Some(uid) = self.data().map(|data| data.me.id) else {
            return;
        };
        let state = &mut self.message_ui.sticker_prefs;
        if uid != state.user {
            *state = Preferences {
                user: uid,
                ..Default::default()
            };
        }
        if state.busy
            || state
                .checked
                .is_some_and(|at| !refresh || at.elapsed() < Duration::from_secs(60))
        {
            return;
        }
        state.busy = true;
        self.run_in_background(
            move |api| api.favorite_stickers(),
            move |this, result, cx| {
                let state = &mut this.message_ui.sticker_prefs;
                if state.user != uid {
                    return;
                }
                state.busy = false;
                state.checked = Some(Instant::now());
                state.failed = result.is_err();
                if let Ok(rows) = result {
                    state.favorites = rows;
                }
                cx.notify();
            },
            cx,
        );
    }

    pub(crate) fn sticker_menu_entries(&self, item: &Sticker) -> Vec<MenuEntry> {
        let state = &self.message_ui.sticker_prefs;
        let saved = state.saved(&item.id);
        let mut entries = vec![MenuEntry::item(
            "favorite-sticker",
            tr(if state.failed {
                "stickers.retry"
            } else if saved {
                "stickers.favoriteRemove"
            } else {
                "stickers.favoriteAdd"
            }),
        )
        .icon("icons/solar-heart-bold.svg")
        .disabled(state.busy || (!saved && item.available == Some(false)))];
        if !item.image_url.is_empty() || !item.name.is_empty() {
            entries.push(
                MenuEntry::item("copy-sticker", tr("stickers.copyImage")).icon("icons/solar-copy-bold-duotone.svg"),
            );
        }
        entries
    }

    pub(crate) fn favorite_sticker(&mut self, item: Sticker, cx: &mut Context<Self>) {
        let state = &mut self.message_ui.sticker_prefs;
        if state.busy {
            return;
        }
        if state.failed {
            state.checked = None;
            self.ensure_sticker_preferences(true, cx);
            return;
        }
        let uid = state.user;
        let add = !state.saved(&item.id);
        state.busy = true;
        let row = item.clone();
        self.run_in_background(
            move |api| api.set_favorite_sticker(&row, add),
            move |this, result, cx| {
                let state = &mut this.message_ui.sticker_prefs;
                if state.user != uid {
                    return;
                }
                state.busy = false;
                match result {
                    Ok(()) => {
                        state.favorites.retain(|s| s.id != item.id);
                        if add {
                            state.favorites.insert(0, item);
                        }
                        state.checked = Some(Instant::now());
                    }
                    Err(err) => {
                        let msg = if err.status == Some(409) {
                            "stickers.favoriteFull"
                        } else {
                            "stickers.favoriteError"
                        };
                        this.toast(crate::auth::ToastKind::Error, tr(msg), "", cx);
                    }
                }
                cx.notify();
            },
            cx,
        );
    }
}
