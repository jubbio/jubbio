//! Composer attachment menu and drafts, shared by guild and direct messages.
use crate::{
    home::HomeView,
    theme::{alpha, tw, Theme},
    ui::{icon, tooltip::SimpleTooltip, MenuEntry, StyledExt},
};
use gpui::{div, prelude::*, px, AnyElement, Context, Window};

pub(super) struct TemporaryAttachment(pub(super) std::path::PathBuf);

#[derive(Clone, Default)]
pub(crate) struct PendingSend {
    pub stickers: Vec<crate::app_api::stickers::Sticker>,
    pub id: u64,
    pub text: String,
    pub content: String,
    pub files: Vec<std::path::PathBuf>,
    pub filenames: std::collections::HashMap<std::path::PathBuf, String>,
    pub reply: Option<crate::actions::Reply>,
    pub editing: Option<String>,
    pub expiry: (Option<i64>, Option<String>),
    pub mentions: Option<crate::rest::message::MentionPayload>,
    pub nonce: String,
    pub direct: std::sync::Arc<std::sync::OnceLock<DirectSend>>,
    pub gif: Option<PendingGif>,
}

#[derive(Clone)]
pub(crate) struct PendingGif {
    pub id: String,
    pub query: String,
    pub url: String,
    pub width: i64,
    pub height: i64,
}

pub(crate) struct PendingMessage {
    pub nonce: String,
    pub message: crate::app_api::Message,
    pub files: Vec<String>,
}

impl PendingSend {
    pub(crate) fn new() -> Self {
        Self {
            id: crate::navigation::next_request_epoch(),
            nonce: format!("{:032x}", rand::random::<u128>()),
            ..Default::default()
        }
    }

    fn attachment_names(&self) -> impl Iterator<Item = String> + '_ {
        self.files.iter().map(|path| {
            self.filenames.get(path).cloned().unwrap_or_else(|| {
                path.file_name().unwrap_or_default().to_string_lossy().into_owned()
            })
        }).chain(self.gif.as_ref().map(|gif| format!("{}.gif", gif.id)))
    }

    pub(crate) fn preview(&self, me: &crate::app_api::CurrentUser, channel: &str, guild: Option<&str>) -> PendingMessage {
        let now = chrono::Utc::now();
        let reply_to = self.reply.as_ref().map(|reply| serde_json::json!({
            "id": reply.id,
            "content": reply.content,
            "mentions": reply.mentions,
            "author": { "display_name": reply.author },
        }));
        let expires_at = self.expiry.1.clone().or_else(|| {
            let duration = chrono::Duration::try_seconds(self.expiry.0?)?;
            now.checked_add_signed(duration).map(|deadline| deadline.to_rfc3339())
        });
        PendingMessage {
            nonce: self.nonce.clone(),
            files: self.attachment_names().collect(),
            message: crate::app_api::Message {
                id: format!("pending-{}", self.nonce),
                channel_id: channel.to_owned(),
                guild_id: guild.unwrap_or_default().to_owned(),
                author_id: me.id.to_string(),
                author: Some(crate::app_api::UserMeta {
                    id: me.id,
                    username: me.username.clone(),
                    display_name: me.display_name.clone(),
                    avatar_url: me.avatar_url.clone(),
                    ..Default::default()
                }),
                sticker_items: self.stickers.clone(),
                content: self.content.clone(),
                created_at: now.to_rfc3339(),
                reply_to,
                mentions: serde_json::json!(self.mentions),
                expires_at,
                ..Default::default()
            },
        }
    }
}

pub(crate) struct DirectSend {
    coordinator: crate::rest::direct_uploads::UploadCoordinator,
    files: Vec<crate::rest::direct_uploads::UploadFile>,
}

#[cfg(test)]
mod optimistic_send_tests {
    use super::*;
    use gpui::TestAppContext;
    use serde_json::json;

    #[gpui::test]
    fn optimistic_sends_reconcile_by_nonce_without_duplicate_or_out_of_order_rows(cx: &mut TestAppContext) {
        cx.update(|cx| {
            jubbio_ui::init(cx);
            crate::input::bind_keys(cx);
            let view = cx.new(|cx| {
                let mut view = HomeView::create(cx, false);
                view.bench_start("chat-history".into(), cx);
                view.bench = None;
                view
            });
            view.update(cx, |view, cx| {
                let (guild, channel) = view.open_scope().unwrap();
                for nonce in ["first", "second"] {
                    view.send_chat_draft(guild.clone(), channel.clone(), PendingSend {
                        text: "same message".into(),
                        content: "same message".into(),
                        nonce: nonce.into(),
                        ..PendingSend::new()
                    }, cx);
                }
                assert_eq!(view.message_ui.pending_messages[&channel].len(), 2);
                assert!(!view.open_rows().unwrap().iter().any(|message| message.id.starts_with("pending-")));
                let confirmed = |nonce: Option<&str>, id: &str, author: i64, created_at: &str| crate::gateway::parse_event("message_created", json!({
                    "id": id, "channel_id": channel, "guild_id": guild,
                    "author": {"id": author, "username": "bench"},
                    "content": "same message", "nonce": nonce, "created_at": created_at,
                }));
                view.apply(vec![confirmed(None, "8003", 2, "2026-12-03T12:00:02Z")], cx);
                view.apply(vec![confirmed(Some("second"), "8002", 1, "2026-12-03T12:00:03Z")], cx);
                assert_eq!(view.message_ui.pending_messages[&channel][0].nonce, "first");
                view.apply(vec![
                    confirmed(Some("first"), "8001", 1, "2026-12-03T12:00:01Z"),
                    confirmed(Some("second"), "8002", 1, "2026-12-03T12:00:03Z"),
                ], cx);
                assert!(!view.message_ui.pending_messages.contains_key(&channel));
                let confirmed_ids = view.open_rows().unwrap().iter()
                    .filter(|row| ["8001", "8002", "8003"].contains(&row.id.as_str()))
                    .map(|row| row.id.as_str()).collect::<Vec<_>>();
                assert_eq!(confirmed_ids, ["8001", "8003", "8002"]);
            });
        });
    }

    #[gpui::test]
    fn failed_optimistic_send_is_removed_from_the_list_and_can_be_retried(cx: &mut TestAppContext) {
        let (view, channel) = cx.update(|cx| {
            jubbio_ui::init(cx);
            crate::input::bind_keys(cx);
            let view = cx.new(|cx| {
                let mut view = HomeView::create(cx, false);
                view.bench_start("chat-history".into(), cx);
                view.bench = None;
                view
            });
            let channel = view.update(cx, |view, cx| {
                let (guild, channel) = view.open_scope().unwrap();
                if let Some(crate::home::Fetch::Ready(categories)) = view.server.as_mut().map(|state| &mut state.channels) {
                    for row in categories.iter_mut().flat_map(|category| &mut category.channels) {
                        if row.id == channel {
                            row.effective_permissions = Some(super::super::message_policy::SEND_MESSAGES);
                        }
                    }
                }
                view.send_chat_draft(guild, channel.clone(), PendingSend {
                    text: "repeatable".into(),
                    content: "repeatable".into(),
                    nonce: "retry-nonce".into(),
                    ..PendingSend::new()
                }, cx);
                assert!(view.message_ui.pending_messages.contains_key(&channel));
                channel
            });
            (view, channel)
        });
        cx.run_until_parked();
        cx.update(|cx| view.update(cx, |view, cx| {
            assert!(!view.message_ui.pending_messages.contains_key(&channel));
            let failed = &view.message_ui.failed_sends[&channel][0];
            assert_eq!(failed.nonce, "retry-nonce");
            assert_eq!(failed.text, "repeatable");
            let id = failed.id;
            view.retry_failed_send(id, cx);
            assert!(view.message_ui.retrying_failed_sends.contains(&id));
            assert_eq!(view.message_ui.failed_sends[&channel][0].nonce, "retry-nonce");
            assert!(!view.message_ui.pending_messages.contains_key(&channel));
        }));
        cx.run_until_parked();
        cx.update(|cx| view.update(cx, |view, _| {
            assert!(view.message_ui.retrying_failed_sends.is_empty());
            assert_eq!(view.message_ui.failed_sends[&channel].len(), 1);
        }));
    }

    #[gpui::test]
    fn editing_failed_send_merges_composer_attachments_and_keeps_mention_tokens(cx: &mut TestAppContext) {
        cx.update(|cx| {
            jubbio_ui::init(cx);
            crate::input::bind_keys(cx);
            let view = cx.new(|cx| {
                let mut view = HomeView::create(cx, false);
                view.bench_start("chat-history".into(), cx);
                view.bench = None;
                view
            });
            view.update(cx, |view, cx| {
                let (_, channel) = view.open_scope().unwrap();
                let existing = std::path::PathBuf::from("existing.pdf");
                let restored = std::path::PathBuf::from("restored.pdf");
                view.composer.update(cx, |input, cx| input.set_text("Existing draft", cx));
                view.composer_attachments.insert(channel.clone(), vec![existing.clone()]);
                let mut draft = PendingSend::new();
                draft.text = "<@1> @everyone".into();
                draft.mentions = Some(crate::rest::message::MentionPayload { everyone: Some(true), ..Default::default() });
                draft.files = vec![restored.clone()];
                draft.filenames.insert(restored.clone(), "renamed.pdf".into());
                let id = draft.id;
                view.message_ui.failed_sends.insert(channel.clone(), vec![draft]);

                assert!(view.restore_failed_send(id, cx));
                let text = view.composer.read(cx).text();
                assert_eq!(text, "Existing draft\n<@1> @everyone");
                assert_eq!(view.composer_mention_labels(text)["<@1>"], "@Bench");
                assert!(view.message_ui.composer_mention_everyone);
                assert!(view.preview_open_for(&channel));
                assert_eq!(view.composer_attachments[&channel], [existing, restored.clone()]);
                assert_eq!(view.attachment_name(&channel, &restored), "renamed.pdf");
                assert!(!view.message_ui.failed_sends.contains_key(&channel));
            });
        });
    }
}

#[derive(Clone)]
pub(crate) struct CropState {
    pub channel: String,
    pub index: usize,
    pub path: std::path::PathBuf,
    pub width: f32,
    pub height: f32,
    pub zoom: f32,
    pub pan_x: f32,
    pub pan_y: f32,
    pub dragging: bool,
    pub last: gpui::Point<gpui::Pixels>,
}

