//! MessageContextMenu / MessageHoverActions share one policy and one action dispatcher.
use super::emoji;
use crate::{
    app_api::Message,
    home::{Fetch, HomeView},
    ui::{menu::Quick, Menu, MenuEntry},
};
use gpui::{prelude::*, ClipboardItem, Context, Entity, Pixels, Point, SharedString, Window};

pub(crate) use super::message_policy::*;

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::{Modifiers, TestAppContext, point, px, size};
    use serde_json::json;

    #[gpui::test]
    fn message_menu_keeps_open_and_highlights_only_the_users_reactions(cx: &mut TestAppContext) {
        cx.update(|cx| {
            jubbio_ui::init(cx);
            crate::input::bind_keys(cx);
        });
        let (view, cx) = cx.add_window_view(|_, cx| {
            let mut view = HomeView::create(cx, false);
            view.bench_start("chat-search".into(), cx);
            view.bench = None;
            view.message_search.search_open = false;
            view
        });
        cx.simulate_resize(size(px(1024.0), px(768.0)));
        let (gateway, commands) = crate::gateway::Gateway::with_test_commands();
        let (message_id, user_id) = cx.update(|window, cx| view.update(cx, |view, cx| {
            let row = view.open_rows_mut().unwrap().first_mut().unwrap();
            row.reactions = vec![
                crate::app_api::Reaction { emoji: emoji::reaction_for_send("👍"), count: 1, me: true },
                crate::app_api::Reaction { emoji: "❤️".into(), count: 1, me: false },
            ];
            let message = row.clone();
            view.show_message_menu(message.clone(), point(px(420.0), px(160.0)), window, cx);
            view.gateway = Some(gateway);
            view.realtime.status = crate::gateway::ConnectionStatus::Connected;
            (message.id, view.data().unwrap().me.id.to_string())
        }));
        cx.update(|window, cx| window.draw(cx).clear());
        assert!(cx.debug_bounds("menu-quick-0-selected-true").is_some());
        let heart = cx.debug_bounds("menu-quick-1-selected-false").unwrap();
        cx.simulate_click(heart.center(), Modifiers::none());
        assert!(commands.try_iter().any(|command| matches!(command,
            crate::gateway::Command::Dispatch { t, d }
                if t == "ADD_REACTION" && d["emoji"] == emoji::reaction_for_send("❤️")
        )));
        view.update(cx, |view, cx| {
            assert!(view.open_menu.is_some());
            view.apply(vec![
                crate::gateway::parse_event("reaction_added", json!({
                    "message_id": message_id, "user_id": user_id, "emoji": emoji::reaction_for_send("❤️"),
                })),
                crate::gateway::parse_event("reaction_removed", json!({
                    "message_id": message_id, "user_id": user_id, "emoji": "👍",
                })),
            ], cx);
        });
        cx.update(|window, cx| window.draw(cx).clear());
        assert!(cx.debug_bounds("menu-quick-0-selected-false").is_some());
        assert!(cx.debug_bounds("menu-quick-1-selected-true").is_some());
    }
}

impl HomeView {
    pub(crate) fn suppress_message_preview(&mut self, message: &Message, cx: &mut Context<Self>) {
        let Some((Some(guild), channel)) = self.open_scope() else {
            return;
        };
        let id = message.id.clone();
        let origin = (guild.clone(), channel.clone());
        self.run_in_background(
            move |api| crate::rest::message::suppress_message_embeds(&api, &guild, &channel, &id),
            {
                let id = message.id.clone();
                move |this, result, cx| {
                    if result.is_ok()
                        && this
                            .open_scope()
                            .is_some_and(|(guild, channel)| (guild.unwrap_or_default(), channel) == origin)
                    {
                        if let Some(rows) = this.open_rows_mut() {
                            if let Some(message) = rows.iter_mut().find(|message| message.id == id) {
                                message.flags |= 4;
                            }
                        }
                        cx.notify();
                    }
                }
            },
            cx,
        );
    }

    pub(crate) fn message_own(&self, message: &Message) -> bool {
        self.data().is_some_and(|data| {
            message.author_id == data.me.id.to_string()
                || message.author.as_ref().is_some_and(|author| author.id == data.me.id)
        })
    }

