//! Message actions that share the current account, channel and composer.
mod discussion;
#[cfg(test)]
mod interaction_tests;
mod media;
mod media_policy;
mod model;
mod reading;
mod thread_index;
pub(super) use model::channel_mentionable;
pub(crate) use reading::Mentions;

use crate::home::{Fetch, HomeView};

pub(super) fn waveform_visible(wave: gpui::Bounds<gpui::Pixels>, clip: gpui::Bounds<gpui::Pixels>) -> bool {
    media_policy::inline_visible(wave.top().into(), wave.bottom().into(), clip.top().into(), clip.bottom().into())
}

use gpui::{Context, Window};

#[derive(Default)]
pub(crate) struct State {
    pub(crate) discussion: Option<discussion::Panel>,
    waiting_thread: Option<discussion::Waiting>,
    // Measured even before a thread exists. It includes any members/search column.
    thread_area: std::rc::Rc<std::cell::Cell<f32>>,
    pub(crate) thread_index: thread_index::ThreadIndex,
    playing: Option<media::Playing>,
    /// Waveform and length of the files played so far, by URL: a finished player keeps showing them.
    waves: std::collections::HashMap<String, media::Wave>,
    read: reading::Preferences,
}

pub(crate) fn mention_labels(raw: &serde_json::Value) -> Vec<(String, String, String)> {
    raw.as_array()
        .into_iter()
        .flatten()
        .filter_map(|user| {
            let id = crate::wire::id(&user["id"])?;
            let nick = ["nickname", "nick", "guild_nickname"]
                .iter()
                .find_map(|k| user[*k].as_str().filter(|s| !s.trim().is_empty()))
                .unwrap_or("");
            Some((
                id,
                nick.to_owned(),
                user["display_name"].as_str().unwrap_or_default().to_owned(),
            ))
        })
        .collect()
}

impl HomeView {
    pub(crate) fn selected_mention_label(
        &self,
        id: &str,
        username: &str,
        labels: &[(String, String, String)],
    ) -> String {
        let in_guild = self.open_scope().is_some_and(|(guild, _)| guild.is_some());
        let (nickname, display) = labels
            .iter()
            .find(|(key, _, _)| key == id)
            .map_or(("", ""), |(_, n, d)| (n.as_str(), d.as_str()));
        let current = id
            .parse::<i64>()
            .ok()
            .and_then(|id| self.mention_user_name(id, false))
            .filter(|s| !s.trim().is_empty() && s != username);
        let cached = self
            .stores
            .users
            .get(id)
            .and_then(|v| v["display_name"].as_str())
            .unwrap_or("");
        // The current guild member may have renamed themselves after the
        // message was sent. Keep the wire nickname as a fallback for unloaded rows.
        let current_guild_name = in_guild.then_some(current.as_deref()).flatten();
        let nickname = current_guild_name.unwrap_or(nickname);
        let display = if !display.trim().is_empty() {
            display
        } else {
            current.as_deref().unwrap_or(cached)
        };
        model::label(in_guild, nickname, display, username).to_owned()
    }

    pub(crate) fn may_mention_member(&self, guild: &str, channel: &str) -> bool {
        model::mention_scope(self.open_scope(), guild, channel)
            && self.open_rows().is_some()
            && self.can_read_chat_history()
            && !self.message_ui.read_only
            && !self.composer_is_restricted()
            && self.message_channel_permission(super::message_policy::SEND_MESSAGES)
            && self.server.as_ref().is_some_and(|s| s.orientation.is_none())
    }

    pub(crate) fn mention_sidebar_member(
        &mut self,
        guild: Option<String>,
        user: i64,
        channel: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(guild) = guild else { return };
        if user <= 0 || !self.may_mention_member(&guild, channel) {
            return;
        }
        let Some(Fetch::Ready(lines)) = self.server.as_ref().map(|s| &s.members) else {
            return;
        };
        let Some(name) = lines.iter().find_map(|line| match line {
            crate::server::Line::Member(member) if member.user_id == user => Some(member.name.clone()),
            _ => None,
        }) else {
            return;
        };
        self.insert_composer_mention(user, &name, window, cx);
    }

    pub(crate) fn edit_last_authored(
        &mut self,
        key: &gpui::Keystroke,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some((_, channel)) = self.open_scope() else {
            return false;
        };
        let m = key.modifiers;
        let input = self.composer.read(cx);
        if key.key != "up"
            || m.control
            || m.alt
            || m.shift
            || m.platform
            || !input.is_focused(window)
            || !input.text().is_empty()
            || self.editing.is_some()
            || self.reply.is_some()
            || self.composer_is_restricted()
            || self.message_ui.read_only
            || self.open_menu.is_some()
            || self.message_ui.emoji_picker.is_some()
            || self.message_thread_modal_open()
            || self.message_ui.attachment_preview.is_some()
            || self.message_ui.poll_creator.is_some()
            || self.composer_attachments.get(&channel)
                .is_some_and(|files| !files.is_empty())
            || self.voice_rec.is_some()
            || self.selecting_messages()
            || !self.can_read_chat_history()
            || self.server.as_ref().is_some_and(|s| s.pagination.around_history)
            || self.dm.as_ref().is_some_and(|d| d.pagination.around_history)
        {
            return false;
        }
        let Some(message) = self
            .open_rows()
            .and_then(|rows| {
                rows.iter().rev().find(|row| {
                    row.channel_id == channel
                        && !row.id.is_empty() && !row.id.starts_with("pending-")
                        && self.message_own(row)
                        && model::editable(
                            &row.message_type,
                            &row.content,
                            row.flags,
                            !super::message_policy::system_message(row)
                                && row.deleted_at.is_none()
                                && row.poll.is_none()
                                && row.webhook_id.is_none()
                                && row.application_id.is_none()
                                && !row.deferred
                                && !Self::message_ephemeral(row)
                                && !super::expiry::message_expired(row),
                        )
                })
            })
            .cloned()
        else {
            return false;
        };
        self.start_edit(&message, cx);
        true
    }

    pub(crate) fn special_destinations(&self, guild: &str) -> impl Iterator<Item = (&'static str, &'static str)> {
        let setup = self.stores.onboarding.get(guild);
        model::shortcut_labels(
            setup.is_some_and(|s| s["enabled"] == true),
            setup.is_some_and(|s| s["guide_enabled"] == true),
        )
    }

    pub(crate) fn guild_destination(&self, id: &str) -> Option<(String, &'static str)> {
        let guild = self.open_scope()?.0?;
        let (_, key) = self
            .special_destinations(&guild)
            .find(|(candidate, _)| *candidate == id)?;
        Some((guild, key))
    }

    pub(crate) fn go_to_destination(&mut self, guild: &str, target: &str, cx: &mut Context<Self>) {
        if !self
            .guild_destination(target)
            .is_some_and(|(current, _)| current == guild)
        {
            return;
        }
        self.open_orientation_target(target == "guide", target == "channels", cx);
    }
}