pub(super) struct RenameAttachment {
    channel: String,
    path: std::path::PathBuf,
    original: String,
    extension: String,
    input: gpui::Entity<crate::input::TextInput>,
}

impl Drop for TemporaryAttachment {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
        if let Some(directory) = self.0.parent() {
            let _ = std::fs::remove_dir(directory);
        }
    }
}

impl HomeView {
    pub(super) fn attachment_preview_open(&self) -> bool {
        self.message_ui.attachment_preview.as_ref().is_some_and(|(channel, _)| {
            self.open_scope().is_some_and(|(_, open)| &open == channel)
                && self.composer_attachments.get(channel).is_some_and(|files| !files.is_empty())
        })
    }

    pub(crate) fn preview_open_for(&self, channel: &str) -> bool {
        self.message_ui.attachment_preview.as_ref().is_some_and(|(open, _)| open == channel)
    }

    fn preview_is_sending(&self) -> bool {
        self.private_preview_busy() || self.message_ui.attachment_preview.as_ref()
            .is_some_and(|(channel, _)| self.message_ui.composer_sending.contains_key(channel))
    }

    /// Removes the submitted files from the active composer. A failed draft retains its own files.
    pub(crate) fn finish_preview_send(&mut self, channel: &str, sent: &[std::path::PathBuf], cx: &mut Context<Self>) {
        // React: nothing left to show, so the overlay fades out over 200 ms before it unmounts
        let empties = self.composer_attachments.get(channel).is_some_and(|paths| paths.iter().all(|path| sent.contains(path)));
        if empties && self.preview_open_for(channel) && self.message_ui.attachment_preview_closing.is_none() {
            self.message_ui.attachment_preview_closing = Some(std::time::Instant::now());
            let (channel, sent) = (channel.to_owned(), sent.to_vec());
            cx.spawn(async move |this, cx| {
                cx.background_executor().timer(std::time::Duration::from_millis(200)).await;
                let _ = this.update(cx, |this, cx| {
                    this.finish_preview_send(&channel, &sent, cx);
                    cx.notify();
                });
            }).detach();
            cx.notify();
            return;
        }
        let remaining = self.composer_attachments.get_mut(channel).map_or(0, |paths| {
            paths.retain(|path| !sent.contains(path));
            paths.len()
        });
        if remaining == 0 {
            self.composer_attachments.remove(channel);
            if self.preview_open_for(channel) { self.dismiss_attachment_preview(cx); }
        }
    }

    /// Closes the preview the way React does: back / Escape drop every picked file (`closePreview`), after a
    /// 200 ms fade/scale out. Ignored while a send from the preview is running.
    pub(crate) fn close_attachment_preview(&mut self, cx: &mut Context<Self>) -> bool {
        if self.message_ui.attachment_preview.is_none() { return false; }
        if self.preview_is_sending() { return true; }
        if self.message_ui.attachment_preview_closing.is_none() {
            self.message_ui.attachment_preview_closing = Some(std::time::Instant::now());
            cx.spawn(async move |this, cx| {
                cx.background_executor().timer(std::time::Duration::from_millis(200)).await;
                let _ = this.update(cx, |this, cx| {
                    if this.message_ui.attachment_preview_closing.take().is_some() {
                        this.discard_private_preview();
                        if let Some((channel, _)) = this.message_ui.attachment_preview.take() {
                            if let Some(files) = this.composer_attachments.remove(&channel) {
                                for path in &files {
                                    this.message_ui.attachment_names.remove(&(channel.clone(), path.clone()));
                                }
                                this.release_clipboard_attachments(&files);
                            }
                        }
                    }
                    cx.notify();
                });
            }).detach();
            cx.notify();
        }
        true
    }

    pub(crate) fn dismiss_attachment_preview(&mut self, cx: &mut Context<Self>) -> bool {
        self.discard_private_preview();
        self.message_ui.attachment_preview_closing = None;
        self.message_ui.crop = None;
        let dismissed = self.message_ui.attachment_preview.take().is_some();
        if dismissed { cx.notify(); }
        dismissed
    }