    pub(crate) fn cache_message_permissions(&mut self) {
        self.message_ui.permission_cache = self.open_scope().and_then(|(guild, _)| guild).map(|guild| {
            let (bits, owner) = self.resolve_message_guild_permissions(&guild);
            (guild, bits, owner)
        });
    }

    pub(crate) fn guild_permission(&self, guild: &str, permission: u64) -> bool {
        let (bits, owner) = self
            .message_ui
            .permission_cache
            .as_ref()
            .filter(|(id, _, _)| id == guild)
            .map(|(_, bits, owner)| (*bits, *owner))
            .unwrap_or_else(|| self.resolve_message_guild_permissions(guild));
        owner || bits & ADMINISTRATOR != 0 || bits & permission != 0
    }

    fn resolve_message_guild_permissions(&self, guild: &str) -> (u64, bool) {
        let access = self.resolved_guild_access(guild);
        (access.bits, access.owner || access.owner_bypass)
    }
    /// Never substitute a guild mask for an unknown channel mask (useChannelPermission).
    pub(crate) fn message_channel_permission(&self, permission: u64) -> bool {
        let Some((guild, channel)) = self.open_scope() else {
            return false;
        };
        let Some(guild) = guild else {
            return true;
        };
        if self.guild_permission(&guild, ADMINISTRATOR) {
            return true;
        }
        let Some(Fetch::Ready(categories)) = self.server.as_ref().map(|state| &state.channels) else {
            return false;
        };
        let find = |id: &str| {
            categories
                .iter()
                .flat_map(|category| &category.channels)
                .find(|row| row.id == id)
        };
        let current = find(&channel);
        let forum_parent = self
            .server
            .as_ref()
            .and_then(|state| state.forum.as_ref())
            .filter(|forum| {
                forum
                    .post
                    .as_ref()
                    .is_some_and(|post| {
                        post.thread_channel_id == channel || (post.thread_channel_id.is_empty() && post.id == channel)
                    })
            })
            .map(|forum| forum.channel.as_str());
        let parent = current
            .filter(|row| row.channel_type == "thread")
            .and_then(|row| row.parent_id.as_deref())
            .or(forum_parent);
        let row = if let Some(parent) = parent {
            find(parent)
        } else {
            current
        };
        let bit = if permission == SEND_MESSAGES
            && (parent.is_some() || current.is_some_and(|row| row.channel_type == "thread"))
        {
            281_474_976_710_656
        } else {
            permission
        };
        channel_has_permission(row.and_then(|row| row.effective_permissions), bit)
    }

    pub(crate) fn message_can_delete(&self, message: &Message) -> bool {
        // A system record may carry the user's ID, but only a channel moderator can remove it.
        (self.message_own(message) && !system_message(message)) || self.can_manage_messages()
    }

    pub(crate) fn message_can_pin(&self) -> bool {
        self.open_scope().is_some_and(|(guild, _)| guild.is_none()) || self.message_channel_permission(MANAGE_MESSAGES)
    }

    pub(crate) fn message_ephemeral(message: &Message) -> bool {
        message.ephemeral || message.flags & 64 != 0
    }

    pub(crate) fn recent_message_reactions(&self) -> Vec<String> {
        let guild = self.open_scope().and_then(|(guild, _)| guild);
        let nexus = self.has_nexus() && (guild.is_none() || self.message_channel_permission(crate::permissions::USE_EXTERNAL_EMOJIS));
        let mut recent = Vec::new();
        for reaction in self
            .stores
            .recent_reactions
            .iter()
            .map(String::as_str)
            .chain(["👍", "❤️", "😂", "🔥"])
        {
            let custom = emoji::guild_emoji(reaction);
            let permitted = custom.is_none()
                || nexus
                || custom.is_some_and(|(id, _, _)| {
                    guild
                        .as_ref()
                        .and_then(|guild| self.stores.guild_emojis.get(guild))
                        .is_some_and(|emojis| emojis.contains_key(id))
                });
            if permitted
                && !recent
                    .iter()
                    .any(|old: &String| emoji::reaction_for_send(old) == emoji::reaction_for_send(reaction))
            {
                recent.push(reaction.to_owned());
                if recent.len() == 4 {
                    break;
                }
            }
        }
        recent
    }

