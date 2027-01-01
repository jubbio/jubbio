use super::model::{key_match, KEYS};
use crate::{home::HomeView, i18n::tr, inbox::Item, theme::Theme};
use gpui::{div, prelude::*, px, AnyElement, Context};
use serde_json::Value;

#[derive(Default)]
pub(super) struct Preferences {
    loaded: Option<i64>,
    current: usize,
    mark_generation: u64,
    marking: std::collections::HashSet<String>,
}

impl Preferences {
    fn begin_mark(&mut self, generation: u64, channel: &str) -> bool {
        // run_in_background deliberately discards completions from an old
        // gateway. They can no longer release their own in-flight entries.
        if self.mark_generation != generation {
            self.marking.clear();
            self.mark_generation = generation;
        }
        self.marking.insert(channel.to_owned())
    }
}

#[test]
fn reconnect_releases_in_flight_read_marks_without_changing_the_binding() {
    let mut read = Preferences { current: 2, ..Default::default() };
    assert!(read.begin_mark(1, "a"));
    assert!(!read.begin_mark(1, "a"));
    assert!(read.begin_mark(1, "b"));
    assert!(read.begin_mark(2, "a"));
    assert!(!read.marking.contains("b"));
    assert_eq!(read.current, 2);
}

#[derive(Default)]
pub(crate) struct Mentions {
    pub rows: Vec<Item>,
    pub all: bool,
    pub busy: bool,
    pub failed: bool,
    pub cursor: Option<String>,
    // A page may finish after local reads and gateway deletions. Merge those
    // changes with just this request, without changing the main inbox badge.
    pub read_channels: std::collections::HashSet<String>,
    pub deleted: std::collections::HashSet<String>,
    request: u64,
}

impl Mentions {
    pub(crate) fn invalidate(&mut self) {
        self.rows.clear();
        self.read_channels.clear();
        self.deleted.clear();
        self.cursor = None;
        self.request = crate::navigation::next_request_epoch();
        self.busy = false;
        self.failed = false;
    }
}

#[derive(serde::Deserialize)]
struct Page {
    mentions: Vec<Value>,
    next_cursor: Option<String>,
}

fn preference_path(user: i64) -> Option<std::path::PathBuf> {
    let draft = crate::store::drafts_path(&crate::api::base_url(), user)?;
    let name = draft.file_name()?.to_str()?.replace("-drafts-", "-read-key-");
    Some(draft.with_file_name(name))
}

impl HomeView {
    /// Seed the per-account preference in memory. UI tests never touch the
    /// machine's stored key binding.
    #[cfg(any(test, debug_assertions))]
    pub(crate) fn seed_read_shortcut_for_test(&mut self, key: &str) {
        let user = self.data().expect("read shortcut test session").me.id;
        let pref = &mut self.message_ui.tools.read;
        pref.loaded = Some(user);
        pref.current = KEYS.iter().position(|value| *value == key).expect("known read shortcut");
    }

    #[cfg(test)]
    pub(crate) fn seed_attachment_preview_for_test(&mut self, channel: &str) {
        self.message_ui.attachment_preview = Some((channel.to_owned(), 0));
    }

    fn read_key(&mut self) -> usize {
        let Some(user) = self.data().map(|d| d.me.id) else {
            return 3;
        };
        let pref = &mut self.message_ui.tools.read;
        if pref.loaded != Some(user) {
            pref.loaded = Some(user);
            pref.marking.clear();
            pref.current = preference_path(user)
                .and_then(|p| std::fs::read(p).ok())
                .and_then(|bytes| serde_json::from_slice::<String>(&bytes).ok())
                .and_then(|s| KEYS.iter().position(|key| *key == s))
                .unwrap_or(0);
        }
        pref.current
    }

