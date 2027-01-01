//! View-once is a mode of the existing attachment preview. An explicit selection
//! remains private while access is refreshed and can never fall through to upload.
use super::*;
use crate::{app_api::ApiError, ui::icon};
use serde_json::{json, Value};
use std::path::Path;

pub(super) struct PrivatePreview {
    scope: Scope,
    path: PathBuf,
    file_issue: Option<&'static str>,
    sending: Option<u64>,
    error: Option<&'static str>,
}

// Check once per selected file. The background decoder repeats all size,
// type and pixel limits against the bytes it actually sends.
fn file_issue(path: &Path) -> Option<&'static str> {
    match path.metadata().ok().filter(|f| f.is_file()).map(|f| f.len()) {
        None | Some(0) => Some("conversation.imageFailed"),
        Some(size) if size > private_photo::MAX_BYTES as u64 => Some("chat.maxFileSize"),
        _ => None,
    }
}

fn supported(paths: &[PathBuf]) -> Option<&Path> {
    let [file] = paths else { return None };
    let ext = file.extension()?.to_str()?;
    ["jpg", "jpeg", "png"]
        .iter()
        .any(|suffix| ext.eq_ignore_ascii_case(suffix))
        .then_some(file)
}

fn marker(bytes: &[u8], channel: &str, me: i64) -> Option<Value> {
    let mut row: Value = serde_json::from_slice(bytes).ok()?;
    if crate::wire::id(&row["id"]).and_then(|s| model::id(&s)).is_none()
        || crate::wire::id(&row["channel_id"]).as_deref() != Some(channel)
        || row["flags"].as_i64().unwrap_or_default() & model::PRIVATE_PHOTO == 0
    {
        return None;
    }
    // The response is a message marker. Never forward media or URLs to history.
    row.as_object_mut()?
        .retain(|key, _| matches!(key.as_str(), "id" | "channel_id" | "created_at" | "type" | "author"));
    row["flags"] = json!(model::PRIVATE_PHOTO);
    row["author_id"] = json!(me);
    row["content"] = json!("📷 ①");
    Some(row)
}

impl HomeView {
    pub(crate) fn private_preview_selected(&self, channel: &str) -> bool {
        self.message_ui
            .conversation
            .preview
            .as_ref()
            .is_some_and(|p| p.scope.channel == channel)
    }

    pub(in crate::chat) fn private_preview_busy(&self) -> bool {
        self.message_ui
            .conversation
            .preview
            .as_ref()
            .is_some_and(|p| p.sending.is_some())
    }

    /// A route transition may dismiss the overlay while ordinary drafts are retained.
    /// Remove only the private file from the draft before releasing its selection.
    pub(in crate::chat) fn discard_private_preview(&mut self) {
        let Some(p) = self.message_ui.conversation.preview.take() else {
            return;
        };
        let channel = p.scope.channel;
        if let Some(files) = self.composer_attachments.get_mut(&channel) {
            files.retain(|file| file != &p.path);
            if files.is_empty() {
                self.composer_attachments.remove(&channel);
            }
        }
        self.message_ui.attachment_names.remove(&(channel, p.path.clone()));
        self.release_clipboard_attachments(&[p.path]);
    }

    pub(super) fn reconcile_private_preview(&mut self) {
        let Some(p) = &self.message_ui.conversation.preview else {
            return;
        };
        if p.scope.session != self.realtime.generation
            || self.data().is_none_or(|d| d.me.id != p.scope.me)
            || self
                .open_scope()
                .is_none_or(|(guild, id)| guild.is_some() || id != p.scope.channel)
            || !self.preview_open_for(&p.scope.channel)
        {
            self.discard_private_preview();
        }
    }

    pub(in crate::chat) fn private_preview_cropped(&mut self, channel: &str, old: &Path, new: &Path) {
        if let Some(p) = self
            .message_ui
            .conversation
            .preview
            .as_mut()
            .filter(|p| p.scope.channel == channel && p.path == old && p.sending.is_none())
        {
            p.path = new.to_owned();
            p.file_issue = file_issue(new);
            p.error = None;
        }
    }

    fn private_photo_candidate(&self, channel: &str) -> Option<&Path> {
        if !self.preview_open_for(channel)
            || self.message_ui.attachment_preview_closing.is_some()
            || self.message_ui.composer_sending.contains_key(channel)
            || self.composer_retry_remaining().is_some()
            || !self.may_send_private()
            || !self.message_channel_permission(32768)
            || self.current_pair()?.channel != channel
        {
            return None;
        }
        supported(self.composer_attachments.get(channel)?)
    }

