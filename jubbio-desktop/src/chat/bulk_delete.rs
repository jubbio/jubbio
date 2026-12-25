//! Multi-message deletion in the active chat, separate from text selection.
mod state;
use state::{Dialog, SELECTION_LIMIT};
pub(super) use state::MessageSelection;

use crate::{
    app_api::Message,
    home::HomeView,
    i18n::{format, tr},
    theme::{alpha, tw, Theme},
    ui::{icon, Button, ButtonVariant, ConfirmDialog},
};
use gpui::{div, prelude::*, px, relative, AnyElement, Context, SharedString};

const TRASH: &str = "icons/solar-trash-bin-trash-bold-duotone.svg";

impl HomeView {
    pub(super) fn can_select_message(&self, message: &Message) -> bool {
        !self.message_ui.read_only
            && !message.id.is_empty()
            && !message.deferred
            && !Self::message_ephemeral(message)
            && !super::expiry::message_expired(message)
            && message.deleted_at.is_none()
            && !self.message_ui.deletes_pending.contains(&message.id)
            && self.message_can_delete(message)
    }

    pub(crate) fn record_selected_delete(&mut self, channel: &str, id: &str) -> bool {
        let bulk = &mut self.message_ui.bulk;
        bulk.scope.as_ref().is_some_and(|(_, active)| active == channel) && bulk.record(id)
    }

    pub(super) fn message_is_selected(&self, message: &Message) -> bool {
        self.selecting_messages() && self.message_ui.bulk.ids.contains(&message.id)
    }

    pub(crate) fn selecting_messages(&self) -> bool {
        !self.message_ui.read_only && !self.message_ui.bulk.ids.is_empty()
    }

    pub(super) fn preview_clear(&mut self, scope: (String, String), ids: Vec<String>) {
        self.sync_message_selection();
        if self.message_ui.bulk.dialog_open() || !self.can_clear_messages(&scope.0, &scope.1) {
            return;
        }
        let bulk = &mut self.message_ui.bulk;
        bulk.scope = Some((Some(scope.0), scope.1));
        bulk.clear = Some(state::ClearPreview {
            generation: self.realtime.generation,
            ids: ids.into_iter().collect(),
        });
        bulk.dialog = Dialog::Confirm;
    }

    pub(crate) fn sync_message_selection(&mut self) {
        let bulk = &self.message_ui.bulk;
        let Some((guild, channel)) = &bulk.scope else { return };
        if bulk.scope != self.open_scope() || !self.can_read_chat_history() {
            self.message_ui.bulk = MessageSelection::default();
            return;
        }
        if let Some(preview) = &bulk.clear {
            if preview.generation != self.realtime.generation
                || !self.can_clear_messages(guild.as_deref().unwrap_or_default(), channel)
            {
                self.message_ui.bulk.cancel_clear();
            }
        }
        let bulk = &self.message_ui.bulk;
        if !bulk.running() && !bulk.ids.is_empty() {
            let valid = self
                .open_rows()
                .unwrap_or_default()
                .iter()
                .filter(|row| bulk.ids.contains(&row.id) && self.can_select_message(row));
            if valid.clone().count() != bulk.ids.len() {
                self.message_ui.bulk.ids = valid.map(|row| row.id.clone()).collect();
            }
        }
        let bulk = &mut self.message_ui.bulk;
        if bulk.anchor.as_ref().is_some_and(|id| !bulk.ids.contains(id)) {
            bulk.anchor = None;
        }
        if bulk.ids.is_empty() && bulk.clear.is_none() && !matches!(bulk.dialog, Dialog::Progress { .. }) {
            *bulk = MessageSelection::default();
        }
    }