    pub(super) fn attachment_preview_layer(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        if !self.attachment_preview_open() {
            crate::video::hide_local_preview();
            self.message_ui.attachment_preview_seen = None;
            self.message_ui.attachment_preview_closing = None;
            return None;
        }
        if let Some(crop) = self.message_ui.crop.clone() {
            crate::video::hide_local_preview();
            return Some(self.crop_layer(crop, window, cx));
        }
        let seen = *self.message_ui.attachment_preview_seen.get_or_insert_with(std::time::Instant::now);
        let closing = self.message_ui.attachment_preview_closing.is_some();
        let (channel, index) = self.message_ui.attachment_preview.clone()?;
        let files = self.composer_attachments.get(&channel)?;
        if files.is_empty() { return None; }
        let index = index.min(files.len() - 1);
        let all: Vec<std::path::PathBuf> = files.clone();
        let count = all.len();
        let path = all[index].clone();
        let filename = self.attachment_name(&channel, &path);
        let kind = AttachmentKind::of(&path);
        if kind != AttachmentKind::Video || closing { crate::video::hide_local_preview(); }
        let (title, avatar, direct, group) = self.attachment_preview_header();
        let close = cx.entity();
        let sending = closing || self.preview_is_sending();
        let delete_channel = channel.clone();
        let delete_path = path.clone();
        let rename_channel = channel.clone();
        let rename_path = path.clone();

        // ---- main preview (React `renderPreview`) ----
        let preview: AnyElement = match kind {
            AttachmentKind::Image => {
                // explicit box: percentages collapse inside the centring row, so the picture would
                // keep its natural size and cover the page. `Contain` fits it into the box.
                let viewport = window.viewport_size();
                let box_w = (f32::from(viewport.width) - 32.0).max(160.0);
                let footer = if self.private_preview_selected(&channel) { 82.0 } else { 110.0 };
                let box_h = (f32::from(viewport.height) - 40.0 - 32.0 - footer).max(120.0);
                div().flex_1().w_full().min_h_0().flex().items_center().justify_center().overflow_hidden()
                    .child(div().relative().w(px(box_w)).h(px(box_h)).flex_none().overflow_hidden()
                        .child(gpui::img(path.clone()).absolute().top_0().left_0().w_full().h_full().rounded(px(16.0))
                            .object_fit(gpui::ObjectFit::Contain)))
                    .into_any_element()
            }
            AttachmentKind::Video => {
                // The app's own player (WebView) plays the local file through a range-serving
                // protocol; React shows its VideoPlayer in a box of at most 800 x 480.
                let source = crate::video::local_video_source(&path);
                // explicit size: percentages collapse inside the centring row (React: w-full h-full max 800x480)
                let viewport = window.viewport_size();
                let video_w = (f32::from(viewport.width) - 32.0).clamp(160.0, 800.0);
                let video_h = (f32::from(viewport.height) - 40.0 - 32.0 - 110.0).clamp(120.0, 480.0);
                let opening = !closing && seen.elapsed() < std::time::Duration::from_millis(220);
                if opening { window.request_animation_frame(); }
                div().flex_1().w_full().min_h_0().flex().items_center().justify_center()
                    .child(
                        div().relative().w(px(video_w)).h(px(video_h)).flex_none()
                            .rounded(px(16.0)).overflow_hidden().bg(tw::black())
                            // Once mounted, the WebView shows its own loader until the first frame or a media error.
                            .when(opening, |frame| frame.child(div().absolute().inset_0().flex().items_center().justify_center()
                                .child(crate::ui::spinner("attachment-preview-video-spinner", 36.0, alpha(tw::white(), 0.8)))))
                            .when(!opening && !closing, |frame| frame.child(
                                gpui::canvas(
                                    |bounds, _, _| bounds,
                                    move |bounds, _, window, cx| crate::video::place(window, cx, &source, bounds),
                                ).absolute().inset_0())),
                    )
                    .into_any_element()
            }
            _ => {
                let extension = path.extension().and_then(|ext| ext.to_str()).unwrap_or("").to_ascii_lowercase();
                let (tint_bg, tint_fg) = extension_tint(&extension);
                let tile: AnyElement = match kind {
                    AttachmentKind::Video => icon("icons/solar-play-circle-bold-duotone.svg", 40.0, tint_fg).into_any_element(),
                    AttachmentKind::Audio => icon("icons/lucide-music.svg", 40.0, tint_fg).into_any_element(),
                    _ if extension.is_empty() => icon("icons/solar-file-bold-duotone.svg", 40.0, tint_fg).into_any_element(),
                    _ => div().text_size(px(20.0)).line_height(px(28.0)).bold().text_color(tint_fg)
                        .child(extension.chars().take(4).collect::<String>().to_uppercase()).into_any_element(),
                };
                let size = std::fs::metadata(&path).map(|meta| meta.len()).unwrap_or(0);
                div().flex_1().w_full().min_h_0().flex().items_center().justify_center()
                    .child(
                        div().flex().flex_col().items_center().gap(px(16.0)).p(px(32.0))
                            .rounded(px(12.0)).border_1().border_color(Theme::border_default())
                            .bg(Theme::surface_raised())
                            .child(div().size(px(80.0)).rounded(px(12.0)).flex().items_center().justify_center()
                                .bg(tint_bg).child(tile))
                            .child(div().flex().flex_col().items_center()
                                .child(div().max_w(px(320.0)).truncate().font(crate::theme::inter(gpui::FontWeight::MEDIUM))
                                    .text_color(Theme::text_primary()).child(filename.clone()))
                                .child(div().text_size(px(14.0)).text_color(Theme::text_tertiary()).child(format_bytes(size)))))
                    .into_any_element()
            }
        };

        // Round, translucent controls used by the header and the arrows (React `p-2 rounded-full …`).
        let round = |id: &'static str, glyph: &'static str, glyph_size: f32, background: gpui::Rgba| {
            div().id(id).flex_none().p(px(8.0)).rounded_full().bg(background).cursor_pointer()
                .child(icon(glyph, glyph_size, tw::white()))
        };

        let arrows = (count > 1).then(|| {
            div().absolute().inset_0().flex().items_center().justify_between().px(px(16.0))
                .child(round("attachment-preview-previous", "icons/lucide-chevron-left.svg", 24.0, alpha(tw::black(), 0.5))
                    .hover(|style| style.bg(alpha(tw::black(), 0.7)))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if let Some((channel, active)) = this.message_ui.attachment_preview.as_mut() {
                            let count = this.composer_attachments.get(channel).map_or(0, Vec::len);
                            if count > 0 { *active = (*active + count - 1) % count; }
                        }
                        cx.notify();
                    })))
                .child(round("attachment-preview-next", "icons/lucide-chevron-right.svg", 24.0, alpha(tw::black(), 0.5))
                    .hover(|style| style.bg(alpha(tw::black(), 0.7)))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if let Some((channel, active)) = this.message_ui.attachment_preview.as_mut() {
                            let count = this.composer_attachments.get(channel).map_or(0, Vec::len);
                            if count > 0 { *active = (*active + 1) % count; }
                        }
                        cx.notify();
                    })))
        });

        // ---- header: back + avatar + name (top left) ----
        let face: AnyElement = match avatar.as_deref().and_then(|url| self.images.get(url, 36, cx)) {
            Some(picture) => crate::media::picture(picture, "attachment-preview-avatar".to_owned())
                .size(px(36.0)).flex_none().object_fit(gpui::ObjectFit::Cover)
                .map(|picture| if direct { picture.rounded_full() } else { picture.rounded(px(12.0)) })
                .into_any_element(),
            None if direct => div().size(px(36.0)).flex_none().rounded_full().bg(Theme::surface_inset())
                .flex().items_center().justify_center()
                .text_size(px(14.0)).font(crate::theme::inter(gpui::FontWeight::SEMIBOLD)).text_color(Theme::text_secondary())
                .child(if group && title.is_empty() { "?".to_owned() } else { title.chars().next().unwrap_or('?').to_uppercase().to_string() })
                .into_any_element(),
            None => div().size(px(36.0)).flex_none().rounded(px(12.0)).bg(Theme::surface_inset())
                .flex().items_center().justify_center()
                .child(icon(self.active_guild_channel().map(crate::server::channel_icon).unwrap_or("icons/lucide-hash.svg"), 16.0, Theme::text_muted()))
                .into_any_element(),
        };
        let header = div().absolute().top(px(16.0)).left(px(16.0)).flex().items_center().gap(px(12.0))
            .child(round("attachment-preview-back", "icons/lucide-arrow-left.svg", 20.0, alpha(tw::black(), 0.5))
                .when(sending, |button| button.opacity(0.4))
                .when(!sending, |button| button.hover(|style| style.bg(alpha(tw::black(), 0.7)))
                    .on_click(move |_, _, cx| { close.update(cx, |this, cx| { this.close_attachment_preview(cx); }); })))
            .when(!title.is_empty(), |header| header.child(
                div().flex().items_center().gap(px(8.0)).pr(px(12.0)).rounded_full().bg(alpha(tw::black(), 0.6)).child(face)
                    .child(div().max_w(px(200.0)).truncate().text_size(px(14.0)).line_height(px(20.0))
                        .font(crate::theme::inter(gpui::FontWeight::MEDIUM)).text_color(tw::white()).child(title.clone()))));

        // ---- actions (top right): crop, rename and delete ----
        let actions = div().absolute().top(px(16.0)).right(px(16.0)).flex().items_center().gap(px(8.0))
            .when(kind == AttachmentKind::Image, |bar| bar.child(
                round("attachment-preview-crop", "icons/solar-crop-bold-duotone.svg", 20.0, alpha(tw::black(), 0.5))
                    .when(sending, |button| button.opacity(0.4))
                    .when(!sending, |button| button.hover(|style| style.bg(alpha(tw::black(), 0.7)))
                        .on_click(cx.listener(|this, _, _, cx| this.start_attachment_crop(cx))))))
            .child(round("attachment-preview-rename", "icons/lucide-pencil.svg", 20.0, alpha(tw::black(), 0.5))
                .debug_selector(|| "attachment-preview-rename".into())
                .simple_tooltip("attachment-preview-rename-tip", crate::i18n::tr("renameFile.title"))
                .when(sending, |button| button.opacity(0.4))
                .when(!sending, |button| button.hover(|style| style.bg(alpha(tw::black(), 0.7)))
                    .on_click(cx.listener(move |this, _, window, cx| {
                        crate::video::hide_local_preview();
                        this.start_attachment_rename(rename_channel.clone(), rename_path.clone(), window, cx);
                    }))))
            .child(round("attachment-preview-delete", "icons/solar-trash-bin-trash-bold-duotone.svg", 20.0, alpha(tw::red_500(), 0.8))
                .when(sending, |button| button.opacity(0.4))
                .when(!sending, |button| button.hover(|style| style.bg(tw::red_500()))
                .on_click(cx.listener(move |this, _, _, cx| {
                    let channel = delete_channel.clone();
                    let path = delete_path.clone();
                    if this.private_preview_selected(&channel) {
                        this.dismiss_attachment_preview(cx);
                        return;
                    }
                    if let Some(files) = this.composer_attachments.get_mut(&channel) {
                        files.retain(|file| file != &path);
                        if files.is_empty() {
                            this.message_ui.attachment_preview = None;
                        } else if let Some((_, active)) = this.message_ui.attachment_preview.as_mut() {
                            *active = (*active).min(files.len() - 1);
                        }
                    }
                    this.message_ui.attachment_names.remove(&(channel.clone(), path.clone()));
                    this.release_clipboard_attachments(&[path]);
                    cx.notify();
                }))));

        // ---- thumbnail strip (only with several files), each by its own kind ----
        let strip = (count > 1).then(|| {
            let view = cx.entity();
            div().flex_none().flex().items_center().gap(px(6.0)).p(px(6.0))
                .rounded(px(12.0)).bg(Theme::surface_overlay())
                .children(all.iter().enumerate().map(|(at, thumb_path)| {
                    let view = view.clone();
                    let active = at == index;
                    let thumb_channel = channel.clone();
                    let thumb_kind = AttachmentKind::of(thumb_path);
                    div().id(("attachment-preview-thumb", at)).size(px(40.0)).flex_none()
                        .rounded(px(8.0)).overflow_hidden().cursor_pointer()
                        .border_2().border_color(if active { Theme::accent_primary() } else { alpha(tw::white(), 0.0) })
                        .opacity(if active { 1.0 } else { 0.6 })
                        .hover(|thumb| thumb.opacity(1.0))
                        .child(match thumb_kind {
                            AttachmentKind::Image => gpui::img(thumb_path.clone()).size_full().object_fit(gpui::ObjectFit::Cover).into_any_element(),
                            other => {
                                let (glyph, size) = match other {
                                    AttachmentKind::Video => ("icons/solar-play-circle-bold-duotone.svg", 16.0),
                                    AttachmentKind::Audio => ("icons/solar-music-note-2-bold-duotone.svg", 16.0),
                                    _ => ("icons/solar-file-bold-duotone.svg", 14.0),
                                };
                                div().size_full().bg(Theme::surface_inset()).flex().items_center().justify_center()
                                    .child(icon(glyph, size, alpha(tw::white(), 0.7))).into_any_element()
                            }
                        })
                        .on_click(move |_, _, cx| {
                            let channel = thumb_channel.clone();
                            view.update(cx, move |this, cx| {
                                this.message_ui.attachment_preview = Some((channel, at));
                                cx.notify();
                            });
                        })
                }))
        });

        let caption = self.attachment_caption(&channel, sending, cx);
        // Below the app title bar (which stays usable, like React's header above the overlay).
        // React: `transition-all duration-200 ease-out` between opacity 0 / scale-95 and 1 / scale-100.
        // The overlay is drawn in its own deferred layer, outside the chat tree, so it must set the app font itself
        // (the composer inside would otherwise fall back to the system font).
        let inner = div().size_full().occlude().font(crate::theme::inter(gpui::FontWeight::NORMAL)).bg(alpha(Theme::surface_base(), 0.98)).flex().flex_col()
            .child(div().relative().flex_1().min_h_0().w_full().flex().items_center().justify_center()
                .overflow_hidden().p(px(16.0))
                .child(header).children(arrows).child(actions).child(preview))
            .child(
                div().flex_none().p(px(16.0)).pt(px(0.0))
                    .child(div().max_w(px(768.0)).mx_auto().w_full().flex().items_center().gap(px(12.0))
                        .children(strip)
                        .child(caption))
            );
        let motion = || gpui::Animation::new(std::time::Duration::from_millis(200)).with_easing(gpui::ease_out_quint());
        let scaled = gpui::AnimationExt::with_animation(
            gpui::uniform_scale(inner, 1.0),
            ("attachment-preview-scale", closing as usize),
            motion(),
            move |scale, t| scale.factor(0.95 + 0.05 * if closing { 1.0 - t } else { t }),
        );
        let faded = gpui::AnimationExt::with_animation(
            div().absolute().top(px(40.0)).left_0().right_0().bottom_0().child(scaled),
            ("attachment-preview-fade", closing as usize),
            motion(),
            move |layer, t| layer.opacity(if closing { 1.0 - t } else { t }),
        );
        Some(gpui::deferred(faded).with_priority(220).into_any_element())
    }

    /// (title, avatar url, round avatar, group DM) of the open channel: React's preview header shows the
    /// DM recipient (or group) with a round avatar, a server channel with the server icon.
    fn attachment_preview_header(&self) -> (String, Option<String>, bool, bool) {
        let Some((guild, channel)) = self.open_scope() else { return (String::new(), None, true, false); };
        if guild.is_some() {
            let name = self.server.as_ref().and_then(|server| match &server.channels {
                crate::home::Fetch::Ready(categories) => categories.iter()
                    .flat_map(|category| category.channels.iter())
                    .find(|item| item.id == channel).map(|item| item.name.clone()),
                _ => None,
            });
            let icon = self.server.as_ref()
                .and_then(|server| self.data().and_then(|data| data.guilds.get(server.guild)))
                .and_then(|guild| guild.avatar_url.clone());
            return (name.unwrap_or(channel), icon, false, false);
        }
        match self.data().and_then(|data| data.dms.iter().find(|dm| dm.channel_id == channel)) {
            Some(dm) => {
                let avatar = if dm.is_group { dm.icon.clone() } else { dm.participant.as_ref().and_then(|user| user.avatar_url.clone()) };
                (crate::home::dm_title(dm), avatar, true, dm.is_group)
            }
            None => (channel, None, true, false),
        }
    }

    fn start_attachment_crop(&mut self, cx: &mut Context<Self>) {
        let Some((channel, index)) = self.message_ui.attachment_preview.clone() else { return; };
        let Some(path) = self.composer_attachments.get(&channel).and_then(|files| files.get(index)).cloned() else { return; };
        let Ok((width, height)) = image::image_dimensions(&path) else {
            self.toast(crate::auth::ToastKind::Error, crate::i18n::tr("common.error"), "", cx);
            return;
        };
        self.message_ui.crop = Some(CropState {
            channel, index, path, width: width as f32, height: height as f32,
            zoom: 1.0, pan_x: 0.0, pan_y: 0.0, dragging: false, last: gpui::point(px(0.0), px(0.0)),
        });
        cx.notify();
    }

    /// React's crop mode of `AttachmentPreviewOverlay` (react-easy-crop, default 4:3 frame): the image contained
    /// in the preview area and dimmed outside a thin white frame with a thirds grid; drag pans, wheel and the
    /// slider zoom (1 - 3); a round cancel (x) and confirm (check) button at the bottom.
    fn crop_layer(&mut self, crop: CropState, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        use crate::ui::Slider;
        let (container_w, container_h) = crop_box(window);
        let g = crop_geometry(&crop, container_w, container_h);
        let zoom = crop.zoom;
        let dim = alpha(tw::black(), 0.5);
        let line = alpha(tw::white(), 0.5);
        let (frame_left, frame_top, frame_w, frame_h) = (g.frame_left, g.frame_top, g.frame_w, g.frame_h);
        let rect = |left: f32, top: f32, width: f32, height: f32, color: gpui::Rgba| {
            div().absolute().left(px(left)).top(px(top)).w(px(width.max(0.0))).h(px(height.max(0.0))).bg(color)
        };
        let area = div().id("crop-area").relative().flex_1().min_h_0().w_full().overflow_hidden()
            .child(gpui::img(crop.path.clone()).absolute().left(px(g.left)).top(px(g.top))
                .w(px(g.disp_w)).h(px(g.disp_h)).object_fit(gpui::ObjectFit::Fill))
            .child(rect(0.0, 0.0, container_w, frame_top, dim))
            .child(rect(0.0, frame_top + frame_h, container_w, container_h - frame_top - frame_h, dim))
            .child(rect(0.0, frame_top, frame_left, frame_h, dim))
            .child(rect(frame_left + frame_w, frame_top, container_w - frame_left - frame_w, frame_h, dim))
            .child(rect(frame_left + frame_w / 3.0, frame_top, 1.0, frame_h, line))
            .child(rect(frame_left + frame_w * 2.0 / 3.0, frame_top, 1.0, frame_h, line))
            .child(rect(frame_left, frame_top + frame_h / 3.0, frame_w, 1.0, line))
            .child(rect(frame_left, frame_top + frame_h * 2.0 / 3.0, frame_w, 1.0, line))
            .child(div().absolute().left(px(frame_left)).top(px(frame_top)).w(px(frame_w)).h(px(frame_h))
                .border_1().border_color(line))
            .on_mouse_down(gpui::MouseButton::Left, cx.listener(|this, event: &gpui::MouseDownEvent, _, cx| {
                if let Some(crop) = this.message_ui.crop.as_mut() {
                    crop.dragging = true;
                    crop.last = event.position;
                }
                cx.stop_propagation();
                cx.notify();
            }))
            .on_mouse_move(cx.listener(|this, event: &gpui::MouseMoveEvent, window, cx| {
                let (container_w, container_h) = crop_box(window);
                let Some(crop) = this.message_ui.crop.as_mut() else { return; };
                if !crop.dragging { return; }
                let g = crop_geometry(crop, container_w, container_h);
                crop.pan_x = (crop.pan_x + f32::from(event.position.x - crop.last.x) / g.max_x.max(1.0)).clamp(-1.0, 1.0);
                crop.pan_y = (crop.pan_y + f32::from(event.position.y - crop.last.y) / g.max_y.max(1.0)).clamp(-1.0, 1.0);
                crop.last = event.position;
                cx.notify();
            }))
            .on_mouse_up(gpui::MouseButton::Left, cx.listener(|this, _, _, cx| {
                if let Some(crop) = this.message_ui.crop.as_mut() { crop.dragging = false; }
                cx.notify();
            }))
            .on_mouse_up_out(gpui::MouseButton::Left, cx.listener(|this, _, _, cx| {
                if let Some(crop) = this.message_ui.crop.as_mut() { crop.dragging = false; }
                cx.notify();
            }))
            .on_scroll_wheel(cx.listener(|this, event: &gpui::ScrollWheelEvent, _, cx| {
                if let Some(crop) = this.message_ui.crop.as_mut() {
                    let delta = f32::from(event.delta.pixel_delta(px(20.0)).y);
                    crop.zoom = (crop.zoom - delta / 200.0).clamp(1.0, 3.0);
                }
                cx.stop_propagation();
                cx.notify();
            }))
            // zoom pill (React `bottom-20`)
            .child(div().absolute().bottom(px(80.0)).left_0().right_0().flex().justify_center()
                .child(div().flex().items_center().gap(px(8.0)).px(px(16.0)).py(px(8.0)).rounded_full()
                    .bg(alpha(tw::black(), 0.7))
                    .on_mouse_down(gpui::MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .child(icon("icons/solar-minimize-square-linear.svg", 16.0, tw::white()))
                    .child(div().w(px(128.0)).child(Slider::new("crop-zoom", zoom).range(1.0, 3.0).step(0.1)
                        .on_change(cx.listener(|this, value: &f32, _, cx| {
                            if let Some(crop) = this.message_ui.crop.as_mut() {
                                crop.zoom = *value;
                                crop.pan_x = crop.pan_x.clamp(-1.0, 1.0);
                                crop.pan_y = crop.pan_y.clamp(-1.0, 1.0);
                            }
                            cx.notify();
                        }))))
                    .child(icon("icons/solar-maximize-square-linear.svg", 16.0, tw::white()))))
            // cancel / confirm (React `bottom-4`)
            .child(div().absolute().bottom(px(16.0)).left_0().right_0().flex().justify_center().gap(px(12.0))
                .child(div().id("crop-cancel").p(px(12.0)).rounded_full().bg(alpha(tw::black(), 0.7)).cursor_pointer()
                    .hover(|style| style.bg(alpha(tw::black(), 0.9)))
                    .on_mouse_down(gpui::MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .child(icon("icons/lucide-x.svg", 20.0, tw::white()))
                    .on_click(cx.listener(|this, _, _, cx| { this.message_ui.crop = None; cx.notify(); })))
                .child(div().id("crop-apply").p(px(12.0)).rounded_full().bg(Theme::accent_primary()).cursor_pointer()
                    .hover(|style| style.bg(alpha(Theme::accent_primary(), 0.9)))
                    .on_mouse_down(gpui::MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .child(icon("icons/lucide-check.svg", 20.0, tw::black()))
                    .on_click(cx.listener(|this, _, window, cx| this.apply_crop(window, cx)))));

        gpui::deferred(
            div().absolute().top(px(40.0)).left_0().right_0().bottom_0().occlude()
                .bg(alpha(Theme::surface_base(), 0.98)).flex().flex_col()
                .child(area)
        ).with_priority(225).into_any_element()
    }

    fn apply_crop(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(crop) = self.message_ui.crop.clone() else { return; };
        let (container_w, container_h) = crop_box(window);
        let geometry = crop_geometry(&crop, container_w, container_h);
        let source_x = ((geometry.frame_left - geometry.left) / geometry.scale).clamp(0.0, crop.width - 1.0);
        let source_y = ((geometry.frame_top - geometry.top) / geometry.scale).clamp(0.0, crop.height - 1.0);
        let source_w = (geometry.frame_w / geometry.scale).min(crop.width - source_x).max(1.0);
        let source_h = (geometry.frame_h / geometry.scale).min(crop.height - source_y).max(1.0);
        let old_path = crop.path.clone();
        let crop_path = old_path.clone();
        let channel = crop.channel.clone();
        let index = crop.index;
        let name = self.attachment_name(&channel, &old_path);
        let work = cx.background_spawn(async move {
            // owned from the start: a crop that is not taken over below is deleted with it
            crop_image(&crop_path, source_x, source_y, source_w, source_h).map(TemporaryAttachment)
        });
        cx.spawn(async move |this, cx| {
            let result = work.await;
            let _ = this.update(cx, |this, cx| {
                match result {
                    Ok(cropped) => {
                        let new_path = cropped.0.clone();
                        if let Some(files) = this.composer_attachments.get_mut(&channel) {
                            if files.get(index) == Some(&old_path) {
                                files[index] = new_path.clone();
                                this.private_preview_cropped(&channel, &old_path, &new_path);
                                this.message_ui.attachment_names.remove(&(channel.clone(), old_path.clone()));
                                this.message_ui.attachment_names.insert((channel.clone(), new_path.clone()), name);
                                this.message_ui.crop = None;
                                // deletes the previous crop (or pasted picture); this one goes when it is sent or removed
                                this.release_clipboard_attachments(&[old_path]);
                                this.message_ui.temporary_attachments.push(cropped);
                            }
                        }
                    }
                    Err(_) => {
                        this.toast(crate::auth::ToastKind::Error, crate::i18n::tr("common.error"), "", cx);
                    }
                }
                cx.notify();
            });
        }).detach();
    }


    pub(super) fn dismiss_oversized_upload(&mut self, cx: &mut Context<Self>) -> bool {
        let dismissed = self.message_ui.oversized_upload.take().is_some();
        if dismissed { cx.notify(); }
        dismissed
    }

    pub(super) fn oversized_upload_layer(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        use crate::i18n::{format, tr};
        let (channel, limit) = self.message_ui.oversized_upload.as_ref()?;
        if !self.open_scope().is_some_and(|(_, open)| &open == channel) { return None; }
        let offer_upgrade = !self.has_nexus();
        let limit = format!("{limit} MB");
        let view = cx.entity();
        Some(crate::ui::ConfirmDialog::new("oversized-chat-upload", format("chat.fileTooLarge", &[("limit", &limit)]))
            .description(format("subscription.perks.uploadError", &[("limit", &limit)]))
            .icon("icons/solar-danger-triangle-bold.svg")
            .confirm_label(tr(if offer_upgrade { "chat.boostForMore" } else { "common.close" }))
            .show_cancel(offer_upgrade).cancel_label(tr("common.close"))
            .on_confirm(cx.listener(move |this, _, _, cx| {
                this.dismiss_oversized_upload(cx);
                if offer_upgrade && !this.has_nexus() { this.open_upload_nexus(cx); }
            }))
            .on_cancel(cx.listener(|this, _, _, cx| { this.dismiss_oversized_upload(cx); }))
            .on_dismiss(move |_, cx| view.update(cx, |this, cx| { this.dismiss_oversized_upload(cx); }))
            .into_any_element())
    }

    pub(super) fn failed_send_rows(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        use crate::i18n::tr;
        let (_, channel) = self.open_scope()?;
        let rows = self.message_ui.failed_sends.get(&channel)?;
        if rows.is_empty() { return None; }
        let busy = self.composer_is_restricted() || self.message_ui.composer_sending.contains_key(&channel);
        let wait = busy || self.composer_retry_remaining().is_some();
        Some(div().id("composer-failed-sends").min_w_0().max_h(px(140.0)).overflow_y_scroll()
            .flex().flex_col().gap(px(4.0)).px(px(12.0)).py(px(4.0))
            .children(rows.iter().rev().map(|draft| {
                let id = draft.id;
                let content = if draft.text.is_empty() {
                    draft.attachment_names().collect::<Vec<_>>().join(", ")
                } else {
                    self.composer_mention_labels(&draft.text).into_iter()
                        .fold(draft.text.clone(), |text, (token, label)| text.replace(&token, &label))
                };
                let retrying = self.message_ui.retrying_failed_sends.contains(&id);
                let title = if retrying { tr("chat.message.sending") } else { tr("chat.message.sendFailed") };
                crate::ui::FailedMessageNotice::new(
                    ("failed-send", id), title, content,
                    tr("common.retry"), tr("common.delete"),
                )
                .retrying(retrying)
                .retry_disabled(wait)
                .edit(tr("common.edit"), busy || self.editing.is_some(),
                    cx.listener(move |this, _, window, cx| this.edit_failed_send(id, window, cx)))
                .on_retry(cx.listener(move |this, _, _, cx| this.retry_failed_send(id, cx)))
                .on_discard(cx.listener(move |this, _, _, cx| this.discard_failed_send(id, cx)))
            }))
            .into_any_element())
    }

    pub(crate) fn take_failed_send(&mut self, channel: &str, id: u64) -> Option<PendingSend> {
        let rows = self.message_ui.failed_sends.get_mut(channel)?;
        let index = rows.iter().position(|draft| draft.id == id)?;
        let draft = rows.remove(index);
        if rows.is_empty() { self.message_ui.failed_sends.remove(channel); }
        Some(draft)
    }

    pub(crate) fn acknowledge_failed_send(&mut self, channel: &str, nonce: &str) {
        if let Some(acknowledged) = self.message_ui.pending_receipts.get_mut(&(channel.to_owned(), nonce.to_owned())) {
            *acknowledged = true;
        }
        let Some(id) = self.message_ui.failed_sends.get(channel)
            .and_then(|rows| rows.iter().find(|draft| draft.nonce == nonce)).map(|draft| draft.id) else { return };
        if let Some(draft) = self.take_failed_send(channel, id) {
            if self.message_ui.retrying_failed_sends.contains(&id) { return; }
            self.release_clipboard_attachments(&draft.files);
            for path in draft.files {
                self.message_ui.attachment_names.remove(&(channel.to_owned(), path));
            }
        }
    }

    pub(crate) fn remove_pending_message(&mut self, channel: &str, nonce: &str) {
        if let Some(rows) = self.message_ui.pending_messages.get_mut(channel) {
            rows.retain(|row| row.nonce != nonce);
            if rows.is_empty() {
                self.message_ui.pending_messages.remove(channel);
            }
        }
    }

    fn retry_failed_send(&mut self, id: u64, cx: &mut Context<Self>) {
        let Some((guild, channel)) = self.open_scope() else { return };
        if self.composer_is_restricted() || self.composer_retry_remaining().is_some()
            || self.message_ui.composer_sending.contains_key(&channel)
            || self.message_ui.retrying_failed_sends.contains(&id)
            || !self.message_channel_permission(super::message_policy::SEND_MESSAGES) { return; }
        if let Some(draft) = self.message_ui.failed_sends.get(&channel)
            .and_then(|rows| rows.iter().find(|draft| draft.id == id)).cloned() {
            self.send_chat_draft(guild, channel, draft, cx);
        }
    }

    fn edit_failed_send(&mut self, id: u64, window: &mut Window, cx: &mut Context<Self>) {
        if self.restore_failed_send(id, cx) {
            self.composer.read(cx).focus(window);
        }
    }

    fn restore_failed_send(&mut self, id: u64, cx: &mut Context<Self>) -> bool {
        let Some((guild, channel)) = self.open_scope() else { return false };
        if self.private_preview_selected(&channel) || self.editing.is_some() || self.composer_is_restricted()
            || self.message_ui.composer_sending.contains_key(&channel)
            || self.message_ui.retrying_failed_sends.contains(&id) { return false; }
        let Some(draft) = self.message_ui.failed_sends.get(&channel)
            .and_then(|rows| rows.iter().find(|draft| draft.id == id)) else { return false };

        let mut files = self.composer_attachments.get(&channel).cloned().unwrap_or_default();
        for path in &draft.files {
            if !files.contains(path) { files.push(path.clone()); }
        }
        if files.len() > 10 {
            let message = crate::i18n::format("chat.maxFilesError", &[("count", "10")]);
            self.toast(crate::auth::ToastKind::Error, &message, "", cx);
            return false;
        }
        let limit_mb = self.composer_attachment_limit_mb(guild.as_deref());
        let total_size: u64 = files.iter().filter_map(|path| path.metadata().ok()).map(|metadata| metadata.len()).sum();
        if total_size > limit_mb * 1024 * 1024 {
            self.message_ui.oversized_upload = Some((channel, limit_mb));
            cx.notify();
            return false;
        }
        let Some(draft) = self.take_failed_send(&channel, id) else { return false };
        if let Some(message_id) = draft.editing {
            self.editing = Some(message_id);
            self.reply = None;
            self.composer.update(cx, |input, cx| input.set_text(&draft.text, cx));
            self.message_ui.composer_mention_here = draft.mentions.as_ref().and_then(|m| m.mention_here) == Some(true);
            self.message_ui.composer_mention_everyone = draft.mentions.as_ref().and_then(|m| m.everyone) == Some(true);
            self.clear_composer_command();
            self.reset_composer_autocomplete();
            cx.notify();
            return true;
        }
        Self::cancel_failed_upload(&draft, cx);
        let source = draft.gif.as_ref().map_or(draft.text.as_str(), |gif| gif.url.as_str());
        let current = self.composer.read(cx).text();
        let text = match (current.is_empty(), source.is_empty()) {
            (true, _) => source.to_owned(),
            (_, true) => current.to_owned(),
            _ => format!("{current}\n{source}"),
        };
        self.composer.update(cx, |input, cx| input.set_text(&text, cx));
        self.set_message_draft(&channel, &text, cx);
        self.clear_composer_command();
        self.reset_composer_autocomplete();
        if self.reply.is_none() { self.reply = draft.reply; }
        if self.composer_expiry() == (None, None) {
            self.restore_composer_expiry((guild, channel.clone()), draft.expiry);
        }
        if let Some(mentions) = draft.mentions {
            self.message_ui.composer_mention_here |= mentions.mention_here == Some(true);
            self.message_ui.composer_mention_everyone |= mentions.everyone == Some(true);
        }
        for (path, name) in draft.filenames {
            self.message_ui.attachment_names.entry((channel.clone(), path)).or_insert(name);
        }
        if !files.is_empty() {
            self.composer_attachments.insert(channel.clone(), files);
            self.message_ui.attachment_preview_closing = None;
            if !self.preview_open_for(&channel) { self.message_ui.attachment_preview = Some((channel, 0)); }
        }
        cx.notify();
        true
    }

    fn cancel_failed_upload(draft: &PendingSend, cx: &mut Context<Self>) {
        let direct = draft.direct.clone();
        if direct.get().is_some() {
            cx.background_spawn(async move {
                if let Some(direct) = direct.get() {
                    for file in &direct.files { let _ = direct.coordinator.cancel(file); }
                }
            }).detach();
        }
    }

    fn discard_failed_send(&mut self, id: u64, cx: &mut Context<Self>) {
        let Some((_, channel)) = self.open_scope() else { return };
        if self.message_ui.retrying_failed_sends.contains(&id) { return; }
        if let Some(draft) = self.take_failed_send(&channel, id) {
            Self::cancel_failed_upload(&draft, cx);
            self.release_clipboard_attachments(&draft.files);
            for path in draft.files {
                self.message_ui.attachment_names.remove(&(channel.clone(), path));
            }
            cx.notify();
        }
    }

    fn start_attachment_rename(&mut self, channel: String, path: std::path::PathBuf, window: &mut Window, cx: &mut Context<Self>) {
        if !self.open_scope().is_some_and(|(_, open)| open == channel)
            || !self.composer_attachments.get(&channel).is_some_and(|files| files.contains(&path))
        { return; }
        let original = self.attachment_name(&channel, &path);
        let (stem, extension) = original.rfind('.').filter(|index| *index > 0)
            .map_or((original.as_str(), ""), |index| original.split_at(index));
        let input = cx.new(|cx| {
            let mut input = crate::input::TextInput::new("", false, cx);
            input.set_text(stem, cx);
            input
        });
        cx.subscribe(&input, |_, _, _: &crate::input::Edited, cx| cx.notify()).detach();
        cx.subscribe(&input, |this, _, _: &crate::input::Submit, cx| this.save_attachment_name(cx)).detach();
        input.read(cx).focus(window);
        self.message_ui.attachment_rename = Some(RenameAttachment {
            channel, path, original: original.clone(), extension: extension.to_owned(), input,
        });
        cx.notify();
    }

    fn attachment_name(&self, channel: &str, path: &std::path::Path) -> String {
        self.message_ui.attachment_names.get(&(channel.to_owned(), path.to_owned())).cloned()
            .unwrap_or_else(|| path.file_name().unwrap_or_default().to_string_lossy().into_owned())
    }

    pub(super) fn dismiss_attachment_rename(&mut self, cx: &mut Context<Self>) -> bool {
        let dismissed = self.message_ui.attachment_rename.take().is_some();
        if dismissed { cx.notify(); }
        dismissed
    }

    fn save_attachment_name(&mut self, cx: &mut Context<Self>) {
        let Some(rename) = &self.message_ui.attachment_rename else { return };
        let name = rename.input.read(cx).text().trim();
        if name.is_empty() || name.encode_utf16().count() > 255 { return; }
        if self.open_scope().is_some_and(|(_, open)| open == rename.channel)
            && self.composer_attachments.get(&rename.channel).is_some_and(|files| files.contains(&rename.path))
        {
            let key = (rename.channel.clone(), rename.path.clone());
            self.message_ui.attachment_names.insert(key, format!("{name}{}", rename.extension));
        }
        self.dismiss_attachment_rename(cx);
    }

    pub(super) fn attachment_rename_layer(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        use crate::i18n::{format, tr};
        let rename = self.message_ui.attachment_rename.as_ref()?;
        if !self.open_scope().is_some_and(|(_, open)| open == rename.channel) { return None; }
        let value = rename.input.read(cx).text();
        let count = value.encode_utf16().count();
        let disabled = value.trim().is_empty() || value.trim().encode_utf16().count() > 255;
        let dismiss = cx.entity();
        Some(crate::ui::Dialog::new("rename-chat-attachment").plain().max_width(440.0)
            .on_dismiss(move |_, cx| dismiss.update(cx, |this, cx| { this.dismiss_attachment_rename(cx); }))
            .child(div().flex().flex_col().gap(px(12.0)).p(px(20.0))
                .child(div().text_size(px(18.0)).child(tr("renameFile.title")))
                .child(div().text_size(px(13.0)).text_color(Theme::text_muted())
                    .child(format("renameFile.description", &[("name", &rename.original)])))
                .child(crate::ui::Field::new("rename-attachment-input", &rename.input).label(tr("renameFile.label")))
                .child(div().text_size(px(11.0)).text_color(if count > 255 { Theme::danger() } else { Theme::text_muted() })
                    .child(if count > 255 { tr("renameFile.tooLong").to_owned() }
                        else { format("renameFile.charCount", &[("count", &count.to_string())]) }))
                .child(div().flex().justify_end().gap(px(8.0))
                    .child(crate::ui::Btn::new("rename-attachment-cancel", tr("renameFile.cancel"))
                        .kind(crate::ui::BtnKind::Secondary)
                        .on_click(cx.listener(|this, _, _, cx| { this.dismiss_attachment_rename(cx); })))
                    .child(crate::ui::Btn::new("rename-attachment-save", tr("renameFile.save")).disabled(disabled)
                        .on_click(cx.listener(|this, _, _, cx| this.save_attachment_name(cx))))))
            .into_any_element())
    }

    /// Called from the page's key capture only when no other field has focus.
    pub(crate) fn chat_input_shortcut(&mut self, event: &gpui::KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let key = &event.keystroke;
        let m = key.modifiers;
        let shortcut = m.secondary() && !m.alt && !m.shift;
        let copy = shortcut && key.key == "c";
        let paste = shortcut && key.key == "v";
        let printable = !m.control && !m.platform && !m.alt && !m.function
            && key.key_char.as_deref().is_some_and(|s| !s.is_empty() && !s.contains(char::is_control));
        if !(copy || paste || printable) || self.settings_overlay_open() || jubbio_ui::focus::dialog_open(window)
            || self.menu_open || self.open_menu.is_some() || self.user_popover.is_some()
            || self.profile_modal.is_some() || self.gallery.is_some() || self.forum_create.is_some() || self.forum_edit.is_some()
            || self.forward.is_some() || self.report.is_some() || self.reactions_dialog.is_some()
            || self.message_ui.attachment_preview_closing.is_some() || self.message_ui.attachment_rename.is_some()
            || self.message_ui.crop.is_some() || self.message_ui.emoji_picker.is_some() || self.message_ui.sticker_panel.is_some()
        {
            return false;
        }
        if copy && !self.attachment_preview_open() {
            let selected = self.selected_message_text();
            if !selected.is_empty() {
                cx.write_to_clipboard(gpui::ClipboardItem::new_string(selected));
                return true;
            }
        }
        let focus = gpui::Focusable::focus_handle(self.composer.read(cx), cx);
        // The outer composer box can remain mounted while a slash-command form
        // replaces its editor. Only the rendered TextInput has the Paste binding.
        if window.highest_precedence_binding_for_action_in(&crate::input::Paste, &focus).is_none() {
            return false;
        }
        if copy {
            self.composer.update(cx, |input, cx| input.copy_selection(cx));
            return true;
        }
        let Some((_, channel)) = self.open_scope() else { return false };
        if self.composer_is_restricted() || self.composer_retry_remaining().is_some()
            || self.message_ui.composer_sending.contains_key(&channel)
        {
            return false;
        }
        self.message_ui.selection = Default::default();
        self.composer.update(cx, |input, cx| input.focus_for_typing(window, cx));
        cx.notify();
        if paste {
            // Reuse the same attachment capture and text paste actions as a focused composer.
            window.dispatch_action(Box::new(crate::input::Paste), cx);
        }
        // Let the platform deliver typed text once, with its keyboard layout and IME.
        paste
    }

    pub(super) fn paste_composer_attachment(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.composer.read(cx).is_focused(window) { return; }
        let Some((_, channel)) = self.open_scope() else { return };
        #[cfg(windows)]
        if !cfg!(test) {
            let paths = windows_clipboard_paths();
            if !paths.is_empty() {
                // Always consume Explorer files. add_composer_paths checks permissions;
                // falling through to text paste would expose local paths in the draft.
                cx.stop_propagation();
                self.add_composer_paths(channel, paths, cx);
                return;
            }
        }
        if self.editing.is_some() || self.composer_is_restricted() || !self.message_channel_permission(32768) {
            return;
        }
        let item = cx.read_from_clipboard();
        let image = item.as_ref().and_then(|item| item.entries().iter().find_map(|entry| match entry {
            gpui::ClipboardEntry::Image(image) => Some(image.clone()),
            _ => None,
        }));
        // GPUI only reads the registered "PNG"/"GIF"/"JFIF" formats on Windows; screenshots often
        // carry nothing but the standard bitmap. Text on the clipboard still pastes as text.
        #[cfg(windows)]
        let image = image.or_else(|| {
            if cfg!(test) { return None; }
            if item.as_ref().and_then(|item| item.text()).is_some_and(|text| !text.is_empty()) { return None; }
            windows_clipboard_bitmap().map(|bytes| gpui::Image::from_bytes(gpui::ImageFormat::Bmp, bytes))
        });
        let Some(image) = image else { return };
        cx.stop_propagation();
        let generation = self.realtime.generation;
        let work = cx.background_spawn(async move {
            use gpui::ImageFormat;
            // a bitmap is uploaded as PNG: much smaller, and every client previews it
            let image = match image.format {
                ImageFormat::Bmp => {
                    let decoded = image::load_from_memory_with_format(&image.bytes, image::ImageFormat::Bmp).ok()?;
                    let mut png = std::io::Cursor::new(Vec::new());
                    decoded.write_to(&mut png, image::ImageFormat::Png).ok()?;
                    gpui::Image::from_bytes(ImageFormat::Png, png.into_inner())
                }
                _ => image,
            };
            let extension = match image.format {
                ImageFormat::Png => "png", ImageFormat::Jpeg => "jpg", ImageFormat::Webp => "webp",
                ImageFormat::Gif => "gif", ImageFormat::Svg => "svg", ImageFormat::Bmp => "bmp", ImageFormat::Tiff => "tiff",
            };
            let directory = std::env::temp_dir().join(format!("jubbio-clipboard-{:032x}", rand::random::<u128>()));
            std::fs::create_dir(&directory).ok()?;
            let attachment = TemporaryAttachment(directory.join(format!("image.{extension}")));
            std::fs::write(&attachment.0, image.bytes).ok()?;
            Some(attachment)
        });
        cx.spawn(async move |this, cx| {
            let attachment = work.await;
            let _ = this.update(cx, |this, cx| {
                if this.realtime.generation != generation { return; }
                let Some(attachment) = attachment else {
                    this.toast(crate::auth::ToastKind::Error, crate::i18n::tr("chat.message.sendFailed"), "", cx);
                    return;
                };
                let path = attachment.0.clone();
                this.add_composer_paths(channel.clone(), vec![path.clone()], cx);
                if this.composer_attachments.get(&channel).is_some_and(|files| files.contains(&path)) {
                    this.message_ui.temporary_attachments.push(attachment);
                }
            });
        }).detach();
    }

    pub(crate) fn release_clipboard_attachments(&mut self, paths: &[std::path::PathBuf]) {
        self.message_ui.temporary_attachments.retain(|entry| !paths.contains(&entry.0));
    }
    pub(crate) fn show_composer_attachments(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.open_scope().is_none() || self.editing.is_some() || self.composer_is_restricted() {
            return;
        }
        let allowed = self.message_channel_permission(32768) && self.editing.is_none();
        let mut entries: Vec<_> = [
            ("image", "icons/solar-gallery-bold-duotone.svg"),
            ("video", "icons/solar-camera-bold-duotone.svg"),
            ("file", "icons/solar-file-bold-duotone.svg"),
        ]
        .into_iter()
        .filter(|_| allowed)
        .map(|(kind, icon)| {
            let (label, description) = match kind {
                "image" => ("chat.upload.image", "chat.upload.imageFormats"),
                "video" => ("chat.upload.video", "chat.upload.videoFormats"),
                _ => ("chat.upload.file", "chat.upload.fileFormats"),
            };
            let (ink, background) = match kind {
                "image" => (tw::blue_400(), tw::blue_500()),
                "video" => (tw::purple_400(), tw::purple_500()),
                _ => (tw::green_400(), tw::green_500()),
            };
            MenuEntry::item(kind, crate::i18n::tr(label))
                .description(crate::i18n::tr(description))
                .icon(icon)
                .icon_tile(ink, alpha(background, 0.1))
        })
        .collect();
        if self.can_create_poll() {
            entries.push(MenuEntry::item("poll", crate::i18n::tr("poll.createTitle"))
                .description(crate::i18n::tr("poll.createDescription"))
                .icon(crate::ui::action_icons::POLL)
                .icon_tile(tw::purple_400(), alpha(tw::purple_500(), 0.1)));
        }
        entries.push(MenuEntry::item("schedule", crate::i18n::tr("dashboard.scheduleMessage"))
            .description(crate::i18n::tr("dashboard.widgets.scheduled.description"))
            .icon(crate::ui::action_icons::EVENT)
            .icon_tile(Theme::status_warning(), Theme::status_warning_subtle()));
        self.show_menu(
            crate::menus::Owner::Composer,
            entries,
            Vec::new(),
            window.mouse_position(),
            window,
            cx,
        );
    }
    pub(crate) fn composer_attachment_picked(&mut self, kind: &str, cx: &mut Context<Self>) {
        if let Some(value) = kind.strip_prefix("expiry:") {
            self.pick_composer_expiry(value, cx);
            return;
        }
        if kind == "schedule" {
            self.composer_schedule(cx);
            return;
        }
        if kind == "poll" {
            self.open_poll_creator(cx);
            return;
        }
        if !matches!(kind, "image" | "video" | "file") || !self.message_channel_permission(32768) {
            return;
        }
        let Some((_, channel)) = self.open_scope() else {
            return;
        };
        let generation = self.realtime.generation;
        let paths = cx.prompt_for_paths(gpui::PathPromptOptions {
            files: true,
            directories: false,
            multiple: true,
            prompt: Some(crate::i18n::tr("chat.upload.file").into()),
            filters: match kind {
                "image" => crate::chat::composer_filters::image(),
                "video" => crate::chat::composer_filters::video(),
                _ => Vec::new(),
            },
        });
        let kind = kind.to_owned();
        cx.spawn(async move |this, cx| {
            let Ok(Ok(Some(paths))) = paths.await else {
                return;
            };
            let _ = this.update(cx, |this, cx| {
                if this.realtime.generation != generation {
                    return;
                }
                let paths = paths.into_iter().filter(|path| {
                    let extension = path
                        .extension()
                        .and_then(|s| s.to_str())
                        .unwrap_or("")
                        .to_ascii_lowercase();
                    match kind.as_str() {
                        "image" => matches!(
                            extension.as_str(),
                            "png" | "jpg" | "jpeg" | "gif" | "webp" | "avif" | "bmp"
                        ),
                        "video" => matches!(extension.as_str(), "mp4" | "webm" | "mov" | "mkv" | "avi"),
                        _ => true,
                    }
                }).collect();
                this.add_composer_paths(channel, paths, cx);
            });
        })
        .detach();
    }

    pub(crate) fn add_composer_paths(&mut self, channel: String, paths: Vec<std::path::PathBuf>, cx: &mut Context<Self>) {
        use crate::i18n::format;
        if self.private_preview_selected(&channel) || self.editing.is_some() || self.composer_is_restricted()
            || !self.message_channel_permission(32768)
            || !self.open_scope().is_some_and(|(_, current)| current == channel)
        {
            return;
        }
        let guild = self.open_scope().and_then(|(guild, _)| guild);
        let megabytes = self.composer_attachment_limit_mb(guild.as_deref());
        let limit = megabytes * 1024 * 1024;
        let files = self.composer_attachments.entry(channel.clone()).or_default();
        let file_size = |path: &std::path::Path| {
            path.metadata().ok().filter(|meta| meta.is_file()).map(|meta| meta.len())
        };
        let mut total: u64 = files.iter().filter_map(|path| file_size(path)).sum();
        let mut too_many = false;
        let mut rejected = Vec::new();
        let before = files.len();
        for path in paths {
            if files.contains(&path) { continue; }
            let Some(size) = file_size(&path) else { continue };
            if files.len() >= 10 {
                too_many = true;
            } else if total.saturating_add(size) > limit {
                rejected.push(path.file_name().unwrap_or_default().to_string_lossy().into_owned());
            } else {
                total += size;
                files.push(path);
            }
        }
        if files.len() > before {
            let active = self.message_ui.attachment_preview.as_ref().filter(|(old, _)| old == &channel).map_or(before, |(_, index)| *index);
            self.message_ui.attachment_preview = Some((channel.clone(), active));
        }
        if too_many {
            self.toast(crate::auth::ToastKind::Error, &format("chat.maxFilesError", &[("count", "10")]), "", cx);
        }
        if !rejected.is_empty() {
            self.message_ui.oversized_upload = Some((channel, megabytes));
        }
        cx.notify();
    }

    fn composer_attachment_limit_mb(&self, guild: Option<&str>) -> u64 {
        let tier = guild.and_then(|id| self.stores.guild_fuel.get(id)).and_then(|fuel| fuel["boost_tier"].as_u64());
        if self.has_nexus() { 500 } else { match tier { Some(2) => 50, Some(3) => 100, _ => 25 } }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum AttachmentKind { Image, Video, Audio, File }

impl AttachmentKind {
    fn of(path: &std::path::Path) -> Self {
        let extension = path.extension().and_then(|ext| ext.to_str()).unwrap_or("").to_ascii_lowercase();
        match extension.as_str() {
            "png" | "jpg" | "jpeg" | "gif" | "webp" | "avif" | "bmp" | "tiff" => Self::Image,
            "mp4" | "webm" | "mov" | "mkv" | "avi" => Self::Video,
            "mp3" | "wav" | "ogg" | "m4a" | "flac" | "aac" => Self::Audio,
            _ => Self::File,
        }
    }
}

/// React `getExtensionColor`: tile background (20 % tint) and glyph colour per file type.
fn extension_tint(extension: &str) -> (gpui::Rgba, gpui::Rgba) {
    let (base, ink) = match extension {
        "pdf" => (tw::red_500(), tw::red_400()),
        "doc" | "docx" | "py" | "css" | "ts" => (tw::blue_500(), tw::blue_400()),
        "xls" | "xlsx" | "csv" => (tw::green_500(), tw::green_400()),
        "ppt" | "pptx" | "html" | "ai" | "java" => (tw::orange_500(), tw::orange_400()),
        "zip" | "rar" | "7z" | "tar" | "gz" | "js" => (tw::yellow_500(), tw::yellow_400()),
        "json" | "xml" | "yaml" | "yml" => (tw::emerald_500(), tw::emerald_400()),
        "svg" => (tw::pink_500(), tw::pink_400()),
        "psd" => (tw::indigo_500(), tw::blue_400()),
        "fig" | "cpp" | "c" => (tw::violet_500(), tw::violet_400()),
        "jsx" | "tsx" => (tw::blue_400(), tw::blue_300()),
        "txt" | "md" | "log" => (Theme::surface_inset(), Theme::text_secondary()),
        _ => (Theme::surface_inset(), Theme::text_tertiary()),
    };
    (alpha(base, 0.2), ink)
}

/// React `formatBytes`.
fn format_bytes(bytes: u64) -> String {
    if bytes == 0 { return "0 B".to_owned(); }
    let units = ["B", "KB", "MB", "GB"];
    let at = ((bytes as f64).ln() / 1024f64.ln()).floor().clamp(0.0, 3.0) as usize;
    let value = bytes as f64 / 1024f64.powi(at as i32);
    if at > 0 { format!("{value:.1} {}", units[at]) } else { format!("{value:.0} {}", units[at]) }
}

/// The cropper's container: the whole window below the title bar (React's main preview area).
fn crop_box(window: &Window) -> (f32, f32) {
    let viewport = window.viewport_size();
    (f32::from(viewport.width), (f32::from(viewport.height) - 40.0).max(1.0))
}

/// Where react-easy-crop puts things: the image contained in the container, a fixed 4:3 frame (its default
/// aspect) in the middle, zoom and pan moving the image under it.
struct CropGeometry {
    frame_w: f32,
    frame_h: f32,
    frame_left: f32,
    frame_top: f32,
    left: f32,
    top: f32,
    disp_w: f32,
    disp_h: f32,
    scale: f32,
    max_x: f32,
    max_y: f32,
}

fn crop_geometry(crop: &CropState, container_w: f32, container_h: f32) -> CropGeometry {
    let fit = (container_w / crop.width).min(container_h / crop.height);
    let (media_w, media_h) = (crop.width * fit, crop.height * fit);
    let (frame_w, frame_h) = if media_w > media_h * 4.0 / 3.0 { (media_h * 4.0 / 3.0, media_h) } else { (media_w, media_w * 0.75) };
    let (disp_w, disp_h) = (media_w * crop.zoom, media_h * crop.zoom);
    let max_x = ((disp_w - frame_w) / 2.0).max(0.0);
    let max_y = ((disp_h - frame_h) / 2.0).max(0.0);
    CropGeometry {
        frame_w, frame_h,
        frame_left: (container_w - frame_w) / 2.0,
        frame_top: (container_h - frame_h) / 2.0,
        left: (container_w - disp_w) / 2.0 + crop.pan_x * max_x,
        top: (container_h - disp_h) / 2.0 + crop.pan_y * max_y,
        disp_w, disp_h,
        scale: fit * crop.zoom,
        max_x, max_y,
    }
}

fn crop_image(
    path: &std::path::Path,
    x: f32,
    y: f32,
    width: f32,
    height: f32,
) -> Result<std::path::PathBuf, String> {
    use image::imageops;
    let image = image::open(path).map_err(|error| error.to_string())?;
    let x = (x.round() as u32).min(image.width().saturating_sub(1));
    let y = (y.round() as u32).min(image.height().saturating_sub(1));
    let width = (width.round() as u32).clamp(1, image.width() - x);
    let height = (height.round() as u32).clamp(1, image.height() - y);
    let cropped = imageops::crop_imm(&image, x, y, width, height).to_image();
    let directory = crate::platform::cache_dir().unwrap_or_else(std::env::temp_dir).join("crops");
    std::fs::create_dir_all(&directory).map_err(|error| error.to_string())?;
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |time| time.as_nanos());
    let output = directory.join(format!("crop-{stamp}.jpg"));
    let mut file = std::fs::File::create(&output).map_err(|error| error.to_string())?;
    image::codecs::jpeg::JpegEncoder::new_with_quality(&mut file, 92)
        .encode_image(&cropped)
        .map_err(|error| error.to_string())?;
    Ok(output)
}

/// The clipboard's `CF_DIB` (Windows synthesizes it from `CF_BITMAP`/`CF_DIBV5`) as a BMP file.
#[cfg(windows)]
pub(crate) fn windows_clipboard_bitmap() -> Option<Vec<u8>> {
    use windows_sys::Win32::System::{
        DataExchange::{CloseClipboard, GetClipboardData, IsClipboardFormatAvailable, OpenClipboard},
        Memory::{GlobalLock, GlobalSize, GlobalUnlock},
        Ole::CF_DIB,
    };
    let dib = unsafe {
        if IsClipboardFormatAvailable(CF_DIB as u32) == 0 || OpenClipboard(std::ptr::null_mut()) == 0 {
            return None;
        }
        let handle = GetClipboardData(CF_DIB as u32);
        let data = if handle.is_null() { std::ptr::null_mut() } else { GlobalLock(handle as _) };
        let dib = (!data.is_null()).then(|| std::slice::from_raw_parts(data as *const u8, GlobalSize(handle as _)).to_vec());
        if !data.is_null() { GlobalUnlock(handle as _); }
        CloseClipboard();
        dib?
    };
    bmp_from_dib(&dib)
}

/// Prepends the 14-byte file header a DIB lacks.
#[cfg(windows)]
fn bmp_from_dib(dib: &[u8]) -> Option<Vec<u8>> {
    let u32_at = |at: usize| dib.get(at..at + 4).map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]));
    let header = u32_at(0)? as usize;
    if header < 40 { return None; }
    let bits = u16::from_le_bytes([*dib.get(14)?, *dib.get(15)?]);
    // BI_BITFIELDS keeps its three masks after a plain BITMAPINFOHEADER
    let masks = if header == 40 && u32_at(16)? == 3 { 12 } else { 0 };
    let colors = match u32_at(32)? { 0 if bits <= 8 => 1usize << bits, used => used as usize };
    let offset = u32::try_from(14 + header + masks + colors.checked_mul(4)?).ok()?;
    let size = u32::try_from(14 + dib.len()).ok()?;
    let mut bmp = Vec::with_capacity(size as usize);
    bmp.extend_from_slice(b"BM");
    bmp.extend_from_slice(&size.to_le_bytes());
    bmp.extend_from_slice(&[0; 4]);
    bmp.extend_from_slice(&offset.to_le_bytes());
    bmp.extend_from_slice(dib);
    Some(bmp)
}