    pub fn show_message_menu(
        &mut self,
        message: Message,
        at: Point<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let target = match message.sticker_items.as_slice() {
            [item] => Some(item.clone()),
            _ => None,
        };
        self.show_targeted_message_menu(message, target, None, at, window, cx);
    }

    pub(super) fn show_targeted_message_menu(
        &mut self,
        mut message: Message,
        target: Option<crate::app_api::stickers::Sticker>,
        emoji_id: Option<&str>,
        at: Point<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if Self::message_ephemeral(&message) || message.deferred || message.deleted_at.is_some() {
            return;
        }
        if let Some((guild, channel)) = self.open_scope() {
            if message.channel_id.is_empty() {
                message.channel_id = channel;
            }
            if message.guild_id.is_empty() {
                message.guild_id = guild.unwrap_or_default();
            }
        }
        let quick = if !system_message(&message) && self.message_channel_permission(ADD_REACTIONS) {
            self.recent_message_reactions()
                .iter()
                .map(|reaction| {
                    let sent = emoji::reaction_for_send(reaction);
                    Quick {
                        action: SharedString::from(format!("quick:{sent}")),
                        image: super::messages::reaction_url(reaction).and_then(|url| self.images.get(&url, 28, cx)),
                        selected: message.reactions.iter().any(|entry| entry.me && emoji::reaction_for_send(&entry.emoji) == sent),
                    }
                })
                .collect()
        } else {
            Vec::new()
        };
        let entries = self.message_menu_entries(&message, target.as_ref(), emoji_id);
        self.show_menu(crate::menus::Owner::Message(message, target), entries, quick, at, window, cx);
    }

    pub(crate) fn sync_message_menu_reaction(&self, message_id: &str, emoji: &str, selected: bool, cx: &mut Context<Self>) {
        if let Some(open) = self.open_menu.as_ref().filter(|open| {
            matches!(&open.owner, crate::menus::Owner::Message(message, _) if message.id == message_id)
        }) {
            open.menu.update(cx, |menu, cx| menu.set_quick_selected(&format!("quick:{emoji}"), selected, cx));
        }
    }