    pub(super) fn toggle_message_selection(&mut self, id: &str, extend: bool, cx: &mut Context<Self>) {
        let bulk = &self.message_ui.bulk;
        if bulk.dialog_open() {
            return;
        }
        let Some(rows) = self.open_rows() else { return };
        let Some(end) = rows.iter().position(|row| row.id == id) else { return };
        if !self.can_select_message(&rows[end]) {
            return;
        }
        // Resolve IDs against the current history, including rows outside the viewport.
        let mut ids = bulk.ids.clone();
        let mut anchor = bulk.anchor.clone();
        if !extend && ids.remove(id) {
            if anchor.as_deref() == Some(id) {
                anchor = None;
            }
        } else {
            let start = if extend {
                bulk.anchor.as_ref().and_then(|anchor| rows.iter().position(|row| &row.id == anchor))
                .or_else(|| {
                    // If the last selection was removed, use the closest remaining one.
                    (0..rows.len()).filter(|&i| bulk.ids.contains(&rows[i].id)).min_by_key(|i| i.abs_diff(end))
                }).unwrap_or(end)
            } else {
                end
            };
            // Walk from the anchor towards the click, even for upward selections.
            for offset in 0..=start.abs_diff(end) {
                let row = &rows[if start <= end { start + offset } else { start - offset }];
                if !self.can_select_message(row) { continue; }
                if !ids.contains(&row.id) && ids.len() >= SELECTION_LIMIT { break; }
                ids.insert(row.id.clone());
                anchor = Some(row.id.clone());
            }
        }
        self.message_ui.selection = Default::default();
        self.message_ui.hovered_message = None;
        self.message_ui.bulk.scope = self.open_scope();
        let bulk = &mut self.message_ui.bulk;
        bulk.ids = ids;
        bulk.anchor = anchor;
        cx.notify();
    }

    pub(super) fn dismiss_message_selection(&mut self, cx: &mut Context<Self>) -> bool {
        let bulk = &mut self.message_ui.bulk;
        if bulk.running() {
            return true;
        }
        if bulk.dialog_open() {
            bulk.clear = None;
            bulk.dialog = Dialog::Closed;
        } else if !bulk.ids.is_empty() {
            *bulk = MessageSelection::default();
        } else {
            return false;
        }
        cx.notify();
        true
    }

