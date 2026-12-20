//! Message actions (web `MessageItem` toolbar and context menu): reply, edit, delete, copy and
//! reactions. Reactions travel over the gateway like on the web; the rest uses REST.
use crate::app_api::{AppApi, Message};
use crate::chat::emoji;
use crate::home::{Fetch, HomeView};
use gpui::{AppContext, Context};
use serde_json::json;

/// A message being replied to.
#[derive(Clone)]
pub struct Reply {
    pub id: String,
    pub author: String,
    pub snippet: String,
    /// The quoted message's text and mentions, for the composer bar's rich preview.
    pub content: String,
    pub mentions: serde_json::Value,
    /// True when replying to one's own message; React hides the mention-on-reply `@` toggle then.
    pub is_own: bool,
}



impl HomeView {
    /// Restore the draft belonging to the newly opened channel or DM.
    pub(crate) fn sync_drafts(&mut self, cx: &mut Context<Self>) {
        let scope = self.open_scope().map(|(_, channel)| channel);
        if scope == self.draft_scope {
            return;
        }
        if let Some(old) = self.draft_scope.as_deref() {
            self.stores.clear_new_message_marker(old);
        }
        // A recording belongs to the channel it was started in.
        self.voice_rec = None;
        self.reaction_hover.dismiss();
        self.reply = None;
        self.editing = None;
        self.draft_scope = scope;
        self.restore_composer_draft(cx);
        // Restoring a draft is not typing.
        self.last_typing_sent = Some(std::time::Instant::now());
    }

    /// (server, channel) of the open channel, or (None, channel) of the open conversation.
    pub fn open_scope(&self) -> Option<(Option<String>, String)> {
        match (&self.server, &self.dm) {
            (Some(state), _) => self
                .data()
                .and_then(|data| data.guilds.get(state.guild))
                .zip(state.channel.clone())
                .map(|(guild, channel)| (Some(guild.id.clone()), channel)),
            (None, Some(state)) => self
                .data()
                .and_then(|data| data.dms.get(state.index))
                .map(|dm| (None, dm.channel_id.clone())),
            _ => None,
        }
    }

    pub(crate) fn open_rows(&self) -> Option<&[Message]> {
        let messages = match (&self.server, &self.dm) {
            (Some(state), _) => &state.messages,
            (None, Some(state)) => &state.messages,
            _ => return None,
        };
        match messages {
            Fetch::Ready(rows) => Some(rows),
            _ => None,
        }
    }

    pub(crate) fn open_rows_mut(&mut self) -> Option<&mut Vec<Message>> {
        let rows = match (&mut self.server, &mut self.dm) {
            (Some(state), _) => &mut state.messages,
            (None, Some(state)) => &mut state.messages,
            _ => return None,
        };
        match rows {
            Fetch::Ready(rows) => Some(rows.edit()),
            _ => None,
        }
    }

    // ---- reactions ----

    /// `ADD_REACTION` / `REMOVE_REACTION` over the gateway, with the count changed at once.
    pub fn toggle_reaction(&mut self, message_id: String, reaction: String, remove: bool, cx: &mut Context<Self>) {
        let scope = self.open_scope().and_then(|(guild, _)| guild);
        if !self.guard_moderation(crate::moderation_ui::Action::MessageReact, scope.as_deref(), cx)
            || !self.guard_guild_timeout(scope.as_deref(), cx) { return; }
        if !self.message_channel_permission(crate::chat::message_actions::ADD_REACTIONS) {
            self.reaction_error(&json!({"error_code": "MISSING_PERMISSIONS"}), cx);
            return;
        }
        if self.realtime.status != crate::gateway::ConnectionStatus::Connected || self.gateway.is_none() {
            self.toast(crate::auth::ToastKind::Error, &crate::i18n::tr("chat.connectionFailed"), "", cx);
            return;
        }
        let Some((guild, channel)) = self.open_scope() else {
            return;
        };
        let sent = emoji::reaction_for_send(&reaction);
        if self.open_rows().and_then(|rows| rows.iter().find(|row| row.id == message_id))
            .is_some_and(|row| row.reactions.iter().any(|entry| entry.me && emoji::reaction_for_send(&entry.emoji) == sent) != remove)
        {
            return;
        }
        let mut data = json!({ "message_id": message_id, "channel_id": channel, "emoji": sent });
        if let Some(guild) = guild {
            data["guild_id"] = json!(guild);
        }
        if let Some(gateway) = &self.gateway {
            gateway.send_dispatch(if remove { "REMOVE_REACTION" } else { "ADD_REACTION" }, data);
        }
    }