    fn message_menu_entries(
        &self,
        message: &Message,
        sticker: Option<&crate::app_api::stickers::Sticker>,
        emoji_id: Option<&str>,
    ) -> Vec<MenuEntry> {
        use crate::i18n::tr;
        let own = self.message_own(message);
        let editing = self.editing.as_deref() == Some(&message.id);
        let system = system_message(message);
        let mut entries = Vec::new();
        if system {
            self.add_message_delete_entries(message, &mut entries);
            return entries;
        }
        // Nothing here may carry a one-time photo elsewhere.
        if super::conversation_tools::is_private(message) {
            self.add_message_delete_entries(message, &mut entries);
            if !own {
                entries.push(MenuEntry::item("report", tr("chat.reportMessage")).icon("icons/solar-flag-bold-duotone.svg"));
            }
            return entries;
        }
        if let Some(id) = emoji_id.filter(|id| {
            !editing && self.can_copy_guild_emoji(&message.guild_id)
                && self.stores.guild_emojis.get(&message.guild_id)
                    .and_then(|items| items.get(*id))
                    .is_some_and(|item| item["available"].as_bool().unwrap_or(true))
        }) {
            entries.extend([
                MenuEntry::item(format!("add-emoji:{id}"), tr("guildTools.copy")).icon(crate::ui::action_icons::EMOJI),
                MenuEntry::separator(),
            ]);
        }
        if !editing
            && self.message_ui.selection.involves(&message.id)
            && !self.selected_message_text().trim().is_empty()
        {
            entries.extend([
                MenuEntry::item("copy-selected", tr("chat.copySelectedText")).icon(crate::ui::action_icons::COPY),
                MenuEntry::separator(),
            ]);
        }
        // Same order as the web's MessageContextMenu: the thread comes before reply and forward.
        if !editing && self.can_discuss(message) {
            entries.push(MenuEntry::item("discussion", tr("conversation.openThread")).icon(crate::ui::action_icons::DISCUSSION));
        }
        if self.message_channel_permission(SEND_MESSAGES) {
            entries
                .push(MenuEntry::item("reply", tr("chat.replyToMessage")).icon("icons/solar-reply-bold-duotone.svg"));
        }
        if !message.guild_id.is_empty() {
            entries.push(MenuEntry::item("forward", tr("chat.forwardMessage")).icon("icons/solar-forward-bold-duotone.svg"));
        }
        if own {
            entries.push(MenuEntry::item("edit", tr("chat.editMessageCtx")).icon(crate::ui::action_icons::EDIT));
        }
        if self.message_can_pin() {
            entries.push(
                MenuEntry::item(
                    if super::suggestions::active_pin(message) { "unpin" } else { "pin" },
                    tr(if super::suggestions::active_pin(message) {
                        "chat.unpinMessage"
                    } else {
                        "chat.pinMessageCtx"
                    }),
                )
                .icon(crate::ui::action_icons::PIN),
            );
        }
        if self.message_can_mark_answer() {
            let marked = self
                .server
                .as_ref()
                .and_then(|s| s.forum.as_ref())
                .and_then(|f| f.post.as_ref())
                .is_some_and(|post| post.answer_message_id.as_deref() == Some(&message.id));
            entries.push(
                MenuEntry::item(
                    "mark-answer",
                    tr(if marked {
                        "forum.removeAnswer"
                    } else {
                        "forum.markAsAnswer"
                    }),
                )
                .icon(if marked {
                    "icons/lucide-x.svg"
                } else {
                    crate::ui::action_icons::CHECK
                }),
            );
        }
        if !editing {
            entries.push(
                MenuEntry::item("bookmark", tr("chat.saveMessage")).icon(crate::ui::action_icons::BOOKMARK),
            );
        }
        let can_copy = !editing && (!message_text(message).is_empty() || !message.attachments.is_empty());
        let audio = message
            .attachments
            .iter()
            .any(|attachment| attachment.content_type.starts_with("audio/"));
        if can_copy || audio || sticker.is_some() {
            entries.push(MenuEntry::separator());
        }
        if let Some(item) = sticker.filter(|_| !editing) {
            entries.extend(self.sticker_menu_entries(item));
        }
        if can_copy {
            entries.push(MenuEntry::item("copy", tr("chat.copyMessageText")).icon(crate::ui::action_icons::COPY));
        }
        if audio {
            entries.push(MenuEntry::item("download", tr("chat.downloadFile")).icon("icons/solar-download-bold-duotone.svg"));
        }
        self.add_message_delete_entries(message, &mut entries);
        if !own {
            entries.push(MenuEntry::separator());
            if self.message_can_moderate() {
                entries.push(
                    MenuEntry::item("moderate", tr("chat.memberModeration"))
                        .icon("icons/solar-shield-bold-duotone.svg"),
                );
            }
            entries.push(MenuEntry::item("report", tr("chat.reportMessage")).icon("icons/solar-flag-bold-duotone.svg"));
        }
        if self.data().is_some_and(|data| {
            data.me
                .settings
                .pointer("/appearance/developerMode")
                .and_then(|v| v.as_bool())
                == Some(true)
        }) {
            entries.extend([
                MenuEntry::separator(),
                MenuEntry::item("copy-id", tr("chat.copyMessageId")).icon(crate::ui::action_icons::COPY),
            ]);
            let emojis = guild_emojis(&message.content);
            if emojis.len() == 1 {
                entries.push(
                    MenuEntry::item(format!("copy-emoji:{}", emojis[0].0), tr("chat.copyEmojiId"))
                        .icon(crate::ui::action_icons::EMOJI),
                );
            } else if !emojis.is_empty() {
                entries.push(
                    MenuEntry::item("emoji-ids", tr("chat.copyEmojiIds"))
                        .icon(crate::ui::action_icons::EMOJI)
                        .submenu(
                            emojis
                                .into_iter()
                                .map(|(id, name)| MenuEntry::item(format!("copy-emoji:{id}"), format!(":{name}:")))
                                .collect(),
                        ),
                );
            }
        }
        entries
    }