    fn delete_selected(&mut self, cx: &mut Context<Self>) {
        self.sync_message_selection();
        if !self.message_ui.bulk.dialog_open() { return; }
        let Some(batch) = self.message_ui.bulk.start() else { return };
        let delay = self.message_ui.bulk.tick_delay();
        self.send_delete_batch(batch.clone(), true, cx);
        cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(delay).await;
                let active = this.update(cx, |this, cx| {
                    match this.message_ui.bulk.tick(&batch) {
                        Some(true) => cx.notify(),
                        Some(false) => (),
                        None => return false,
                    }
                    this.message_ui.bulk.running()
                });
                if !matches!(active, Ok(true)) { break; }
            }
        }).detach();
        cx.notify();
    }

    fn send_delete_batch(&mut self, batch: state::Batch, can_retry: bool, cx: &mut Context<Self>) {
        self.sync_message_selection();
        let Some((guild, channel)) = self.open_scope() else { return };
        if !self.message_ui.bulk.current(&batch) { return; }
        let action = if guild.is_some() { crate::moderation_ui::Action::MessageSend } else { crate::moderation_ui::Action::DmSend };
        if !self.guard_moderation(action, guild.as_deref(), cx) {
            self.message_ui.bulk.complete(&batch, None);
            cx.notify();
            return;
        }
        let request = batch.clone();
        let clear = self.message_ui.bulk.clear.is_some();
        self.run_in_background(move |api| api.delete_message_batch(guild.as_deref(), &channel, &request, clear), move |this, result, cx| {
            this.sync_message_selection();
            if !this.message_ui.bulk.current(&batch) { return; }
            if let Err(error) = &result {
                if can_retry && error.status == Some(429) {
                    let delay = error.retry_after.unwrap_or(std::time::Duration::from_secs(1));
                    cx.spawn(async move |this, cx| {
                        cx.background_executor().timer(delay).await;
                        let _ = this.update(cx, |this, cx| this.send_delete_batch(batch, false, cx));
                    }).detach();
                    return;
                }
            }
            let confirmed = result.ok().map(|mut ids| {
                ids.retain(|id| batch.contains(id));
                ids
            });
            this.message_ui.bulk.complete(&batch, confirmed.as_deref());
            if let Some(ids) = confirmed {
                if let Some(rows) = this.open_rows_mut() {
                    rows.retain(|row| !ids.contains(&row.id));
                    for id in &ids {
                        crate::chat::messages::mark_quotes_deleted(rows, id);
                    }
                }
                if this.editing.as_ref().is_some_and(|id| ids.contains(id)) { this.cancel_compose(cx); }
            }
            cx.notify();
        }, cx);
    }

    /// The list caches heights by message ID. Selection must never change the row's
    /// available width, its layout parent or the wrapping of text and replies.
    pub(super) fn message_selection_overlay(&self, message: &Message, cx: &mut Context<Self>) -> Option<AnyElement> {
        if !self.selecting_messages() || !self.can_select_message(message) {
            return None;
        }
        let id = message.id.clone();
        let selected = self.message_ui.bulk.ids.contains(&id);
        let accent = tw::red_500();
        let check = div()
            .debug_selector(|| format!("selection-indicator-{id}"))
            .size(px(14.0))
            .flex_none()
            .rounded_full()
            .border_1()
            .border_color(Theme::text_tertiary())
            .flex()
            .items_center()
            .justify_center()
            .when(selected, |circle| {
                circle
                    .bg(accent)
                    .border_color(accent)
                    .child(icon("icons/lucide-check.svg", 12.0, gpui::white()))
            });
        Some(
            div()
                .debug_selector(|| format!("selection-target-{id}"))
                .id(SharedString::from(format!("select-message-{id}")))
                .press_scale(false)
                .absolute()
                .inset_0()
                .block_mouse_except_scroll()
                .when(selected || self.message_ui.bulk.ids.len() < SELECTION_LIMIT, |target| target.cursor_pointer())
                .flex()
                .justify_end()
                .pr(px(12.0))
                .when(selected, |target| target.bg(alpha(accent, 0.15)))
                .hover(move |style| style.bg(if selected { alpha(accent, 0.2) } else { alpha(Theme::interactive_hover(), 0.6) }))
                .child(div().h_full().max_h(px(34.0)).flex().items_center().child(check))
                .on_mouse_down(gpui::MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .on_click(cx.listener(move |this, event: &gpui::ClickEvent, _, cx| {
                    cx.stop_propagation();
                    this.toggle_message_selection(&id, event.modifiers().shift, cx);
                }))
                .into_any_element(),
        )
    }

    pub(crate) fn message_selection_header(&self, inset: bool, cx: &mut Context<Self>) -> AnyElement {
        let count = self.message_ui.bulk.ids.len().to_string();
        div()
            .id("message-selection-header")
            .debug_selector(|| "message-selection-header".into())
            .h(px(57.0))
            .when(inset, |bar| bar.mx(px(12.0)).mt(px(12.0)).rounded(px(8.0)))
            .when(!inset, |bar| bar.border_b_1().border_color(Theme::border_subtle()))
            .px(px(12.0))
            .flex_none()
            .flex()
            .items_center()
            .gap(px(8.0))
            .bg(Theme::surface_raised())
            .text_size(px(14.0))
            .text_color(Theme::text_primary())
            .child(
                Button::icon_only("cancel-selection", "icons/lucide-x.svg")
                    .variant(ButtonVariant::Ghost)
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.dismiss_message_selection(cx);
                    })),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .child(format("chat.messagesSelected", &[("count", &count), ("limit", &SELECTION_LIMIT.to_string())])),
            )
            .child(
                Button::new("delete-selected", tr("chat.deleteSelected"))
                    .icon(TRASH)
                    .variant(ButtonVariant::Destructive)
                    .on_click(cx.listener(|this, _, _, cx| {
                        if !this.message_ui.bulk.dialog_open() {
                            this.message_ui.bulk.dialog = Dialog::Confirm;
                            cx.notify();
                        }
                    })),
            )
            .into_any_element()
    }

    pub(super) fn bulk_delete_layer(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let bulk = &self.message_ui.bulk;
        let running = bulk.running();
        let close_only = !running && bulk.targets().is_empty();
        let dialog = match &bulk.dialog {
            Dialog::Closed => return None,
            Dialog::Confirm => ConfirmDialog::new("bulk-delete", tr("chat.bulkDeleteTitle"))
                .danger()
                .icon(TRASH)
                .subtitle(tr("chat.deleteIrreversible"))
                .description(format(
                    "chat.bulkDeleteConfirm",
                    &[("count", &bulk.targets().len().to_string())],
                ))
                .confirm_label(tr("common.delete")),
            Dialog::Progress { total, shown: deleted, .. } => {
                let title = if running {
                    "chat.bulkDeleting"
                } else if deleted == total {
                    "chat.bulkDeleted"
                } else {
                    "chat.bulkDeleteFailed"
                };
                let label = format(
                    "chat.bulkDeleteProgress",
                    &[("deleted", &deleted.to_string()), ("total", &total.to_string())],
                );
                let bar = div()
                    .w_full()
                    .h(px(6.0))
                    .rounded_full()
                    .overflow_hidden()
                    .bg(Theme::surface_inset())
                    .child(
                        div()
                            .h_full()
                            .w(relative(*deleted as f32 / *total as f32))
                            .bg(Theme::accent_primary()),
                    );
                let dialog = ConfirmDialog::new("bulk-delete", tr(title))
                    .description(label)
                    .body(bar)
                    .loading(running)
                    .confirm_disabled(running)
                    .cancel_disabled(running)
                    .show_close(!running)
                    .show_cancel(!close_only)
                    .cancel_label(tr(if running { "common.cancel" } else { "common.close" }))
                    .confirm_label(tr(if close_only { "common.close" } else { "common.retry" }));
                if deleted == total {
                    dialog.icon("icons/lucide-check.svg")
                } else {
                    dialog.icon(TRASH).danger()
                }
            }
        };
        let dismiss = cx.entity();
        Some(
            dialog
                .on_dismiss(move |_, cx| {
                    dismiss.update(cx, |this, cx| {
                        this.dismiss_message_selection(cx);
                    })
                })
                .on_cancel(cx.listener(|this, _, _, cx| {
                    this.dismiss_message_selection(cx);
                }))
                .on_confirm(cx.listener(move |this, _, _, cx| {
                    if close_only {
                        this.dismiss_message_selection(cx);
                    } else if !this.message_ui.bulk.running() {
                        this.delete_selected(cx);
                    }
                }))
                .into_any_element(),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::{size, ListOffset, Modifiers, TestAppContext};

    #[gpui::test]
    fn clear_uses_the_full_preview_and_retries_only_its_remaining_ids(cx: &mut TestAppContext) {
        cx.update(|cx| {
            jubbio_ui::init(cx);
            crate::input::bind_keys(cx);
        });
        let (view, cx) = cx.add_window_view(|_, cx| {
            let mut home = HomeView::create(cx, false);
            home.bench_start("chat-history".into(), cx);
            home.bench = None;
            home
        });
        view.update(cx, |home, cx| {
            let (guild, channel) = home.open_scope().unwrap();
            let guild = guild.unwrap();
            home.message_ui.permission_cache = Some((guild.clone(), 0, true));
            home.toggle_message_selection("5", false, cx);
            let ids = (1000..1100).map(|id| id.to_string()).collect();
            home.preview_clear((guild.clone(), channel.clone()), ids);
            home.sync_message_selection();
            let bulk = &mut home.message_ui.bulk;
            assert!(matches!(bulk.dialog, Dialog::Confirm));
            let batch = bulk.start().unwrap();
            assert_eq!(batch.len(), 100);
            assert!(!batch.iter().any(|id| id == "5"));
            bulk.complete(&batch, Some(&batch[..99]));
            for _ in 0..99 { bulk.tick(&batch); }
            let retry = bulk.start().unwrap();
            assert_eq!(retry.as_ref(), &["1099"]);
            assert!(bulk.clear.is_some());
            bulk.complete(&retry, Some(&retry));
            bulk.tick(&retry);
            assert!(bulk.targets().is_empty());
            home.dismiss_message_selection(cx);
            assert!(home.message_ui.bulk.ids.contains("5"));
            assert!(home.message_ui.bulk.clear.is_none());

            home.preview_clear((guild, channel), vec!["1200".into()]);
            home.realtime.generation += 1;
            home.sync_message_selection();
            assert!(home.bulk_delete_layer(cx).is_none());
        });
    }

    #[gpui::test]
    fn bulk_delete_shift_click_caps_selection_in_both_directions(cx: &mut TestAppContext) {
        cx.update(|cx| {
            jubbio_ui::init(cx);
            crate::input::bind_keys(cx);
        });
        let (view, cx) = cx.add_window_view(|_, cx| {
            let mut home = HomeView::create(cx, false);
            home.bench_start("chat-history".into(), cx);
            home.bench = None;
            let rows = home.open_rows_mut().unwrap();
            rows[83].flags |= 64;
            rows[87].deferred = true;
            rows[100].expires_at = Some("2000-01-01T00:00:00Z".into());
            home
        });
        cx.simulate_resize(size(px(1280.0), px(960.0)));
        cx.update(|window, cx| window.draw(cx).clear());
        view.update(cx, |home, cx| home.toggle_message_selection("5", false, cx));
        let list = view.read_with(cx, |home, _| home.server.as_ref().unwrap().messages_list.clone());
        list.scroll_to_bottom();
        cx.run_until_parked();
        cx.update(|window, cx| window.draw(cx).clear());
        assert!(cx.debug_bounds("selection-target-5").is_none());
        let target = cx.debug_bounds("selection-indicator-495").unwrap();
        let viewport = list.viewport_bounds();
        assert!(viewport.contains(&target.center()), "{target:?} outside {viewport:?}");
        cx.simulate_mouse_move(target.center(), None, Modifiers::shift());
        cx.simulate_mouse_down(target.center(), gpui::MouseButton::Left, Modifiers::shift());
        assert_eq!(cx.debug_bounds("selection-indicator-495"), Some(target));
        cx.simulate_mouse_up(target.center(), gpui::MouseButton::Left, Modifiers::shift());
        view.read_with(cx, |home, _| {
            let ids = &home.message_ui.bulk.ids;
            assert_eq!(ids.len(), SELECTION_LIMIT);
            assert!(!ids.contains("495"));
            for id in 5..=107 {
                assert_eq!(ids.contains(&id.to_string()), ![83, 87, 100].contains(&id));
            }
        });
        view.update(cx, |home, cx| {
            home.toggle_message_selection("499", false, cx);
            assert!(!home.message_ui.bulk.ids.contains("499"));
            home.toggle_message_selection("5", false, cx);
            home.toggle_message_selection("499", false, cx);
            assert!(home.message_ui.bulk.ids.contains("499"));
            home.dismiss_message_selection(cx);
            home.toggle_message_selection("499", false, cx);
            home.toggle_message_selection("5", true, cx);
            assert_eq!(home.message_ui.bulk.ids.len(), SELECTION_LIMIT);
            assert!(home.message_ui.bulk.ids.contains("400"));
            assert!(!home.message_ui.bulk.ids.contains("399"));
            home.dismiss_message_selection(cx);
            home.toggle_message_selection("495", false, cx);
        });
        cx.update(|window, cx| window.draw(cx).clear());

        // A normal click starts a new range without clearing earlier selections.
        let last = cx.debug_bounds("selection-target-499").unwrap();
        cx.simulate_click(last.center(), Modifiers::none());
        cx.simulate_click(target.center(), Modifiers::shift());
        view.read_with(cx, |home, _| {
            let ids = &home.message_ui.bulk.ids;
            assert_eq!(ids.len(), 5);
            assert!(ids.contains("495") && ids.contains("497") && ids.contains("499"));
        });
        cx.simulate_click(target.center(), Modifiers::none());
        view.read_with(cx, |home, _| assert!(!home.message_ui.bulk.ids.contains("495")));

        // With the last anchor deselected, Shift-clicking the row uses the closest selection.
        view.update(cx, |home, cx| {
            home.dismiss_message_selection(cx);
            for id in ["5", "409", "411", "411"] {
                home.toggle_message_selection(id, false, cx);
            }
        });
        cx.simulate_resize(size(px(1060.0), px(750.0)));
        list.scroll_to_bottom();
        cx.run_until_parked();
        cx.update(|window, cx| window.draw(cx).clear());
        let row = cx.debug_bounds("selection-target-495").unwrap();
        let viewport = list.viewport_bounds();
        // At this width the row wraps and its top can be clipped by the viewport.
        let visible = row.intersect(&viewport);
        assert!(visible.size.height > px(0.0), "{row:?} outside {viewport:?}");
        cx.simulate_click(visible.center(), Modifiers::shift());
        view.read_with(cx, |home, _| {
            let ids = &home.message_ui.bulk.ids;
            assert!(ids.contains("495"), "Shift click missed {row:?} in {viewport:?}");
            assert!(ids.contains("5") && !ids.contains("408") && ids.contains("410"));
            assert_eq!(ids.len(), 88);
        });
    }

    #[gpui::test]
    fn selection_preserves_the_chat_viewport_and_row_heights_while_scrolling(cx: &mut TestAppContext) {
        cx.update(|cx| {
            jubbio_ui::init(cx);
            crate::input::bind_keys(cx);
        });
        let (view, cx) = cx.add_window_view(|_, cx| {
            let mut home = HomeView::create(cx, false);
            home.bench_start("chat-history".into(), cx);
            home.bench = None;
            for row in home.open_rows_mut().unwrap().iter_mut().step_by(4) {
                row.reply_to = Some(serde_json::json!({
                    "id":"23", "content":"A quoted message", "author":{"id":1,"username":"Test"}
                }));
            }
            home
        });
        cx.simulate_resize(size(px(1060.0), px(750.0)));
        cx.update(|window, cx| window.draw(cx).clear());
        let list = view.read_with(cx, |home, _| home.server.as_ref().unwrap().messages_list.clone());
        let viewport = list.viewport_bounds();
        assert!(viewport.size.height > px(250.0));
        let samples = [12, 25, 60, 100];
        let mut normal = Vec::new();
        for selecting in [false, true] {
            if selecting {
                view.update(cx, |home, cx| home.toggle_message_selection("499", false, cx));
                list.scroll_to_bottom();
                cx.update(|window, cx| window.draw(cx).clear());
                let target = cx.debug_bounds("selection-target-499").expect("selected row");
                let dot = cx.debug_bounds("selection-indicator-499").expect("selection indicator");
                assert_eq!(target.right() - dot.right(), px(12.0));
                assert_eq!(dot.top() - target.top(), px(10.0));
            }
            for (i, distance) in samples.into_iter().enumerate() {
                let start = list.item_count() - distance;
                list.scroll_to(ListOffset {
                    item_ix: start,
                    offset_in_item: px(0.0),
                });
                cx.update(|window, cx| window.draw(cx).clear());
                assert_eq!(list.viewport_bounds(), viewport);
                assert_eq!(cx.debug_bounds("message-selection-header").is_some(), selecting);
                let mut heights = Vec::new();
                for ix in start..list.item_count() {
                    let bounds = list.bounds_for_item(ix).expect("every visible row is measured");
                    heights.push(bounds.size.height);
                    if bounds.bottom() >= viewport.bottom() {
                        break;
                    }
                }
                if selecting {
                    assert_eq!(heights, normal[i], "changed row sizes at {start}");
                } else {
                    normal.push(heights);
                }
            }
        }
    }
}