    pub(crate) fn reaction_error(&mut self, data: &serde_json::Value, cx: &mut Context<Self>) {
        let label = match data["error_code"].as_str() {
            Some("CROSS_GUILD_EMOJI_NOT_ALLOWED") => "chat.reactionCrossGuildNotAllowed",
            Some("EMOJI_NOT_FOUND") => "chat.reactionEmojiNotFound",
            Some("REACTION_LIMIT_REACHED") => "chat.reactionLimitReached",
            Some("MISSING_PERMISSIONS" | "AUTHORIZATION_DENIED") => "chat.reactionMissingPermissions",
            _ => "chat.reactionAddFailed",
        };
        self.toast(crate::auth::ToastKind::Error, crate::i18n::tr(label), "", cx);
    }

    /// Apply the gateway acknowledgement for both local and remote reactions.
    pub fn reaction_event(&mut self, added: bool, data: &serde_json::Value, cx: &mut Context<Self>) {
        if crate::wire::id(&data["channel_id"]).is_some_and(|channel| !self.open_scope().is_some_and(|(_, open)| open == channel)) { return; }
        let me = self.data().map(|data| data.me.id.to_string());
        // React `String(d.user_id) === String(authUserId)`. The gateway may send ids as float numbers,
        // which `as_i64` rejects; `wire::id` reads strings, integers and safe floats alike.
        let user = crate::wire::id(&data["user_id"]);
        let own = user.is_some() && user == me;
        let Some(message) = crate::wire::id(&data["message_id"]) else {
            return;
        };
        let sent = emoji::reaction_for_send(data["emoji"].as_str().unwrap_or(""));
        let bulk = data["bulk"] == true || data["user_id"].as_i64() == Some(0);
        let Some(rows) = self.open_rows_mut() else { return };
        let Some(row) = rows.iter_mut().find(|row| row.id == message) else {
            return;
        };
        if added {
            match row
                .reactions
                .iter_mut()
                .find(|row| emoji::reaction_for_send(&row.emoji) == sent)
            {
                Some(entry) => {
                    if own && entry.me { return; }
                    entry.count += 1;
                    entry.me |= own;
                }
                None => row.reactions.push(crate::app_api::Reaction {
                    emoji: sent.clone(),
                    count: 1,
                    me: own,
                }),
            }
        } else if let Some(at) = row
            .reactions
            .iter()
            .position(|row| emoji::reaction_for_send(&row.emoji) == sent)
        {
            if own && !row.reactions[at].me { return; }
            if own { row.reactions[at].me = false; }
            row.reactions[at].count = (row.reactions[at].count - 1).max(0);
            let chip_removed = bulk || row.reactions[at].count == 0;
            let dismissed_emoji = (chip_removed || own).then(|| row.reactions[at].emoji.clone());
            if chip_removed {
                row.reactions.remove(at);
            }
            if let Some(emoji) = dismissed_emoji {
                self.reaction_hover.dismiss_removed_reaction(message.clone(), emoji);
            }
        }
        if own || bulk {
            self.sync_message_menu_reaction(&message, &sent, added, cx);
        }
        cx.notify();
    }

    // ---- reply, edit, delete ----

    pub fn start_reply(&mut self, message: &Message, cx: &mut Context<Self>) {
        let author = message.author.clone().unwrap_or_default();
        let name = author
            .display_name
            .filter(|name| !name.is_empty())
            .unwrap_or(author.username);
        let content = if message.content.trim().is_empty() && !message.sticker_items.is_empty() {
            message.sticker_items.iter().map(|s| s.name.as_str()).collect::<Vec<_>>().join(", ")
        } else {
            message.content.clone()
        };
        let snippet = content.lines().next().unwrap_or("").chars().take(80).collect();
        let is_own = self
            .data()
            .is_some_and(|data| message.author_id == data.me.id.to_string());
        self.reply = Some(Reply {
            id: message.id.clone(),
            author: name,
            snippet,
            content,
            mentions: message.mentions.clone(),
            is_own,
        });
        if self.editing.take().is_some() {
            self.restore_composer_draft(cx);
        }
        cx.notify();
    }

    pub fn start_edit(&mut self, message: &Message, cx: &mut Context<Self>) {
        self.editing = Some(message.id.clone());
        self.reply = None;
        let text = crate::chat::emoji::parse_shortcodes(&message.content);
        self.composer.update(cx, |input, cx| input.set_text(&text, cx));
        cx.notify();
    }

    /// React `toggleMentionOnReply`: flips whether replying to someone else's message pings them.
    pub fn toggle_mention_on_reply(&mut self, cx: &mut Context<Self>) {
        self.mention_on_reply = !self.mention_on_reply;
        cx.notify();
    }

