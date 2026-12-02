//! One account-scoped favorite list for both message attachments and the GIF picker.
use crate::{home::HomeView, rest::favorite_gifs::{AddFavoriteGifPayload, FavoriteGif}};
use gpui::Context;
use std::collections::HashSet;

#[derive(Default)]
pub(crate) struct Favorites {
    owner: Option<i64>,
    generation: u64,
    loaded: bool,
    loading: bool,
    pub rows: Vec<FavoriteGif>,
    pending: HashSet<String>,
    retry_after: Option<std::time::Instant>,
}

pub(crate) fn id_from_filename(filename: &str) -> Option<String> {
    let (id, ext) = filename.rsplit_once('.')?;
    (!id.is_empty() && ext.eq_ignore_ascii_case("gif")
        && id.bytes().all(|c| c.is_ascii_alphanumeric() || matches!(c, b'_' | b'-')))
        .then(|| id.to_owned())
}

impl HomeView {
    pub(crate) fn ensure_gif_favorites(&mut self, cx: &mut Context<Self>) {
        let Some(owner) = self.data().map(|d| d.me.id) else { return };
        let generation = self.realtime.generation;
        let state = &mut self.message_ui.gif_favorites;
        if state.owner != Some(owner) || state.generation != generation {
            *state = Favorites { owner: Some(owner), generation, ..Default::default() };
        }
        if state.loaded || state.loading || state.retry_after.is_some_and(|at| at > std::time::Instant::now()) { return; }
        state.loading = true;
        self.run_in_background(
            |api| {
                let mut rows = Vec::new();
                let mut page = 1;
                loop {
                    let response = crate::rest::favorite_gifs::get_favorite_gifs(&api, Some(page), Some(100))?;
                    rows.extend(response.data);
                    if !response.has_next { break; }
                    page += 1;
                }
                Ok(rows)
            },
            move |this, result, cx| {
                if this.realtime.generation != generation || this.data().map(|d| d.me.id) != Some(owner) { return; }
                let state = &mut this.message_ui.gif_favorites;
                state.loading = false;
                match result {
                    Ok(rows) => { state.rows = rows; state.loaded = true; state.retry_after = None; }
                    Err(_) => state.retry_after = Some(std::time::Instant::now() + std::time::Duration::from_secs(30)),
                }
                cx.notify();
            }, cx,
        );
    }

    pub(crate) fn toggle_favorite_gif(&mut self, payload: AddFavoriteGifPayload, cx: &mut Context<Self>) {
        let Some(owner) = self.data().map(|d| d.me.id) else { return };
        let state = &mut self.message_ui.gif_favorites;
        // Do not overwrite a pending first load with an optimistic mutation.
        if state.owner != Some(owner) || !state.loaded || !state.pending.insert(payload.gif_id.clone()) { return; }
        let id = payload.gif_id.clone();
        let old = state.rows.iter().position(|f| f.gif_id == id).map(|index| (index, state.rows.remove(index)));
        if old.is_none() {
            state.rows.insert(0, FavoriteGif {
                gif_id: id.clone(), gif_url: payload.gif_url.clone(), preview_url: payload.preview_url.clone(),
                title: payload.title.clone(), width: payload.width, height: payload.height, ..Default::default()
            });
        }
        let remove = old.is_some();
        let sent = id.clone();
        let generation = self.realtime.generation;
        cx.notify();
        self.run_in_background(
            move |api| if remove {
                crate::rest::favorite_gifs::remove_favorite_gif(&api, &sent).map(|_| None)
            } else {
                crate::rest::favorite_gifs::add_favorite_gif(&api, &payload).map(Some)
            },
            move |this, result, cx| {
                if this.realtime.generation != generation || this.data().map(|d| d.me.id) != Some(owner) { return; }
                let state = &mut this.message_ui.gif_favorites;
                state.pending.remove(&id);
                if result.is_err() {
                    state.rows.retain(|row| row.gif_id != id);
                    if let Some((index, row)) = old { state.rows.insert(index.min(state.rows.len()), row); }
                }
                cx.notify();
            }, cx,
        );
    }
}
