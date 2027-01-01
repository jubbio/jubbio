use crate::{
    app_api::{ApiError, AppApi, Channel, ChannelCategory},
    forum_unread::Topic,
    home::{Fetch, HomeView},
};
use gpui::Context;

#[cfg(test)]
pub(super) mod tests;

fn channel_in<'a>(categories: &'a [ChannelCategory], id: &str) -> Option<&'a Channel> {
    categories
        .iter()
        .flat_map(|category| &category.channels)
        .find(|row| row.id == id)
}

/// Finds the post for a thread that hasn't been seen in the sidebar or unread store yet.
fn find_forum_topic(
    api: &AppApi,
    guild: &str,
    forums: &[String],
    thread: &str,
) -> Result<Option<Topic>, ApiError> {
    let mut failure = None;
    for forum_id in forums {
        let mut before = None;
        let mut cursors = std::collections::HashSet::new();
        loop {
            let page = match api.forum_topic_page(guild, forum_id, before.as_deref()) {
                Ok(page) => page,
                Err(error) => {
                    failure = Some(error);
                    break;
                }
            };
            if let Some(row) = page.data.into_iter().find(|row| {
                row.channel_id == thread
                    && row.guild_id == guild
                    && row.forum_channel_id == *forum_id
                    && !row.post_id.is_empty()
            }) {
                return Ok(Some(Topic { guild: row.guild_id, forum: row.forum_channel_id,
                    post: row.post_id, name: row.name, last_read: row.last_read_message_id }));
            }
            let Some(next) = page
                .next_cursor
                .filter(|next| page.has_more && !next.is_empty() && cursors.insert(next.clone()))
            else {
                break;
            };
            before = Some(next);
        }
    }
    failure.map_or(Ok(None), Err)
}

enum Destination {
    Channel {
        forum: bool,
        channels: Vec<ChannelCategory>,
    },
    Topic {
        forum: String,
        post: String,
    },
}

fn resolve_destination(api: &AppApi, guild: &str, channel: &str) -> Result<Option<Destination>, ApiError> {
    let categories = api.list_channels(guild)?;
    let known = channel_in(&categories, channel);
    if known.is_some_and(|row| row.channel_type == "url") {
        return Ok(None);
    }
    if let Some(row) = known.filter(|row| row.channel_type != "thread") {
        return Ok(Some(Destination::Channel {
            forum: row.channel_type == "forum",
            channels: categories,
        }));
    }
    let parent = known.and_then(|row| row.parent_id.as_ref());
    let forums: Vec<_> = categories
        .iter()
        .flat_map(|category| &category.channels)
        .filter(|row| row.channel_type == "forum" && parent.is_none_or(|parent| parent == &row.id))
        .map(|row| row.id.clone())
        .collect();
    match find_forum_topic(api, guild, &forums, channel)? {
        Some(topic) => Ok(Some(Destination::Topic { forum: topic.forum, post: topic.post })),
        None if known.is_some() && forums.is_empty() => Ok(Some(Destination::Channel {
            forum: false,
            channels: categories,
        })),
        None => Ok(None),
    }
}

impl HomeView {
    /// The mention arrived before the forum event that identifies its thread.
    pub(crate) fn resolve_forum_mention_topic(&mut self, guild: &str, thread: &str, cx: &mut Context<Self>) {
        if self.forum_unread.get(thread).is_some() { return; }
        let active = self.server.as_ref().filter(|_| self.channel_sidebar_guild().as_deref() == Some(guild))
            .and_then(|state| match &state.channels { Fetch::Ready(categories) => Some(categories.as_slice()), _ => None });
        let cached = active.is_none().then(|| self.known_channels(guild)).flatten();
        let Some(categories) = active.or(cached.as_deref()) else { return; };
        let known = channel_in(categories, thread);
        if known.is_some_and(|channel| channel.channel_type != "thread") { return; }
        let parent = known.and_then(|channel| channel.parent_id.as_deref());
        let forums: Vec<_> = categories.iter().flat_map(|category| &category.channels)
            .filter(|channel| channel.channel_type == "forum" && parent.is_none_or(|id| id == channel.id))
            .map(|channel| channel.id.clone()).collect();
        let lookup = (self.realtime.generation, thread.to_owned());
        if forums.is_empty() || !self.forum_unread.resolving.insert(lookup.clone()) { return; }
        let guild = guild.to_owned();
        let thread = thread.to_owned();
        self.run_in_background(
            move |api| find_forum_topic(&api, &guild, &forums, &thread),
            move |this, result, cx| {
                this.forum_unread.resolving.remove(&lookup);
                if let Ok(Some(topic)) = result {
                    if this.unread.channel(&lookup.1).mentions > 0 && this.forum_unread.get(&lookup.1).is_none() {
                        this.forum_unread.register(&lookup.1, topic);
                        cx.notify();
                    }
                }
            }, cx,
        );
    }

    pub(crate) fn message_destination_error(&mut self, error: Option<&ApiError>, cx: &mut Context<Self>) {
        let key = if error.is_none_or(|error| matches!(error.status, Some(400 | 403 | 404))) {
            "messageJump.notFound"
        } else {
            "messageJump.failed"
        };
        self.toast(crate::auth::ToastKind::Error, crate::i18n::tr(key), "", cx);
    }