    fn add_message_delete_entries(&self, message: &Message, entries: &mut Vec<MenuEntry>) {
        use crate::i18n::tr;
        if !self.message_can_delete(message) { return; }
        if !entries.is_empty() { entries.push(MenuEntry::separator()); }
        if self.can_select_message(message) {
            entries.push(MenuEntry::item("select", tr("chat.selectMessage")).icon(crate::ui::action_icons::SELECT_MESSAGE));
        }
        entries.push(
            MenuEntry::item("delete", tr("chat.deleteMessageCtx"))
                .icon("icons/solar-trash-bin-trash-bold-duotone.svg")
                .destructive()
                .keep_open(),
        );
    }

    pub(crate) fn show_message_delete_confirmation(
        &mut self,
        message: Message,
        _at: Point<Pixels>,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.message_can_delete(&message) {
            self.open_menu = None;
            self.message_ui.delete_confirmation = Some(message);
            cx.notify();
        }
    }

    pub(crate) fn message_picked(
        &mut self,
        message: Message,
        action: &str,
        menu: &Entity<Menu>,
        cx: &mut Context<Self>,
    ) {
        if super::conversation_tools::is_private(&message)
            && !matches!(action, "select" | "delete" | "report")
            && !action.starts_with("quick:")
        {
            return;
        }
        if !self.open_scope().is_some_and(|(guild, channel)| {
            channel == message.channel_id && guild.unwrap_or_default() == message.guild_id
        }) {
            return;
        }
        match action {
            "reply" if self.message_channel_permission(SEND_MESSAGES) => self.start_reply(&message, cx),
            "forward" => self.open_forward(&message, cx),
            "discussion" => self.open_discussion(&message,cx),
            "edit" if self.message_own(&message) => self.start_edit(&message, cx),
            "copy" => self.copy_message(&message, cx),
            "copy-selected" => {
                let selected = self.selected_message_text().trim().to_owned();
                self.copy_message_value(selected, "chat.selectedTextCopied", cx)
            }
            "copy-id" => self.copy_message_value(message.id.clone(), "chat.messageIdCopied", cx),
            "download" => {
                if let Some(att) = message
                    .attachments
                    .iter()
                    .find(|att| att.content_type.starts_with("audio/"))
                {
                    self.download_chat_attachment(att.url.clone(), att.filename.clone(), cx);
                }
            }
            "pin" | "unpin" if self.message_can_pin() => self.set_message_pin(&message, action == "pin", cx),
            "bookmark" => self.bookmark_message(&message, cx),
            "mark-answer" if self.message_can_mark_answer() => self.message_mark_answer(&message, cx),
            "select" => self.toggle_message_selection(&message.id, false, cx),
            "delete" if self.message_can_delete(&message) => {
                if menu.read(cx).picked_shift() {
                    self.delete_message(message.id.clone(), cx);
                } else {
                    self.open_menu = None;
                    self.message_ui.delete_confirmation = Some(message);
                    cx.notify();
                }
            }
            "report" => self.open_report(
                crate::report_dialog::ReportTarget::Message {
                    message_id: message.id.clone(),
                    reported_user_id: message_author_id(&message),
                    guild_id: (!message.guild_id.is_empty()).then(|| message.guild_id.clone()),
                    channel_id: Some(message.channel_id.clone()),
                },
                cx,
            ),
            "moderate" => self.open_message_moderation(&message, cx),
            other => {
                if let Some(id) = other.strip_prefix("add-emoji:") {
                    self.open_guild_emoji_copy(&message.guild_id, Some(id.to_owned()), cx);
                }
                if let Some(id) = other.strip_prefix("copy-emoji:") {
                    self.copy_message_value(id.to_owned(), "chat.emojiIdCopied", cx);
                }
                if let Some(reaction) = other.strip_prefix("quick:") {
                    self.add_message_reaction(&message.id, reaction, cx);
                }
            }
        }
    }

    pub(crate) fn add_message_reaction(&mut self, id: &str, reaction: &str, cx: &mut Context<Self>) {
        if !self.message_channel_permission(ADD_REACTIONS) {
            return;
        }
        self.stores
            .recent_reactions
            .retain(|old| emoji::reaction_for_send(old) != emoji::reaction_for_send(reaction));
        self.stores.recent_reactions.insert(0, reaction.to_owned());
        self.stores.recent_reactions.truncate(32);
        // Quick reactions always ADD (React); clicking an existing reaction chip toggles separately.
        self.toggle_reaction(id.to_owned(), reaction.to_owned(), false, cx);
    }