#[cfg(windows)]
fn windows_clipboard_paths() -> Vec<std::path::PathBuf> {    use std::{ffi::OsString, os::windows::ffi::OsStringExt};
    use windows_sys::Win32::{
        System::{DataExchange::{CloseClipboard, GetClipboardData, IsClipboardFormatAvailable, OpenClipboard}, Ole::CF_HDROP},
        UI::Shell::DragQueryFileW,
    };
    struct OpenClipboardGuard;
    impl Drop for OpenClipboardGuard {
        fn drop(&mut self) {
            unsafe { CloseClipboard() };
        }
    }
    // GPUI concatenates CF_HDROP filenames as one text entry. Read the original
    // wide strings here so pasting Explorer's selection keeps every path separate.
    unsafe {
        if IsClipboardFormatAvailable(CF_HDROP as u32) == 0 || OpenClipboard(std::ptr::null_mut()) == 0 {
            return Vec::new();
        }
        let _close = OpenClipboardGuard;
        let drop = GetClipboardData(CF_HDROP as u32);
        if drop.is_null() { return Vec::new(); }
        let count = DragQueryFileW(drop as _, u32::MAX, std::ptr::null_mut(), 0);
        (0..count.min(256)).filter_map(|index| {
            let length = DragQueryFileW(drop as _, index, std::ptr::null_mut(), 0);
            if length == 0 { return None; }
            let mut buffer = vec![0; length as usize + 1];
            let read = DragQueryFileW(drop as _, index, buffer.as_mut_ptr(), buffer.len() as u32) as usize;
            (read > 0 && read < buffer.len()).then(|| std::path::PathBuf::from(OsString::from_wide(&buffer[..read])))
        }).collect()
    }
}
pub(crate) fn read_attachment(path: &std::path::Path, filename: Option<&str>) -> Result<crate::rest::Upload, crate::app_api::ApiError> {
    let mut upload = attachment_metadata(path, filename);
    upload.bytes = std::fs::read(path).map_err(|error| crate::app_api::ApiError::local(error.to_string()))?;
    Ok(upload)
}