    pub(crate) fn read_shortcut_row(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let active = self.read_key();
        let mut keys = div().flex().flex_wrap().gap(px(4.));
        for (index, key) in KEYS.into_iter().enumerate() {
            keys = keys.child(
                div()
                    .id(("read-shortcut", index))
                    .cursor_pointer()
                    .rounded(px(7.))
                    .px(px(8.))
                    .py(px(6.))
                    .text_size(px(12.))
                    .bg(Theme::surface_inset())
                    .hover(|s| s.bg(Theme::interactive_hover()))
                    .when(active == index, |s| {
                        s.bg(Theme::accent_subtle()).text_color(Theme::accent_primary_text())
                    })
                    .child(if key == "off" { tr("messageTools.off") } else { key })
                    .on_click(cx.listener(move |view, _, _, cx| {
                        let Some(user) = view.data().map(|d| d.me.id) else {
                            return;
                        };
                        let saved = preference_path(user)
                            .is_some_and(|path| crate::store::write_local_json(&path, &key).is_ok());
                        if saved {
                            view.message_ui.tools.read.current = index;
                        } else {
                            view.toast(crate::auth::ToastKind::Error, tr("messageTools.saveFailed"), "", cx);
                        }
                        cx.notify();
                    })),
            );
        }
        div()
            .px(px(12.))
            .py(px(9.))
            .flex()
            .flex_col()
            .gap(px(7.))
            .text_size(px(13.))
            .text_color(Theme::text_secondary())
            .child(tr("messageTools.markChannel"))
            .child(keys)
            .into_any_element()
    }

    pub(crate) fn mark_active_chat(&mut self, event: &gpui::KeyDownEvent, cx: &mut Context<Self>) -> bool {
        let m = event.keystroke.modifiers;
        if !m.shift
            || m.control
            || m.platform
            || event.is_held
            || self.settings.is_some()
            || self.server_settings.is_some()
            || self.inbox.open
            || self.message_ui.read_only
            || self.open_menu.is_some()
            || self.message_ui.emoji_picker.is_some()
            || self.selecting_messages()
            || self.start_chat.is_some()
            || self.gallery.is_some()
            || self.profile_modal.is_some()
            || self.invite_modal.is_some()
            || self.message_thread_modal_open()
            || self.message_ui.poll_creator.is_some()
            || self.message_ui.poll_details.is_some()
            || self.message_ui.delete_confirmation.is_some()
            || self.message_ui.attachment_preview.is_some()
            || self.message_pins.open
            || self.server.as_ref().is_some_and(|s| s.orientation.is_some())
            || self.open_rows().is_none()
            || !self.can_read_chat_history()
            || !key_match(
                self.read_key(),
                &event.keystroke.key,
                m.alt,
                m.shift,
                m.control || m.platform,
                event.is_held,
            )
        {
            return false;
        }
        let Some((guild, channel)) = self.open_scope() else {
            return false;
        };
        if !self.message_ui.tools.read.begin_mark(self.realtime.generation, &channel) {
            return true;
        }
        let checkpoint = self.unread.begin_read(&channel);
        let target = channel.clone();
        self.run_in_background(
            move |api| {
                if let Some(guild) = guild {
                    let ack = crate::rest::unread::acknowledge_guild_channels(&api, &guild, &[target])?;
                    Ok((ack.success, 0, 0, None))
                } else {
                    let ack = crate::rest::unread::acknowledge_dm_message(&api, &target, None)?;
                    Ok((
                        ack.success,
                        ack.unread_count.unwrap_or(0).max(0) as u64,
                        ack.mention_count.unwrap_or(0).max(0) as u64,
                        ack.last_read_message_id,
                    ))
                }
            },
            move |view, result, cx| {
                view.message_ui.tools.read.marking.remove(&channel);
                if let Ok((true, unread, mentions, marker)) = result {
                    view.unread.finish_read(&channel, checkpoint, unread, mentions);
                    if let Some(marker) = marker {
                        if let Some(dm) = view
                            .data_mut()
                            .and_then(|d| d.dms.iter_mut().find(|d| d.channel_id == channel))
                        {
                            if dm
                                .last_read_message_id
                                .as_ref()
                                .is_none_or(|old| old.parse::<u64>().ok() <= marker.parse::<u64>().ok())
                            {
                                dm.last_read_message_id = Some(marker);
                            }
                        }
                    }
                    if view.unread.channel(&channel).unread == 0 {
                        view.stores.clear_new_message_marker(&channel);
                        view.inbox_clear_channel(&channel);
                        view.inbox_invalidate(cx);
                    }
                    view.toast(crate::auth::ToastKind::Success, tr("messageTools.marked"), "", cx);
                } else {
                    view.unread.rollback_read(&channel, checkpoint);
                    view.toast(crate::auth::ToastKind::Error, tr("messageTools.markFailed"), "", cx);
                }
                cx.notify();
            },
            cx,
        );
        cx.notify();
        true
    }