    fn copy_message(&mut self, message: &Message, cx: &mut Context<Self>) {
        if super::conversation_tools::is_private(message) { return; }
        if message.message_type == "invite" {
            if let Ok(value) = serde_json::from_str::<serde_json::Value>(&message.content) {
                if let Some(url) = value["invite_url"].as_str() {
                    self.copy_message_value(url.to_owned(), "chat.inviteUrlCopied", cx);
                    return;
                }
            }
        }
        let text = message_text(message);
        if !text.is_empty() {
            self.copy_message_value(text, "chat.messageTextCopied", cx);
            return;
        }
        self.copy_message_attachment(message, cx);
    }

    fn copy_message_value(&mut self, value: String, label: &'static str, cx: &mut Context<Self>) {
        if value.is_empty() {
            self.toast(crate::auth::ToastKind::Error, crate::i18n::tr("chat.copyFailed"), "", cx);
            return;
        }
        cx.write_to_clipboard(ClipboardItem::new_string(value));
        self.toast(crate::auth::ToastKind::Success, crate::i18n::tr(label), "", cx);
    }

    fn copy_message_attachment(&mut self, message: &Message, cx: &mut Context<Self>) {
        let urls = message
            .attachments
            .iter()
            .map(|attachment| attachment.url.clone())
            .collect::<Vec<_>>()
            .join("\n");
        let Some(url) = message
            .attachments
            .iter()
            .find(|attachment| attachment.content_type.starts_with("image/"))
            .map(|attachment| attachment.url.clone())
        else {
            self.copy_message_value(urls, "chat.messageTextCopied", cx);
            return;
        };
        self.copy_remote_image(url, Some(urls), cx);
    }

    pub(super) fn copy_remote_image(&mut self, url: String, fallback: Option<String>, cx: &mut Context<Self>) {
        let generation = self.realtime.generation;
        let preserve = fallback.is_none();
        let work = cx.background_spawn(async move {
            use std::io::Read;
            let client = reqwest::blocking::Client::builder()
                .timeout(std::time::Duration::from_secs(15))
                .build()
                .ok()?;
            let mut response = crate::http_log::LoggedSend::send_logged(client.get(url)).ok()?.error_for_status().ok()?;
            let mut bytes = Vec::new();
            response
                .by_ref()
                .take(16 * 1024 * 1024 + 1)
                .read_to_end(&mut bytes)
                .ok()?;
            if bytes.len() > 16 * 1024 * 1024 {
                return None;
            }
            let mut reader = image::ImageReader::new(std::io::Cursor::new(&bytes))
                .with_guessed_format()
                .ok()?;
            let mut limits = image::Limits::default();
            limits.max_alloc = Some(64 * 1024 * 1024);
            limits.max_image_width = Some(8192);
            limits.max_image_height = Some(8192);
            reader.limits(limits);
            let format = reader.format();
            let decoded = reader.decode().ok()?;
            if preserve {
                match format {
                    Some(image::ImageFormat::WebP) => return Some(gpui::Image::from_bytes(gpui::ImageFormat::Webp, bytes)),
                    Some(image::ImageFormat::Gif) => return Some(gpui::Image::from_bytes(gpui::ImageFormat::Gif, bytes)),
                    Some(image::ImageFormat::Png) => return Some(gpui::Image::from_bytes(gpui::ImageFormat::Png, bytes)),
                    _ => {}
                }
            }
            let mut png = std::io::Cursor::new(Vec::new());
            decoded.write_to(&mut png, image::ImageFormat::Png).ok()?;
            Some(gpui::Image::from_bytes(gpui::ImageFormat::Png, png.into_inner()))
        });
        cx.spawn(async move |this, cx| {
            let image = work.await;
            let _ = this.update(cx, |this, cx| {
                if generation != this.realtime.generation {
                    return;
                }
                if let Some(image) = image {
                    cx.write_to_clipboard(ClipboardItem::new_image(&image));
                    this.toast(crate::auth::ToastKind::Success, crate::i18n::tr("chat.imageCopied"), "", cx);
                } else if let Some(urls) = fallback {
                    this.copy_message_value(urls, "chat.messageTextCopied", cx);
                } else {
                    this.toast(crate::auth::ToastKind::Error, crate::i18n::tr("chat.copyFailed"), "", cx);
                }
            });
        })
        .detach();
    }