    /// Fire a typing indicator for the open channel/DM, throttled to once every 8 seconds like React's
    /// `useTypingIndicator`, which sends it over the gateway (the REST route exists only on instances). No-op while editing (React sends typing only for new messages) or when
    /// the composer is empty.
    pub fn on_composer_edited(&mut self, cx: &mut Context<Self>) {
        self.reset_composer_autocomplete();
        self.refresh_composer_commands(cx);
        let text = self.composer.read(cx).text();
        self.message_ui.composer_mention_here &= text.split_whitespace().any(|word| word == "@here");
        self.message_ui.composer_mention_everyone &= text.split_whitespace().any(|word| word == "@everyone");
        if self.editing.is_some() {
            return;
        }
        if let Some(channel) = self.draft_scope.clone() {
            let text = self.composer.read(cx).text().to_owned();
            self.set_message_draft(&channel, &text, cx);
        }
        if self.composer.read(cx).text().trim().is_empty() {
            return;
        }
        let now = std::time::Instant::now();
        if self
            .last_typing_sent
            .is_some_and(|last| now.duration_since(last) < std::time::Duration::from_secs(8))
        {
            return;
        }
        let Some((guild, channel)) = self.open_scope() else { return };
        if self.moderation_composer_restriction(guild.as_deref(), guild.is_none()).is_some()
            || guild.as_deref().is_some_and(|guild| self.active_guild_timeout(guild).is_some())
        {
            return;
        }
        let Some(gateway) = &self.gateway else {
            return;
        };
        self.last_typing_sent = Some(now);
        let mut data = json!({ "channel_id": channel });
        if let Some(guild) = guild {
            data["guild_id"] = json!(guild);
        }
        gateway.send_dispatch("typing_start", data);
    }

    pub fn cancel_compose(&mut self, cx: &mut Context<Self>) {
        if self.editing.take().is_some() {
            self.restore_composer_draft(cx);
        }
        self.reply = None;
        cx.notify();
    }

    pub fn delete_message(&mut self, message_id: String, cx: &mut Context<Self>) {
        self.request_message_delete(message_id, |_, _, _| {}, cx);
    }

    /// Returns false if no request was started, in which case there is no completion callback.
    pub(crate) fn request_message_delete(
        &mut self,
        message_id: String,
        done: impl FnOnce(&mut Self, bool, &mut Context<Self>) + 'static,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some((guild, channel)) = self.open_scope() else { return false; };
        let action = if guild.is_some() { crate::moderation_ui::Action::MessageSend } else { crate::moderation_ui::Action::DmSend };
        if !self.guard_moderation(action, guild.as_deref(), cx) { return false; }
        if !self.message_ui.deletes_pending.insert(message_id.clone()) { return false; }
        let source = (guild.clone(), channel.clone());
        let target = message_id.clone();
        self.run_in_background(move |api| match &guild {
            Some(guild) => crate::rest::message::delete_channel_message(&api, guild, &channel, &target),
            None => crate::rest::dm::delete_dm_message(&api, &channel, &target),
        }, move |this, result, cx| {
            this.message_ui.deletes_pending.remove(&message_id);
            if result.is_ok() && this.open_scope().as_ref() == Some(&source) {
                if let Some(rows) = this.open_rows_mut() {
                    rows.retain(|row| row.id != message_id);
                    crate::chat::messages::mark_quotes_deleted(rows, &message_id);
                }
                if this.editing.as_deref() == Some(&message_id) { this.cancel_compose(cx); }
                cx.notify();
            }
            done(this, result.is_ok(), cx);
        }, cx);
        true
    }

    /// Save a message to the bookmarks inbox (React context-menu "Save Message" / `addBookmark`).
    /// Optimistically inserts into the local bookmark store; the server call runs in the background.
    pub fn bookmark_message(&mut self, message: &Message, cx: &mut Context<Self>) {
        let Some((guild, channel)) = self.open_scope() else { return; };
        if !self.message_ui.bookmarks_pending.insert(message.id.clone()) { return; }
        let pending_id = message.id.clone();
        let data = crate::rest::inbox::AddBookmarkData { message_id: message.id.clone(), channel_id: channel, guild_id: guild };
        let local = json!({"message_id": data.message_id, "channel_id": data.channel_id, "guild_id": data.guild_id});
        let existed = self.stores.bookmarks.iter().any(|row| crate::wire::id(&row["message_id"]).or_else(|| crate::wire::id(&row["id"])).as_deref() == Some(&message.id));
        self.stores.add_bookmark(local.clone());
        self.run_in_background(move |api| crate::rest::inbox::add_bookmark(&api, &data), move |this, result, cx| {
            this.message_ui.bookmarks_pending.remove(&pending_id);
            if result.is_ok() {
                this.toast(crate::auth::ToastKind::Success, crate::i18n::tr("chat.messageSaved"), "", cx);
            } else if !existed {
                this.stores.bookmarks.retain(|row| row != &local);
                cx.notify();
            }
        }, cx);
        cx.notify();
    }