fn attachment_metadata(path: &std::path::Path, filename: Option<&str>) -> crate::rest::Upload {
    let file_name = filename.map(str::to_owned).unwrap_or_else(|| path.file_name().unwrap_or_default().to_string_lossy().into_owned());
    let extension = path
        .extension()
        .and_then(|s| s.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    let content_type = match extension.as_str() {
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "gif" => "image/gif",
        "webp" => "image/webp",
        "avif" => "image/avif",
        "bmp" => "image/bmp",
        "tiff" => "image/tiff",
        "svg" => "image/svg+xml",
        "mp4" => "video/mp4",
        "webm" => "video/webm",
        "mov" => "video/quicktime",
        "pdf" => "application/pdf",
        "txt" => "text/plain",
        "wav" => "audio/wav",
        _ => "application/octet-stream",
    }
    .to_owned();
    crate::rest::Upload {
        file_name,
        content_type,
        bytes: Vec::new(),
    }
}

pub(crate) fn send_files(
    api: &crate::app_api::AppApi,
    guild: Option<&str>,
    channel: &str,
    content: String,
    reply_to_id: Option<String>,
    paths: Vec<std::path::PathBuf>,
    options: SendAttachmentOptions,
) -> Result<serde_json::Value, crate::app_api::ApiError> {
    let direct_state = options.direct.unwrap_or_default();
    let mut files = None;
    if direct_state.get().is_none() {
        let total = paths.iter().try_fold(0u64, |sum, path| {
            path.metadata().map(|meta| sum.saturating_add(meta.len()))
        }).map_err(|error| crate::app_api::ApiError::local(error.to_string()))?;
        let filename = |path: &std::path::Path| options.filenames.get(path).map(String::as_str);
        if total > 80 * 1024 * 1024 {
            let uploads = paths.iter().map(|path| {
                crate::rest::direct_uploads::UploadFile::from_disk(attachment_metadata(path, filename(path)), path)
            }).collect::<Result<Vec<_>, _>>()?;
            direct_state.get_or_init(|| DirectSend {
                coordinator: crate::rest::direct_uploads::UploadCoordinator::new(api.clone()),
                files: uploads,
            });
        } else {
            files = Some(paths.iter().map(|path| read_attachment(path, filename(path)))
                .collect::<Result<Vec<_>, _>>()?);
        }
    }
    let progress = options.progress.unwrap_or_else(|| std::sync::Arc::new(|_| {}));
    let direct = direct_state.get().map(|state| state.coordinator.prepare(
        channel, &state.files, crate::rest::direct_uploads::UploadKind::Message, progress.clone(),
    )).transpose()?.flatten();
    let batch = direct.as_ref().map(|prepared| &prepared.batch);
    if files.is_none() && batch.is_none() {
        return Err(crate::app_api::ApiError::local(crate::i18n::tr("uploads.failed")));
    }
    // the files travel inside the message request itself: follow that body for the ring
    let counted = files.is_some().then(|| api.with_upload_progress(progress.clone()));
    let api = counted.as_ref().unwrap_or(api);
    let response = match guild {
        Some(guild) => crate::rest::message::send_channel_message_with_uploads(
            api,
            guild,
            channel,
            &crate::rest::message::SendMessagePayload {
                content,
                reply_to_id,
                files,
                nonce: options.nonce.clone(),
                expires_in_seconds: options.expiry.0,
                expires_at: options.expiry.1,
                mentions: options.mentions,
                ..Default::default()
            }, batch,
        ),
        None => crate::rest::dm::send_dm_to_channel_with_uploads(
            api,
            channel,
            &crate::rest::dm::SendDMToChannelPayload {
                content,
                reply_to_id,
                files,
                nonce: options.nonce,
                expires_in_seconds: options.expiry.0,
                expires_at: options.expiry.1,
                ..Default::default()
            }, batch,
        ),
    }?;
    if let (Some(state), Some(direct)) = (direct_state.get(), direct) {
        state.coordinator.consumed(direct, progress.as_ref());
    } else {
        progress(100);
    }
    serde_json::to_value(response).map_err(|error| crate::app_api::ApiError::local(error.to_string()))
}

#[derive(Default)]
pub(crate) struct SendAttachmentOptions {
    pub expiry: (Option<i64>, Option<String>),
    pub progress: Option<std::sync::Arc<dyn Fn(u8) + Send + Sync>>,
    pub filenames: std::collections::HashMap<std::path::PathBuf, String>,
    pub nonce: Option<String>,
    pub direct: Option<std::sync::Arc<std::sync::OnceLock<DirectSend>>>,
    pub mentions: Option<crate::rest::message::MentionPayload>,
}

#[cfg(test)]
mod crop_tests {
    #[test]
    fn crop_image_writes_the_requested_jpeg_box() {
        let dir = std::env::temp_dir().join(format!("jubbio-crop-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let source = dir.join("source.png");
        image::RgbaImage::from_pixel(100, 80, image::Rgba([200, 10, 10, 255]))
            .save(&source)
            .unwrap();
        let output = super::crop_image(&source, 10.0, 10.0, 40.0, 30.0).unwrap();
        let decoded = image::open(&output).unwrap();
        assert_eq!((decoded.width(), decoded.height()), (40, 30));
        let _ = std::fs::remove_file(&output);
        let _ = std::fs::remove_file(&source);
        let _ = std::fs::remove_dir(&dir);
    }
}
