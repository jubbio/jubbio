use super::*;

#[derive(Default)]
pub(super) struct Results {
    pub(super) items: Vec<Sticker>,
    pub(super) recent: Vec<Sticker>,
    pub(super) next: String,
    pub(super) failed: bool,
    pub(super) loading: bool,
    pub(super) columns: usize,
    epoch: u64,
}

impl HomeView {
    pub(super) fn load_recent_klipy(&mut self, cx: &mut Context<Self>) {
        let Some(panel) = self.message_ui.sticker_panel.as_ref() else {
            return;
        };
        let ids = panel
            .recent
            .iter()
            .filter(|id| id.starts_with("klipy:"))
            .map(String::as_str)
            .collect::<Vec<_>>()
            .join(",");
        if ids.is_empty() {
            return;
        }
        let search = panel.search.entity_id();
        self.run_in_background(
            move |api| api.recent_klipy_stickers(&ids),
            move |this, result, cx| {
                if let Some(panel) = this
                    .message_ui
                    .sticker_panel
                    .as_mut()
                    .filter(|p| p.search.entity_id() == search)
                {
                    if let Ok(page) = result {
                        panel.klipy.recent = page.results;
                        cx.notify();
                    }
                }
            },
            cx,
        );
    }

    pub(super) fn request_klipy(&mut self, reset: bool, cx: &mut Context<Self>) {
        let Some(panel) = self.message_ui.sticker_panel.as_mut().filter(|p| p.settings.is_none()) else {
            return;
        };
        let state = &mut panel.klipy;
        if reset {
            state.items.clear();
            state.next.clear();
        } else if state.loading {
            return;
        }
        state.failed = false;
        state.loading = true;
        cx.notify();
        let epoch = crate::navigation::next_request_epoch();
        state.epoch = epoch;
        let query = panel.search.read(cx).text().trim().to_owned();
        if panel.direct || pack_token(&query).is_some() || looks_like_link(&query) {
            state.loading = false;
            return;
        }
        let pos = state.next.clone();
        cx.spawn(async move |this, cx| {
            if reset && !query.is_empty() {
                cx.background_executor()
                    .timer(std::time::Duration::from_millis(300))
                    .await;
            }
            let _ = this.update(cx, |this, cx| {
                if !this
                    .message_ui
                    .sticker_panel
                    .as_ref()
                    .is_some_and(|p| p.klipy.epoch == epoch)
                {
                    return;
                }
                let term = query.clone();
                this.run_in_background(
                    move |api| api.klipy_stickers(&term, &pos),
                    move |this, result, cx| {
                        let Some(panel) = this
                            .message_ui
                            .sticker_panel
                            .as_mut()
                            .filter(|p| p.klipy.epoch == epoch)
                        else {
                            return;
                        };
                        let state = &mut panel.klipy;
                        state.loading = false;
                        match result {
                            Ok(page) => {
                                state.next = if page.next == state.next {
                                    String::new()
                                } else {
                                    page.next
                                };
                                let mut seen: std::collections::HashSet<_> =
                                    state.items.iter().map(|row| row.id.clone()).collect();
                                let before = state.items.len();
                                for mut item in page.results {
                                    if seen.insert(item.id.clone()) {
                                        item.search_query = query.clone();
                                        state.items.push(item);
                                    }
                                }
                                if before == state.items.len() {
                                    state.next.clear();
                                }
                                // Evict entire rows so the visible tiles keep their position.
                                let columns = state.columns.max(1);
                                let dropped = state.items.len().saturating_sub(100).div_ceil(columns);
                                if dropped > 0 {
                                    state.items.drain(..dropped * columns);
                                    let mut offset = panel.scroll.offset();
                                    offset.y = (offset.y + px(dropped as f32 * (TILE_H + GAP))).min(px(0.0));
                                    panel.scroll.set_offset(offset);
                                }
                            }
                            Err(_) => state.failed = true,
                        }
                        cx.notify();
                    },
                    cx,
                );
            });
        })
        .detach();
    }
}