    // ---- poll voting ----

    pub(crate) fn apply_poll_event(&mut self, kind: &str, data: &serde_json::Value, cx: &mut Context<Self>) {
        if let Some(channel) = crate::wire::id(&data["channel_id"]) {
            if !self.open_scope().is_some_and(|(_, current)| current == channel) { return; }
        }
        let Some(id) = crate::wire::id(&data["message_id"]) else { return };
        let me = self.data().map(|data| data.me.id.to_string());
        let voter = crate::wire::id(&data["user_id"]);
        let Some(poll) = self.open_rows_mut().and_then(|rows| rows.iter_mut().find(|row| row.id == id))
            .and_then(|row| row.poll.as_mut()) else { return };
        if let (Some(answers), Some(counts)) = (poll["answers"].as_array_mut(), data["answer_counts"].as_array()) {
            for answer in answers {
                let id = crate::wire::id(&answer["id"]);
                if let Some(count) = counts.iter().find(|count| crate::wire::id(&count["id"]) == id)
                    .and_then(|count| crate::wire::id(&count["vote_count"]))
                    .and_then(|count| count.parse::<i64>().ok())
                {
                    answer["vote_count"] = json!(count);
                }
            }
        }
        if let Some(total) = crate::wire::id(&data["total_votes"]).and_then(|total| total.parse::<i64>().ok()) {
            poll["total_votes"] = json!(total);
        }
        if let Some(minimum) = crate::wire::uint(&data["min_votes_to_reveal"]) {
            poll["min_votes_to_reveal"] = json!(minimum);
        }
        if kind == "poll_ended" {
            poll["is_finalized"] = json!(true);
        } else if voter.is_some() && voter == me {
            if let Some(answer) = crate::wire::id(&data["answer_id"]) {
                let mut votes = poll["my_votes"].as_array().cloned().unwrap_or_default();
                votes.retain(|vote| crate::wire::id(vote).as_deref() != Some(answer.as_str()));
                if kind == "poll_vote_add" { votes.push(json!(answer)); }
                poll["my_votes"] = json!(votes);
            }
        }
        cx.notify();
    }

    /// Toggle the current user's vote on a poll answer (React `PollRenderer.handleVote`): vote when
    /// not yet selected, unvote when already selected. Polls live in guild channels, so this is a
    /// no-op in DMs. On success the returned poll replaces the message's `poll` JSON in place.
    pub fn vote_poll(&mut self, message_id: String, answer_id: String, remove: bool, cx: &mut Context<Self>) {
        // Polls only exist in guild channels — React requires both guildId and channelId.
        let Some((Some(guild), channel)) = self.open_scope() else {
            return;
        };
        if !self.guard_message_moderation(Some(&guild), cx) { return; }
        let Some(session) = self.data().map(|data| data.session.clone()) else {
            return;
        };
        let (target, answer) = (message_id.clone(), answer_id.clone());
        if !self.message_ui.polls_voting.insert(message_id.clone()) { return; }
        let origin = (Some(guild.clone()), channel.clone());
        let generation = self.realtime.generation;
        let work = cx.background_spawn(async move {
            let api = AppApi::for_session(session, 0)?;
            if remove {
                crate::rest::polls::unvote_poll(&api, &guild, &channel, &target, &answer)
            } else {
                crate::rest::polls::vote_poll(&api, &guild, &channel, &target, &answer)
            }
        });
        cx.spawn(async move |this, cx| {
            let result = work.await;
            let _ = this.update(cx, |this, cx| {
                if this.realtime.generation != generation { return; }
                this.message_ui.polls_voting.remove(&message_id);
                if this.open_scope().as_ref() != Some(&origin) { return; }
                if let Ok(poll) = result {
                    if let Ok(value) = serde_json::to_value(&poll) {
                        if let Some(rows) = this.open_rows_mut() {
                            if let Some(row) = rows.iter_mut().find(|row| row.id == message_id) {
                                row.poll = Some(value);
                            }
                        }
                    }
                    cx.notify();
                }
            });
        })
        .detach();
        cx.notify();
    }

}