    fn private_photo_issue(&self, p: &PrivatePreview) -> Option<&'static str> {
        if p.sending.is_some() {
            return None;
        }
        match self.realtime.status {
            crate::gateway::ConnectionStatus::Connecting => return Some("dm.connecting"),
            crate::gateway::ConnectionStatus::Disconnected => return Some("common.offline"),
            crate::gateway::ConnectionStatus::Connected => {}
        }
        let state = &self.message_ui.conversation;
        // Focus loss and the subsequent preference GET temporarily suspend sending.
        // They do not mean that the recipient blocked this account.
        if self.current_dm_scope(true).as_ref() == Some(&p.scope) {
            if !state.live || (!state.confirmed && state.request.is_some()) {
                return Some("auth.pleaseWait");
            }
            if state.current.as_ref() == Some(&p.scope) && !state.confirmed {
                return Some("dm.operationFailed");
            }
        }
        if !self.still_current(&p.scope) || !self.may_send_private() {
            return Some("chat.cannotMessageUser");
        }
        if self.private_photo_candidate(&p.scope.channel) != Some(p.path.as_path()) {
            return Some("conversation.imageFailed");
        }
        p.file_issue
    }

    pub(super) fn toggle_private_preview(&mut self, channel: &str, cx: &mut Context<Self>) {
        if self.private_preview_busy() || self.message_ui.attachment_preview_closing.is_some() {
            return;
        }
        if self.private_preview_selected(channel) {
            self.message_ui.conversation.preview = None;
        } else {
            let Some(scope) = self.current_pair().cloned() else {
                return;
            };
            let Some(path) = self.private_photo_candidate(channel) else {
                return;
            };
            self.message_ui.conversation.preview = Some(PrivatePreview {
                scope,
                path: path.to_owned(),
                file_issue: file_issue(path),
                sending: None,
                error: None,
            });
        }
        cx.notify();
    }

    pub(in crate::chat) fn attachment_caption(
        &mut self,
        channel: &str,
        busy: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let selected = self.private_preview_selected(channel);
        let mut row = div()
            .flex_1()
            .min_w_0()
            .flex()
            .items_center()
            .rounded(px(12.))
            .bg(Theme::surface_overlay());
        if selected || self.private_photo_candidate(channel).is_some() {
            let target = channel.to_owned();
            let mut toggle = div()
                .id("attachment-view-once")
                .debug_selector(|| "attachment-view-once".into())
                .ml(px(8.))
                .size(px(44.))
                .rounded_full()
                .flex_none()
                .flex()
                .items_center()
                .justify_center()
                .simple_tooltip("attachment-view-once-tip", tr("conversation.photo"))
                .when(!busy, |el| {
                    el.cursor_pointer()
                        .hover(|s| s.bg(Theme::surface_inset()))
                        .on_click(cx.listener(move |view, _, window, cx| {
                            view.toggle_private_preview(&target, cx);
                            if !view.private_preview_selected(&target) {
                                view.composer.read(cx).focus(window);
                            }
                        }))
                })
                .when(busy, |el| el.opacity(0.5));
            toggle = if selected {
                toggle.child(
                    div()
                        .size(px(28.))
                        .rounded_full()
                        .bg(Theme::accent_primary())
                        .flex()
                        .items_center()
                        .justify_center()
                        .text_size(px(14.))
                        .font(inter(FontWeight::BOLD))
                        .text_color(Theme::on_accent_button())
                        .child("1"),
                )
            } else {
                toggle.child(icon("icons/view-once.svg", 28., Theme::text_secondary()))
            };
            row = row.child(toggle);
        }
        if let Some(p) = self.message_ui.conversation.preview.as_ref().filter(|_| selected) {
            let issue = self.private_photo_issue(p);
            let error = issue.or(p.error);
            let waiting = matches!(issue, Some("auth.pleaseWait" | "dm.connecting" | "common.offline"));
            let hint = crate::i18n::format(error.unwrap_or("conversation.warning"), &[("size", "4")]);
            let disabled = busy || issue.is_some();
            let target = channel.to_owned();
            let path = p.path.clone();
            let send = div()
                .id("private-photo-send")
                .debug_selector(|| "private-photo-send".into())
                .size(px(40.))
                .flex_none()
                .flex()
                .items_center()
                .justify_center()
                .rounded_full()
                .bg(Theme::accent_primary())
                .simple_tooltip("private-photo-send-tip", tr("conversation.send"))
                .when(disabled, |el| el.opacity(0.5))
                .when(!disabled, |el| {
                    el.cursor_pointer()
                        .hover(|s| s.bg(Theme::accent_primary_hover()))
                        .on_click(cx.listener(move |this, _, _, cx| this.send_private_preview(&target, &path, cx)))
                })
                .when(busy, |el| {
                    el.child(crate::ui::spinner(
                        "private-send-progress",
                        20.,
                        Theme::on_accent_button(),
                    ))
                })
                .when(!busy, |el| {
                    el.child(icon(
                        "icons/solar-plain-bold-duotone.svg",
                        20.,
                        Theme::on_accent_button(),
                    ))
                });
            row = row.child(
                div()
                    .flex_1()
                    .min_w_0()
                    .min_h(px(66.))
                    .py(px(8.))
                    .pl(px(8.))
                    .pr(px(12.))
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .text_size(px(13.))
                            .line_height(px(20.))
                            .debug_selector(move || {
                                if waiting {
                                    "private-photo-waiting".into()
                                } else if error.is_some() {
                                    "private-photo-error".into()
                                } else {
                                    "private-photo-hint".into()
                                }
                            })
                            .text_color(if error.is_some() && !waiting {
                                Theme::status_error()
                            } else {
                                Theme::text_secondary()
                            })
                            .child(hint),
                    )
                    .child(if issue == Some("dm.operationFailed") && !busy {
                        // Retry the preference check only. A fresh, separate click is
                        // still required to send any photo after the check succeeds.
                        let scope = p.scope.clone();
                        div()
                            .id("private-photo-retry")
                            .debug_selector(|| "private-photo-retry".into())
                            .size(px(40.))
                            .flex_none()
                            .flex()
                            .items_center()
                            .justify_center()
                            .rounded_full()
                            .cursor_pointer()
                            .bg(Theme::surface_inset())
                            .hover(|s| s.bg(Theme::interactive_hover()))
                            .child(icon(
                                "icons/solar-refresh-bold-duotone.svg",
                                20.,
                                Theme::text_secondary(),
                            ))
                            .simple_tooltip("private-photo-retry-tip", tr("conversation.retry"))
                            .on_click(cx.listener(move |view, _, _, cx| {
                                if view.still_current(&scope) && view.private_preview_selected(&scope.channel) {
                                    view.refresh_pair(None, cx);
                                    cx.notify();
                                }
                            }))
                    } else {
                        send
                    }),
            );
        } else {
            let (editor, _) = self.composer_box(None, None, cx);
            row = row.child(div().flex_1().min_w_0().flex().flex_col().child(editor));
        }
        row.into_any_element()
    }

    fn send_private_preview(&mut self, channel: &str, path: &Path, cx: &mut Context<Self>) {
        let Some(p) = self.message_ui.conversation.preview.as_ref() else {
            return;
        };
        if p.scope.channel != channel
            || p.path != path
            || p.sending.is_some()
            || self.private_photo_issue(p).is_some()
            || !self.guard_message_moderation(None, cx)
        {
            return;
        }
        let Some(p) = self.message_ui.conversation.preview.as_mut() else {
            return;
        };
        let request = crate::navigation::next_request_epoch();
        p.sending = Some(request);
        p.error = None;
        let scope = p.scope.clone();
        let (channel, file, me) = (channel.to_owned(), path.to_owned(), scope.me);
        cx.notify();
        self.run_in_background(
            move |api| {
                let invalid = || ApiError::local(tr("conversation.imageFailed"));
                let form = private_photo::read_upload(&file).ok_or_else(invalid)?;
                let reply = api.private_photo_request(&channel, None, Some(form))?;
                if !reply.status.is_success() {
                    return Ok(Err(if matches!(reply.status.as_u16(), 400 | 413) {
                        "conversation.imageFailed"
                    } else {
                        "chat.message.sendFailed"
                    }));
                }
                Ok(marker(&reply.body, &channel, me).ok_or("chat.message.sendFailed"))
            },
            move |view, result, cx| {
                let Some(p) = view
                    .message_ui
                    .conversation
                    .preview
                    .as_mut()
                    .filter(|p| p.scope == scope && p.sending == Some(request))
                else {
                    return;
                };
                p.sending = None;
                match result {
                    Ok(Ok(row)) => {
                        view.discard_private_preview();
                        view.dismiss_attachment_preview(cx);
                        if view.realtime.generation == scope.session && view.data().is_some_and(|d| d.me.id == scope.me)
                        {
                            view.apply(vec![crate::gateway::parse_event("message_created", row)], cx);
                        }
                    }
                    Ok(Err(error)) => p.error = Some(error),
                    Err(_) => p.error = Some("conversation.imageFailed"),
                }
                cx.notify();
            },
            cx,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn single_png_or_jpeg_only() {
        for name in ["a.JPG", "b.png", "c.jpeg"] {
            let path = PathBuf::from(name);
            assert_eq!(supported(std::slice::from_ref(&path)), Some(path.as_path()));
        }
        assert_eq!(supported(&[]), None);
        assert_eq!(supported(&["x.png".into(), "b.jpeg".into()]), None);
        for file in ["photo.webp", "photo.gif", "video.mp4", "photo.png.exe"] {
            assert_eq!(supported(&[file.into()]), None);
        }
    }
    #[test]
    fn server_confirmation_cannot_inject_public_attachments_or_another_message() {
        let mut raw = json!({"id":"93","channel_id":"32","flags":model::PRIVATE_PHOTO,"content":"url",
            "attachments":[{"url":"url"}], "private_photo":"bytes", "embeds":["url"]});
        let bytes = serde_json::to_vec(&raw).unwrap();
        let confirmed = marker(&bytes, "32", 7).unwrap();
        assert_eq!(confirmed["content"], "📷 ①");
        assert_eq!(confirmed["author_id"], 7);
        for field in ["attachments", "private_photo", "embeds"] {
            assert!(confirmed.get(field).is_none());
        }
        assert!(marker(&bytes, "33", 7).is_none());
        raw["flags"] = json!(0);
        assert!(marker(&serde_json::to_vec(&raw).unwrap(), "32", 7).is_none());
    }
}