    pub(crate) fn message_can_mark_answer(&self) -> bool {
        let Some(forum) = self.server.as_ref().and_then(|state| state.forum.as_ref()) else {
            return false;
        };
        let Some(post) = &forum.post else {
            return false;
        };
        forum.settings.as_ref().is_some_and(|settings| settings.is_qa_mode)
            && (self.data().is_some_and(|data| data.me.id == post.author_id)
                || self.guild_permission(&post.guild_id, MANAGE_MESSAGES))
    }

    fn message_mark_answer(&mut self, message: &Message, cx: &mut Context<Self>) {
        let Some((guild, channel, post)) =
            self.server
                .as_ref()
                .and_then(|state| state.forum.as_ref())
                .and_then(|forum| {
                    forum
                        .post
                        .as_ref()
                        .map(|post| (post.guild_id.clone(), forum.channel.clone(), post.id.clone()))
                })
        else {
            return;
        };
        let id = message.id.clone();
        self.run_in_background(
            move |api| crate::rest::forum::mark_post_answer(&api, &guild, &channel, &post, &id),
            |this, result, cx| {
                if let Ok(updated) = result {
                    if let Some(forum) = this.server.as_mut().and_then(|state| state.forum.as_mut()) {
                        if forum.post.as_ref().is_some_and(|post| post.id == updated.id) {
                            forum.post = Some(updated.clone());
                        }
                        if let Fetch::Ready(posts) = &mut forum.posts {
                            if let Some(post) = posts.iter_mut().find(|post| post.id == updated.id) {
                                *post = updated;
                            }
                        }
                    }
                    cx.notify();
                }
            },
            cx,
        );
    }

    pub(crate) fn message_can_moderate(&self) -> bool {
        self.open_scope()
            .and_then(|(guild, _)| guild)
            .is_some_and(|guild| self.guild_permission(&guild, 8192 | 2 | 4 | 4_194_304))
    }
}

impl HomeView {
    /// The selected text: of one message, or of every message from where the selection starts to where it ends.
    pub(crate) fn selected_message_text(&self) -> String {
        let selection = &self.message_ui.selection;
        let single = || selection.selected().to_owned();
        if !selection.spans_messages() {
            return single();
        }
        let Some((start, end)) = selection.ends() else { return single() };
        let history = self
            .server
            .as_ref()
            .and_then(|state| match &state.messages {
                Fetch::Ready(rows) => Some(rows),
                _ => None,
            })
            .or_else(|| {
                self.dm.as_ref().and_then(|state| match &state.messages {
                    Fetch::Ready(rows) => Some(rows),
                    _ => None,
                })
            });
        let Some(history) = history else { return single() };
        let mut parts: Vec<String> = Vec::new();
        for message in history.messages() {
            let Ok(id) = message.id.parse::<u64>() else { continue };
            if id < start.0 || id > end.0 {
                continue;
            }
            // a message that was not drawn (scrolled away) is copied as it was written
            let key = |wanted: &str| if wanted.starts_with(&message.id) { wanted.to_owned() } else { message.id.clone() };
            let mut text = selection.texts.get(&key(if id == start.0 { start.1 } else { end.1 })).cloned().unwrap_or_else(|| message.content.clone());
            if id == end.0 {
                text = text.get(..end.2.min(text.len())).unwrap_or("").to_owned();
            }
            if id == start.0 {
                let from = start.2.min(text.len());
                text = text.get(from..).unwrap_or("").to_owned();
            }
            if !text.trim().is_empty() {
                // across messages every one says who wrote it and when: `name:date:text`
                let author = message.author.as_ref();
                let name = author
                    .and_then(|author| author.display_name.clone().filter(|name| !name.is_empty()))
                    .or_else(|| author.map(|author| author.username.clone()))
                    .unwrap_or_default();
                let date = chrono::DateTime::parse_from_rfc3339(&message.created_at)
                    .map(|time| time.with_timezone(&chrono::Local).format("%Y-%m-%d %H:%M").to_string())
                    .unwrap_or_else(|_| message.created_at.clone());
                parts.push(format!("{name}:{date}:{text}"));
            }
        }
        parts.join("\n")
    }
}