    /// The overlays pass the original guild and channel, so a failed switch cannot jump in the old chat.
    pub(crate) fn open_message_destination(
        &mut self,
        guild: Option<String>,
        channel: String,
        message: Option<String>,
        cx: &mut Context<Self>,
    ) {
        self.nav.message_request = None;
        if let Some(forum) = self.server.as_mut().and_then(|state| state.forum.as_mut()) {
            forum.pending_sidebar_post = None;
        }
        // Either chat of an open thread is already on screen.
        self.activate_pane(&channel, cx);
        if self
            .open_scope()
            .as_ref()
            .is_some_and(|scope| scope.0 == guild && scope.1 == channel)
            && !self
                .server
                .as_ref()
                .and_then(|state| state.forum.as_ref())
                .is_some_and(|forum| forum.post.is_none())
        {
            self.reveal_destination_message(guild, channel, message, cx);
            return;
        }

        let Some(guild) = guild else {
            if let Some(index) = self
                .data()
                .and_then(|data| data.dms.iter().position(|dm| dm.channel_id == channel))
            {
                self.nav.jump_on_open = message.clone().map(|message| (channel.clone(), message));
                self.open_dm_by_user(index, cx);
                self.nav.jump_on_open = None;
                self.reveal_destination_message(None, channel, message, cx);
                return;
            }
            let request = super::next_request_epoch();
            self.nav.message_request = Some(request);
            let target = channel.clone();
            self.run_in_background(
                move |api| Ok(api.list_dm_channels()?.into_iter().find(|dm| dm.channel_id == target)),
                move |this, result, cx| {
                    if this.nav.message_request != Some(request) {
                        return;
                    }
                    this.nav.message_request = None;
                    match result {
                        Ok(Some(dm)) => {
                            if this.insert_dm(dm, cx) {
                                this.open_message_destination(None, channel, message, cx);
                            } else {
                                this.message_destination_error(None, cx);
                            }
                        }
                        Ok(None) => this.message_destination_error(None, cx),
                        Err(error) => this.message_destination_error(Some(&error), cx),
                    }
                },
                cx,
            );
            return;
        };

        let Some(index) = self
            .data()
            .and_then(|data| data.guilds.iter().position(|row| row.id == guild))
        else {
            self.message_destination_error(None, cx);
            return;
        };
        if let Some(topic) = self
            .forum_unread
            .get(&channel)
            .filter(|topic| topic.guild == guild)
            .cloned()
        {
            self.select_by_user(Some(index), cx);
            self.open_forum_topic(topic.forum, topic.post, message.map(|id| (channel, id)), cx);
            return;
        }
        let active_categories =
            self.server
                .as_ref()
                .filter(|state| state.guild == index)
                .and_then(|state| match &state.channels {
                    Fetch::Ready(categories) => Some(categories.as_slice()),
                    _ => None,
                });
        let cached_categories = active_categories
            .is_none()
            .then(|| self.known_channels(&guild))
            .flatten();
        let row = active_categories
            .or(cached_categories.as_deref())
            .and_then(|rows| channel_in(rows, &channel));
        if row.is_some_and(|row| row.channel_type == "url") {
            return;
        }
        if let Some(row) = row.filter(|row| row.channel_type != "thread") {
            let forum = row.channel_type == "forum";
            self.select_by_user(Some(index), cx);
            self.open_message_channel(guild, channel, forum, message, cx);
            return;
        }

        let request = super::next_request_epoch();
        self.nav.message_request = Some(request);
        let (target_guild, target_channel) = (guild.clone(), channel.clone());
        self.run_in_background(
            move |api| resolve_destination(&api, &target_guild, &target_channel),
            move |this, result, cx| {
                if this.nav.message_request != Some(request) {
                    return;
                }
                this.nav.message_request = None;
                let Some(index) = this
                    .data()
                    .and_then(|data| data.guilds.iter().position(|row| row.id == guild))
                else {
                    this.message_destination_error(None, cx);
                    return;
                };
                match result {
                    Ok(Some(Destination::Topic { forum, post })) => {
                        this.select_by_user(Some(index), cx);
                        this.open_forum_topic(forum, post, message.map(|id| (channel, id)), cx);
                    }
                    Ok(Some(Destination::Channel { forum, channels })) => {
                        this.select_by_user(Some(index), cx);
                        this.apply_channels(index, channels, cx);
                        this.open_message_channel(guild, channel, forum, message, cx);
                    }
                    Ok(None) => this.message_destination_error(None, cx),
                    Err(error) => this.message_destination_error(Some(&error), cx),
                }
            },
            cx,
        );
    }

    fn open_message_channel(
        &mut self,
        guild: String,
        channel: String,
        forum: bool,
        message: Option<String>,
        cx: &mut Context<Self>,
    ) {
        let destination = channel.clone();
        let target = guild.clone();
        let jump = message.clone();
        if self.guard_selected_room(&channel, move |this, cx| this.open_message_channel(target, destination, forum, jump, cx), cx) { return; }
        if forum {
            self.open_forum_channel_by_user(channel, cx);
            if message.is_some() {
                self.message_destination_error(None, cx);
            }
        } else {
            self.nav.jump_on_open = message.clone().map(|message| (channel.clone(), message));
            self.open_channel_by_user(channel.clone(), cx);
            self.nav.jump_on_open = None;
            self.reveal_destination_message(Some(guild), channel, message, cx);
        }
    }

    fn reveal_destination_message(
        &mut self,
        guild: Option<String>,
        channel: String,
        message: Option<String>,
        cx: &mut Context<Self>,
    ) {
        if let Some(message) = message {
            if self.open_scope().as_ref() == Some(&(guild, channel)) {
                self.jump_to_message(message, cx);
            } else {
                self.message_destination_error(None, cx);
            }
        }
    }
}