    pub(crate) fn mention_filters(&self, cx: &mut Context<Self>) -> AnyElement {
        let mut row = div().flex().flex_none().min_w_0().gap(px(4.)).mx(px(8.)).mt(px(8.))
            .rounded(px(8.)).bg(Theme::surface_raised()).p(px(4.));
        for (all, label) in [(false, "messageTools.unread"), (true, "messageTools.all")] {
            row = row.child(
                div()
                    .id(label)
                    .debug_selector(|| label.into())
                    .flex_1().min_w_0().truncate().text_center().rounded(px(6.))
                    .px(px(8.))
                    .py(px(6.))
                    .cursor_pointer()
                    .text_size(px(12.))
                    .text_color(Theme::text_secondary())
                    .hover(|s| s.bg(Theme::surface_overlay()))
                    .when(self.inbox.mentions.all == all, |s| {
                        s.bg(Theme::surface_overlay()).text_color(Theme::text_primary())
                    })
                    .child(tr(label))
                    .on_click(cx.listener(move |view, _, _, cx| {
                        if view.inbox.mentions.all != all {
                            view.inbox.mentions.all = all;
                            if view.inbox.mentions.all {
                                view.load_mention_history(false, cx);
                            } else {
                                view.inbox_unread_mentions();
                            }
                        }
                    })),
            );
        }
        row.into_any_element()
    }

    pub(crate) fn load_mention_history(&mut self, more: bool, cx: &mut Context<Self>) {
        if !self.inbox.open || self.inbox.filter != "mention" || self.inbox.bookmarks {
            return;
        }
        let archive = &mut self.inbox.mentions;
        if more && (archive.busy || archive.cursor.is_none()) {
            return;
        }
        if !more {
            archive.invalidate();
        }
        let request = crate::navigation::next_request_epoch();
        archive.request = request;
        archive.read_channels.clear();
        archive.deleted.clear();
        archive.busy = true;
        archive.failed = false;
        let mut query = vec![
            (
                "filter",
                if archive.all {
                    "all".to_string()
                } else {
                    "unread".to_string()
                },
            ),
            ("limit", "50".to_string()),
        ];
        if let Some(cursor) = archive.cursor.clone() {
            query.push(("before", cursor));
        }
        self.run_in_background(
            move |api| api.get::<Page>("/api/v1/users/@me/mentions", query),
            move |view, result, cx| {
                if view.inbox.mentions.request != request {
                    return;
                }
                let archive = &mut view.inbox.mentions;
                archive.busy = false;
                match result {
                    Ok(page) => {
                        archive.cursor =
                            super::model::archive_cursor(page.next_cursor, archive.cursor.as_deref(), &page.mentions);
                        let read = std::mem::take(&mut archive.read_channels);
                        let deleted = std::mem::take(&mut archive.deleted);
                        archive.rows.extend(page.mentions.into_iter()
                            .map(crate::inbox::mention_item)
                            .filter_map(|mut row| {
                                if row.message.as_ref().is_some_and(|id| deleted.contains(id)) { return None; }
                                row.read |= row.channel.as_ref().is_some_and(|channel| read.contains(channel));
                                Some(row)
                            }));
                        crate::inbox::prepare_mentions(archive, &view.inbox.markers);
                    }
                    Err(error) => {
                        if matches!(error.status, Some(401 | 403 | 404)) {
                            archive.invalidate();
                        }
                        archive.failed = true;
                    }
                }
                cx.notify();
            },
            cx,
        );
        cx.notify();
    }
}
